//! Tela do "Fechar o mês em lote", numa aba sem empresa (item "Fechar o mês" em Ferramentas): competência,
//! "Simular tudo" (roda em segundo plano, uma automação de cada vez, mostrando o andamento; "Parar" para depois
//! da que estiver rodando) e o resultado por empresa, com só o que precisa de atenção (ou tudo). Cada linha mostra
//! a situação, a automação e o principal achado; "Ver" abre os achados e "Abrir" abre a automação da empresa.
//! "Copiar relatório" põe na área de transferência o texto por empresa.

use super::*;
use crate::comum::tela::{
    cabecalho, campo, campo_rotulado, cartao, entrada, nota, selo_lendo, selo_tom, Tom,
};
use crate::Automacao;
use eframe::egui::{self, Align, Key, Layout, RichText, ScrollArea, Ui};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use visual::{fonte, tema, Botao, Estilo};

pub const NOME: &str = "Fechar o mês em lote";

enum Recado {
    Comecou(usize),
    Um(Box<Resultado>),
    Fim,
}

pub struct FecharMes {
    alvos: Vec<Alvo>,
    comp: String,
    resultados: Vec<Resultado>,
    /// competência do resultado na tela
    comp_feita: String,
    rodando: Option<Receiver<Recado>>,
    parar: Arc<AtomicBool>,
    /// alvo rodando agora
    atual: Option<usize>,
    so_atencao: bool,
    abertos: Vec<usize>,
    pedido: Option<(String, String)>,
    copiado: bool,
}

pub fn tom(n: Nivel) -> Tom {
    match n {
        Nivel::Erro => Tom::Erro,
        Nivel::Falta | Nivel::Aviso => Tom::Atencao,
        Nivel::Ok => Tom::Ok,
        Nivel::Fora => Tom::Neutro,
    }
}

impl FecharMes {
    /// `alvos` = empresas × automações ligadas (a Central monta, na ordem das empresas).
    pub fn new(mut alvos: Vec<Alvo>) -> Self {
        // estável: as empresas na ordem da Central, as automações na ordem do fechamento
        let ordem_emp: Vec<String> = {
            let mut v: Vec<String> = Vec::new();
            for a in &alvos {
                if !v.contains(&a.empresa) {
                    v.push(a.empresa.clone());
                }
            }
            v
        };
        alvos.sort_by_key(|a| {
            (
                ordem_emp.iter().position(|e| *e == a.empresa),
                posicao(&a.automacao),
            )
        });
        Self {
            alvos,
            comp: crate::conciliacao::competencia_padrao(chrono::Local::now().date_naive()),
            resultados: Vec::new(),
            comp_feita: String::new(),
            rodando: None,
            parar: Arc::new(AtomicBool::new(false)),
            atual: None,
            so_atencao: true,
            abertos: Vec::new(),
            pedido: None,
            copiado: false,
        }
    }

