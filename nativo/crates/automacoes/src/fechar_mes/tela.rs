//! Tela do "Fechar o mês em lote", numa aba sem empresa (item "Fechar o mês" em Ferramentas): competência,
//! "Simular tudo" (roda em segundo plano, uma automação de cada vez, mostrando o andamento; "Parar" para depois
//! da que estiver rodando) e os resultados numa lista só. Os totais em cima são os filtros; começa no que precisa
//! de atenção. Cada linha mostra a empresa, a automação, a situação e o principal achado; "Ver" abre os achados e
//! "Abrir" abre a automação da empresa.
//! "Copiar relatório" põe na área de transferência o texto por empresa.

use super::rodada::Rodada;
use super::*;
use crate::comum::tela::{cabecalho, cartao, nota, selo_tom, Tom};
use crate::Automacao;
use eframe::egui::{self, pos2, vec2, Align, Layout, RichText, ScrollArea, Ui};
use visual::{fonte, tema, Botao, Estilo};

pub const NOME: &str = "Fechar o mês em lote";

pub struct FecharMes {
    rodada: Rodada,
    filtro: Filtro,
    abertos: Vec<usize>,
    pedido: Option<(String, String)>,
    copiado: bool,
}

/// O que a lista mostra: um total de cima, clicado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Filtro {
    Atencao,
    So(Nivel),
    Todas,
}

impl Filtro {
    fn mostra(self, n: Nivel) -> bool {
        match self {
            Filtro::Atencao => n.atencao(),
            Filtro::So(x) => n == x,
            Filtro::Todas => true,
        }
    }

    /// O relatório copiado traz só o que precisa de atenção, a não ser que a lista esteja mostrando as certas.
    fn so_atencao(self) -> bool {
        match self {
            Filtro::Atencao => true,
            Filtro::So(n) => n.atencao(),
            Filtro::Todas => false,
        }
    }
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
    pub fn new(alvos: Vec<Alvo>) -> Self {
        Self {
            rodada: Rodada::new(alvos),
            filtro: Filtro::Atencao,
            abertos: Vec::new(),
            pedido: None,
            copiado: false,
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let rodando = self.rodada.rodando();
        let mut simular = false;
        let n_emp = {
            let mut v: Vec<&str> = self
                .rodada
                .alvos
                .iter()
                .map(|a| a.empresa.as_str())
                .collect();
            v.dedup();
            v.len()
        };
        cabecalho(
            ui,
            NOME,
            &format!(
                "{} automações de {n_emp} empresa(s), em Simular: nada é gravado",
                self.rodada.alvos.len()
            ),
            |ui| {
                if rodando {
                    if ui.add(Botao::new("Parar")).clicked() {
                        self.rodada.parar();
                    }
                } else if ui
                    .add(Botao::new("Simular tudo").estilo(Estilo::Primario))
                    .clicked()
                {
                    simular = true;
                }
                if !self.rodada.resultados.is_empty() && !rodando {
                    let rotulo = if self.copiado {
                        "Copiado"
                    } else {
                        "Copiar relatório"
                    };
                    if ui.add(Botao::new(rotulo)).clicked() {
                        ui.ctx().copy_text(texto_relatorio(
                            &self.rodada.comp_feita,
                            &self.rodada.resultados,
                            self.filtro.so_atencao(),
                        ));
                        self.copiado = true;
                    }
                }
            },
        );
        ui.add_space(14.0);
        simular |= self.rodada.entrada_ui(ui);
        if simular && self.rodada.iniciar(ui.ctx()) {
            self.abertos.clear();
            self.copiado = false;
        }
    }

    /// Os totais por situação; clicar num deles filtra a lista.
    fn totais_ui(&mut self, ui: &mut Ui) {
        let c = contagem(&self.rodada.resultados);
        let mut itens = vec![
            (
                Filtro::Atencao,
                "Precisam de atenção",
                c[0] + c[1] + c[2],
                tema().tinta,
            ),
            (
                Filtro::So(Nivel::Erro),
                "Com erro",
                c[0],
                Tom::Erro.cores().1,
            ),
            (
                Filtro::So(Nivel::Falta),
                "Falta arquivo",
                c[1],
                Tom::Atencao.cores().1,
            ),
            (
                Filtro::So(Nivel::Aviso),
                "Com aviso",
                c[2],
                Tom::Atencao.cores().1,
            ),
            (Filtro::So(Nivel::Ok), "Tudo certo", c[3], Tom::Ok.cores().1),
        ];
        if c[4] > 0 {
            itens.push((
                Filtro::So(Nivel::Fora),
                "Fora do lote",
                c[4],
                tema().apagado,
            ));
        }
        itens.push((
            Filtro::Todas,
            "Todas",
            self.rodada.resultados.len(),
            tema().tinta,
        ));
        // quantos cabem por linha, com a mesma largura
        let vao = 10.0;
        let cabem = ((ui.available_width() + vao) / (128.0 + vao))
            .floor()
            .max(1.0) as usize;
        let por_linha = itens.len().min(cabem);
        let w = (ui.available_width() - vao * (por_linha - 1) as f32) / por_linha as f32;
        ui.spacing_mut().item_spacing = vec2(vao, vao);
        for linha in itens.chunks(por_linha) {
            ui.horizontal(|ui| {
                for (f, nome, n, cor) in linha {
                    if total_ui(ui, w, nome, *n, *cor, self.filtro == *f) {
                        self.filtro = *f;
                    }
                }
            });
        }
    }

    fn resultados_ui(&mut self, ui: &mut Ui) {
        if self.rodada.resultados.is_empty() {
            if !self.rodada.rodando() {
                nota(
                    ui,
                    "\"Simular tudo\" roda o Simular de cada automação ligada de cada empresa, com os arquivos da \
                     pasta do mês. Nada é gravado. Estoque e Relatórios da Folha ficam de fora (precisam de valores \
                     digitados ou do Domínio aberto).",
                );
            }
            return;
        }
        ui.scope(|ui| self.totais_ui(ui));
        ui.add_space(14.0);
        let mostrar: Vec<usize> = (0..self.rodada.resultados.len())
            .filter(|&i| self.filtro.mostra(self.rodada.resultados[i].nivel))
            .collect();
        let (mut abrir, mut alternar) = (None, None);
        cartao(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(format!("Competência {}", self.rodada.comp_feita))
                    .font(fonte("nav"))
                    .color(tema().tinta),
            );
            ui.add_space(10.0);
            if mostrar.is_empty() {
                let (t, tom) = match self.filtro {
                    _ if self.rodada.rodando() => ("Nada até agora.", Tom::Neutro),
                    Filtro::Atencao => ("Nada precisa de atenção.", Tom::Ok),
                    _ => ("Nenhuma automação nessa situação.", Tom::Neutro),
                };
                crate::comum::tela::aviso(ui, t, tom);
                return;
            }
            ScrollArea::vertical()
                .id_salt("fechar mês resultados")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // a barra de rolagem não fica por cima dos botões
                    ui.set_max_width(ui.available_width() - 12.0);
                    for (n, &i) in mostrar.iter().enumerate() {
                        if n > 0 {
                            ui.add_space(6.0);
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(r, 0.0, tema().linha);
                            ui.add_space(6.0);
                        }
                        match self.linha_ui(ui, i) {
                            Some(Clique::Abrir) => {
                                let a = &self.rodada.resultados[i].alvo;
                                abrir = Some((a.empresa.clone(), a.automacao.clone()));
                            }
                            Some(Clique::Achados) => alternar = Some(i),
                            None => {}
                        }
                    }
                });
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