    fn simular_tudo(&mut self, ctx: &egui::Context) {
        if self.rodando.is_some() || !crate::comum::comp_valida(self.comp.trim()) {
            return;
        }
        self.resultados.clear();
        self.abertos.clear();
        self.copiado = false;
        self.comp_feita = self.comp.trim().to_string();
        self.parar.store(false, Ordering::SeqCst);
        let (tx, rx) = channel();
        let (alvos, comp, parar, ctx) = (
            self.alvos.clone(),
            self.comp_feita.clone(),
            self.parar.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            for (i, a) in alvos.iter().enumerate() {
                if parar.load(Ordering::SeqCst) {
                    break;
                }
                let _ = tx.send(Recado::Comecou(i));
                ctx.request_repaint();
                let r = simular(a, &comp);
                let _ = tx.send(Recado::Um(Box::new(r)));
                ctx.request_repaint();
            }
            let _ = tx.send(Recado::Fim);
            ctx.request_repaint();
        });
        self.rodando = Some(rx);
    }

    fn receber(&mut self) {
        let Some(rx) = &self.rodando else { return };
        let mut fim = false;
        while let Ok(r) = rx.try_recv() {
            match r {
                Recado::Comecou(i) => self.atual = Some(i),
                Recado::Um(r) => self.resultados.push(*r),
                Recado::Fim => {
                    fim = true;
                    break;
                }
            }
        }
        if fim {
            self.rodando = None;
            self.atual = None;
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let rodando = self.rodando.is_some();
        let mut simular = false;
        let n_emp = {
            let mut v: Vec<&str> = self.alvos.iter().map(|a| a.empresa.as_str()).collect();
            v.dedup();
            v.len()
        };
        cabecalho(
            ui,
            NOME,
            &format!(
                "{} automações de {n_emp} empresa(s), em Simular: nada é gravado",
                self.alvos.len()
            ),
            |ui| {
                if rodando {
                    if ui.add(Botao::new("Parar")).clicked() {
                        self.parar.store(true, Ordering::SeqCst);
                    }
                } else if ui
                    .add(Botao::new("Simular tudo").estilo(Estilo::Primario))
                    .clicked()
                {
                    simular = true;
                }
                if !self.resultados.is_empty() && !rodando {
                    let rotulo = if self.copiado {
                        "Copiado"
                    } else {
                        "Copiar relatório"
                    };
                    if ui.add(Botao::new(rotulo)).clicked() {
                        ui.ctx().copy_text(texto_relatorio(
                            &self.comp_feita,
                            &self.resultados,
                            self.so_atencao,
                        ));
                        self.copiado = true;
                    }
                }
            },
        );
        ui.add_space(14.0);
        entrada(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!rodando, |ui| {
                            if ui.add(Botao::new("‹")).clicked() {
                                self.comp =
                                    nucleo::central::mudar_competencia(self.comp.trim(), -1);
                            }
                            let r = campo(ui, &mut self.comp, 80.0, false);
                            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                simular = true;
                            }
                            if ui.add(Botao::new("›")).clicked() {
                                self.comp = nucleo::central::mudar_competencia(self.comp.trim(), 1);
                            }
                        });
                    });
                });
                campo_rotulado(ui, "Mostrar", |ui| {
                    ui.checkbox(&mut self.so_atencao, "Só erros, faltas e avisos");
                });
                if rodando {
                    campo_rotulado(ui, "Andamento", |ui| {
                        let t = match self.atual.and_then(|i| self.alvos.get(i)) {
                            Some(a) => format!(
                                "{} de {} · {} · {}",
                                self.resultados.len() + 1,
                                self.alvos.len(),
                                nucleo::central::nome_curto(&a.empresa),
                                a.nome
                            ),
                            None => "Começando...".into(),
                        };
                        ui.horizontal(|ui| selo_lendo(ui, &t));
                    });
                }
            });
        });
        if !crate::comum::comp_valida(self.comp.trim()) {
            ui.add_space(6.0);
            nota(ui, "Competência inválida: use MM/AAAA (ex.: 11/2026).");
        } else if simular {
            self.simular_tudo(ui.ctx());
        }
    }

    fn contagem_ui(&self, ui: &mut Ui) {
        let c = contagem(&self.resultados);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(format!("Competência {}", self.comp_feita))
                    .font(fonte("corpo_m"))
                    .color(tema().tinta),
            );
            ui.add_space(6.0);
            for (n, nv, um, varios) in [
                (c[0], Nivel::Erro, "erro", "erros"),
                (c[1], Nivel::Falta, "falta arquivo", "faltam arquivos"),
                (c[2], Nivel::Aviso, "aviso", "avisos"),
                (c[3], Nivel::Ok, "certa", "certas"),
                (c[4], Nivel::Fora, "fora do lote", "fora do lote"),
            ] {
                if n > 0 {
                    selo_tom(
                        ui,
                        &format!("{n} {}", if n == 1 { um } else { varios }),
                        tom(nv),
                    );
                }
            }
        });
    }

    fn resultados_ui(&mut self, ui: &mut Ui) {
        if self.resultados.is_empty() {
            if self.rodando.is_none() {
                nota(
                    ui,
                    "\"Simular tudo\" roda o Simular de cada automação ligada de cada empresa, com os arquivos da \
                     pasta do mês, e mostra aqui só o que precisa de atenção. Estoque e Relatórios da Folha ficam \
                     de fora (precisam de valores digitados ou do Domínio aberto).",
                );
            }
            return;
        }
        self.contagem_ui(ui);
        ui.add_space(10.0);
        let mut empresas: Vec<String> = Vec::new();
        for r in &self.resultados {
            if !empresas.contains(&r.alvo.empresa) {
                empresas.push(r.alvo.empresa.clone());
            }
        }
        let mut abrir = None;
        let mut alternar = None;
        ScrollArea::vertical()
            .id_salt("fechar mês resultados")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for e in &empresas {
                    let idx: Vec<usize> = (0..self.resultados.len())
                        .filter(|i| self.resultados[*i].alvo.empresa == *e)
                        .collect();
                    let da: Vec<&Resultado> = idx.iter().map(|i| &self.resultados[*i]).collect();
                    let mostrar: Vec<usize> = idx
                        .iter()
                        .copied()
                        .filter(|i| !self.so_atencao || self.resultados[*i].nivel.atencao())
                        .collect();
                    cartao(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(e).font(fonte("corpo_m")).color(tema().tinta));
                            ui.label(
                                RichText::new(resumo_empresa(&da))
                                    .font(fonte("legenda"))
                                    .color(tema().apagado),
                            );
                        });
                        if mostrar.is_empty() {
                            ui.add_space(4.0);
                            crate::comum::tela::aviso(
                                ui,
                                "Tudo certo nas automações que rodaram.",
                                Tom::Ok,
                            );
                            return;
                        }
                        for i in mostrar {
                            let r = &self.resultados[i];
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.allocate_ui(egui::vec2(118.0, 22.0), |ui| {
                                    selo_tom(ui, r.nivel.texto(), tom(r.nivel));
                                });
                                ui.allocate_ui(egui::vec2(190.0, 22.0), |ui| {
                                    ui.label(
                                        RichText::new(&r.alvo.nome)
                                            .font(fonte("corpo_m"))
                                            .color(tema().tinta),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(Botao::new("Abrir").estilo(Estilo::Contorno))
                                        .clicked()
                                    {
                                        abrir = Some((
                                            r.alvo.empresa.clone(),
                                            r.alvo.automacao.clone(),
                                        ));
                                    }
                                    if r.achados.len() > 1 {
                                        let t = if self.abertos.contains(&i) {
                                            "Fechar"
                                        } else {
                                            "Ver"
                                        };
                                        if ui.add(Botao::new(t).estilo(Estilo::Contorno)).clicked()
                                        {
                                            alternar = Some(i);
                                        }
                                    }
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&r.resumo)
                                                    .font(fonte("corpo"))
                                                    .color(tema().tinta),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&r.resumo);
                                    });
                                });
                            });
                            if self.abertos.contains(&i) {
                                ui.indent(("achados", i), |ui| {
                                    for a in &r.achados {
                                        if self.so_atencao && !a.nivel.atencao() {
                                            continue;
                                        }
                                        ui.horizontal_wrapped(|ui| {
                                            selo_tom(ui, a.nivel.texto(), tom(a.nivel));
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&a.texto)
                                                        .font(fonte("corpo"))
                                                        .color(tema().tinta),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    }
                                });
                            }
                        }
                    });
                    ui.add_space(10.0);
                }
            });
        if let Some(i) = alternar {
            match self.abertos.iter().position(|x| *x == i) {
                Some(k) => {
                    self.abertos.remove(k);
                }
                None => self.abertos.push(i),
            }
        }
        if abrir.is_some() {
            self.pedido = abrir;
        }
    }
}

impl Automacao for FecharMes {
    fn ui(&mut self, ui: &mut Ui) {
        self.receber();
        self.topo(ui);
        ui.add_space(14.0);
        self.resultados_ui(ui);
    }

    fn pedido_abrir(&mut self) -> Option<(String, String)> {
        self.pedido.take()
    }
}