    fn linha_ui(&self, ui: &mut Ui, i: usize) -> Option<Clique> {
        let r = &self.rodada.resultados[i];
        let mut clique = None;
        let largura = ui.available_width();
        // na janela pequena o achado vai para a linha de baixo
        let estreita = largura < 800.0;
        let (w_emp, w_aut) = if largura > 900.0 {
            (150.0, 200.0)
        } else {
            (110.0, 140.0)
        };
        ui.horizontal(|ui| {
            ui.set_min_height(34.0);
            ui.spacing_mut().item_spacing.x = 10.0;
            let da: Vec<&Resultado> = self
                .rodada
                .resultados
                .iter()
                .filter(|x| x.alvo.empresa == r.alvo.empresa)
                .collect();
            celula(ui, w_emp, |ui| {
                texto(ui, nucleo::central::nome_curto(&r.alvo.empresa), "corpo_m")
                    .on_hover_text(format!("{}\n{}", r.alvo.empresa, resumo_empresa(&da)));
            });
            celula(ui, w_aut, |ui| {
                texto(ui, &r.alvo.nome, "corpo");
            });
            celula(ui, 100.0, |ui| {
                selo_tom(ui, r.nivel.texto(), tom(r.nivel));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(Botao::new("Abrir").estilo(Estilo::Contorno))
                    .clicked()
                {
                    clique = Some(Clique::Abrir);
                }
                if r.achados.len() > 1 {
                    let t = if self.abertos.contains(&i) {
                        "Fechar".to_string()
                    } else {
                        format!("Ver {}", r.achados.len())
                    };
                    if ui.add(Botao::new(&t).estilo(Estilo::Contorno)).clicked() {
                        clique = Some(Clique::Achados);
                    }
                }
                if !estreita {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        texto(ui, &r.resumo, "corpo").on_hover_text(&r.resumo);
                    });
                }
            });
        });
        if estreita {
            texto(ui, &r.resumo, "corpo").on_hover_text(&r.resumo);
        }
        if self.abertos.contains(&i) {
            ui.add_space(4.0);
            ui.indent(("achados", i), |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for a in &r.achados {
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
        clique
    }
}

enum Clique {
    Abrir,
    Achados,
}

/// Coluna de largura fixa, com o texto no meio da altura.
fn celula(ui: &mut Ui, largura: f32, conteudo: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(largura, 34.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(largura);
            conteudo(ui);
        },
    );
}

fn texto(ui: &mut Ui, t: &str, f: &str) -> egui::Response {
    ui.add(egui::Label::new(RichText::new(t).font(fonte(f)).color(tema().tinta)).truncate())
}

/// Cartão com o total e o nome da situação. Devolve se foi clicado.
fn total_ui(ui: &mut Ui, w: f32, nome: &str, n: usize, cor: egui::Color32, atual: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 72.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fundo = if atual || resp.hovered() {
        tema().painel
    } else {
        tema().elevado
    };
    let borda = if atual { tema().apagado } else { tema().linha };
    p.rect(
        r,
        14.0,
        fundo,
        egui::Stroke::new(1.0, borda),
        egui::StrokeKind::Inside,
    );
    let cor = if n == 0 { tema().apagado } else { cor };
    p.text(
        r.min + vec2(14.0, 10.0),
        egui::Align2::LEFT_TOP,
        n,
        fonte("secao"),
        cor,
    );
    p.text(
        pos2(r.left() + 14.0, r.bottom() - 10.0),
        egui::Align2::LEFT_BOTTOM,
        nome,
        fonte("legenda"),
        tema().apagado,
    );
    resp.clicked()
}

impl Automacao for FecharMes {
    fn ui(&mut self, ui: &mut Ui) {
        self.rodada.receber();
        self.topo(ui);
        ui.add_space(14.0);
        self.resultados_ui(ui);
    }

    fn pedido_abrir(&mut self) -> Option<(String, String)> {
        self.pedido.take()
    }
}

#[cfg(test)]
mod testes_tela {
    use super::*;

    #[test]
    fn filtros() {
        let todos = [
            Nivel::Erro,
            Nivel::Falta,
            Nivel::Aviso,
            Nivel::Ok,
            Nivel::Fora,
        ];
        let conta = |f: Filtro| todos.iter().filter(|n| f.mostra(**n)).count();
        assert_eq!(conta(Filtro::Atencao), 3);
        assert_eq!(conta(Filtro::So(Nivel::Ok)), 1);
        assert_eq!(conta(Filtro::Todas), 5);
        assert!(Filtro::So(Nivel::Falta).so_atencao());
        assert!(!Filtro::So(Nivel::Ok).so_atencao());
    }
}
