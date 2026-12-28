//! Tela dos Apontamentos: "Conferir agora" roda a conferência em segundo plano; a lista à esquerda, os mais graves
//! primeiro, e o detalhe à direita (embaixo, na janela pequena), com "Marcar corrigido", "Descartar com motivo" e
//! "Abrir a automação". J e K (ou as setas) andam na lista.

use super::*;
use crate::comum::tela::{abas, cabecalho, cartao, combo, divisor, nota, selo_tom, Tom};
use crate::fechar_mes::rodada::Rodada;
use crate::fechar_mes::tela::tom;
use crate::fechar_mes::Alvo;
use crate::Automacao;
use eframe::egui::{
    self, vec2, Align, CursorIcon, Key, Layout, RichText, ScrollArea, Sense, TextEdit, Ui,
};
use nucleo::central::nome_curto;
use std::collections::BTreeSet;
use visual::{fonte, tecla, tema, Botao, Estilo};

pub const NOME: &str = "Apontamentos";
const TODAS: &str = "Todas";
const ALTURA: f32 = 54.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ver {
    Pendentes,
    Erros,
    Avisos,
    Descartados,
}

pub struct Apontamentos {
    base: PathBuf,
    rodada: Rodada,
    lista: Vec<Apontamento>,
    /// quantos resultados já entraram na `lista`
    lidos: usize,
    marcas: Option<Marcas>,
    /// marcados como corrigidos depois da última conferência
    corrigidos_agora: BTreeSet<Chave>,
    ver: Ver,
    empresa: String,
    automacao: String,
    escolhido: Option<Chave>,
    motivo: String,
    /// a última decisão, para o "Desfazer": o que foi feito, qual apontamento e o que valia antes
    ultima: Option<(String, Chave, Option<Marca>)>,
    erro: Option<String>,
    copiado: bool,
    pedido: Option<(String, String)>,
}

impl Apontamentos {
    /// `base` = pasta dos dados da Central, onde fica o `apontamentos.json`.
    pub fn new(base: PathBuf, alvos: Vec<Alvo>) -> Self {
        Self {
            base,
            rodada: Rodada::new(alvos),
            lista: Vec::new(),
            lidos: 0,
            marcas: None,
            corrigidos_agora: BTreeSet::new(),
            ver: Ver::Pendentes,
            empresa: TODAS.into(),
            automacao: TODAS.into(),
            escolhido: None,
            motivo: String::new(),
            ultima: None,
            erro: None,
            copiado: false,
            pedido: None,
        }
    }

    fn conferir(&mut self, ctx: &egui::Context) {
        if !self.rodada.iniciar(ctx) {
            return;
        }
        self.lista.clear();
        self.lidos = 0;
        self.corrigidos_agora.clear();
        self.escolhido = None;
        self.ultima = None;
        self.copiado = false;
        self.erro = None;
        self.marcas = match Marcas::ler(&self.base, &self.rodada.comp_feita) {
            Ok(m) => Some(m),
            Err(e) => {
                self.erro = Some(e);
                None
            }
        };
    }

    fn marca(&self, a: &Apontamento) -> Option<&Marca> {
        self.marcas.as_ref()?.todas.get(&a.chave())
    }

    fn descartado(&self, a: &Apontamento) -> bool {
        matches!(
            self.marca(a),
            Some(Marca {
                situacao: Situacao::Descartado(_),
                ..
            })
        )
    }

    fn pendente(&self, a: &Apontamento) -> bool {
        !self.descartado(a) && !self.corrigidos_agora.contains(&a.chave())
    }

    fn no_filtro(&self, a: &Apontamento) -> bool {
        (self.empresa == TODAS || self.empresa == a.empresa)
            && (self.automacao == TODAS || self.automacao == a.nome)
    }

    fn mostra(&self, ver: Ver, a: &Apontamento) -> bool {
        self.no_filtro(a)
            && match ver {
                Ver::Pendentes => self.pendente(a),
                Ver::Erros => self.pendente(a) && a.nivel == Nivel::Erro,
                Ver::Avisos => self.pendente(a) && a.nivel == Nivel::Aviso,
                Ver::Descartados => self.descartado(a),
            }
    }

    fn visiveis(&self) -> Vec<Apontamento> {
        self.lista
            .iter()
            .filter(|a| self.mostra(self.ver, a))
            .cloned()
            .collect()
    }

    /// Grava a decisão; o escolhido passa a ser o vizinho dele na lista.
    fn decidir(&mut self, a: &Apontamento, nova: Option<Situacao>, texto: &str) {
        let k = a.chave();
        let antes = self.visiveis();
        let pos = antes.iter().position(|x| x == a).unwrap_or(0);
        let corrigiu = nova == Some(Situacao::Corrigido);
        if !self.gravar(&k, nova.map(hoje), corrigiu, texto) {
            return;
        }
        self.motivo.clear();
        let agora = self.visiveis();
        self.escolhido = agora
            .get(pos.min(agora.len().saturating_sub(1)))
            .map(Apontamento::chave);
    }

    fn gravar(&mut self, k: &Chave, nova: Option<Marca>, corrigiu: bool, texto: &str) -> bool {
        let Some(m) = &mut self.marcas else {
            return false;
        };
        match m.marcar(k, nova) {
            Ok(antes) => {
                if corrigiu {
                    self.corrigidos_agora.insert(k.clone());
                } else {
                    self.corrigidos_agora.remove(k);
                }
                self.ultima = Some((texto.to_string(), k.clone(), antes));
                self.erro = None;
                true
            }
            Err(e) => {
                self.erro = Some(e);
                false
            }
        }
    }

    fn desfazer(&mut self) {
        let Some((_, k, antes)) = self.ultima.take() else {
            return;
        };
        if self.gravar(&k, antes, false, "") {
            self.ultima = None;
            self.escolhido = Some(k);
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let rodando = self.rodada.rodando();
        let mut conferir = false;
        let n = self.lista.iter().filter(|a| self.pendente(a)).count();
        let sub = if self.rodada.comp_feita.is_empty() {
            "Os erros e avisos de todas as empresas numa lista só".to_string()
        } else {
            format!(
                "{n} para resolver em {}, os mais graves primeiro",
                self.rodada.comp_feita
            )
        };
        cabecalho(ui, NOME, &sub, |ui| {
            if rodando {
                if ui.add(Botao::new("Parar")).clicked() {
                    self.rodada.parar();
                }
            } else if ui
                .add(Botao::new("Conferir agora").estilo(Estilo::Primario))
                .clicked()
            {
                conferir = true;
            }
            if !rodando && !self.lista.is_empty() {
                let t = if self.copiado {
                    "Copiado"
                } else {
                    "Copiar lista"
                };
                if ui.add(Botao::new(t)).clicked() {
                    ui.ctx().copy_text(self.texto_da_lista());
                    self.copiado = true;
                }
            }
        });
        ui.add_space(14.0);
        conferir |= self.rodada.entrada_ui(ui);
        if conferir {
            self.conferir(ui.ctx());
        }
    }

    fn texto_da_lista(&self) -> String {
        let mut t = format!("Apontamentos · {}\n", self.rodada.comp_feita);
        for a in self.visiveis() {
            t.push_str(&format!(
                "[{}] {} · {}: {}\n",
                a.nivel.texto(),
                a.empresa,
                a.nome,
                a.texto
            ));
        }
        t
    }

    fn filtros_ui(&mut self, ui: &mut Ui) {
        let conta = |v: Ver| self.lista.iter().filter(|a| self.mostra(v, a)).count();
        let itens = [
            (
                Ver::Pendentes,
                format!("Pendentes ({})", conta(Ver::Pendentes)),
            ),
            (Ver::Erros, format!("Erros ({})", conta(Ver::Erros))),
            (Ver::Avisos, format!("Avisos ({})", conta(Ver::Avisos))),
            (
                Ver::Descartados,
                format!("Descartados ({})", conta(Ver::Descartados)),
            ),
        ];
        let opcoes = |f: fn(&Apontamento) -> &String| {
            let v: BTreeSet<String> = self.lista.iter().map(|a| f(a).clone()).collect();
            v
        };
        let (empresas, automacoes) = (opcoes(|a| &a.empresa), opcoes(|a| &a.nome));
        let antes = (self.ver, self.empresa.clone(), self.automacao.clone());
        let larga = ui.available_width() >= 820.0;
        if !larga {
            abas(ui, &itens, &mut self.ver);
            ui.add_space(8.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if larga {
                ui.scope(|ui| abas(ui, &itens, &mut self.ver));
            }
            let nome = if self.empresa == TODAS {
                "Todas as empresas".to_string()
            } else {
                nome_curto(&self.empresa).to_string()
            };
            combo(ui, "empresa dos apontamentos", &nome, 170.0, |ui| {
                ui.selectable_value(&mut self.empresa, TODAS.into(), "Todas as empresas");
                for e in &empresas {
                    ui.selectable_value(&mut self.empresa, e.clone(), nome_curto(e));
                }
            });
            let nome = if self.automacao == TODAS {
                "Todas as automações".to_string()
            } else {
                self.automacao.clone()
            };
            combo(ui, "automação dos apontamentos", &nome, 210.0, |ui| {
                ui.selectable_value(&mut self.automacao, TODAS.into(), "Todas as automações");
                for a in &automacoes {
                    ui.selectable_value(&mut self.automacao, a.clone(), a);
                }
            });
        });
        if antes != (self.ver, self.empresa.clone(), self.automacao.clone()) {
            self.copiado = false;
        }
    }

    fn vazio_ui(&self, ui: &mut Ui) {
        let (t, tom) = match self.ver {
            _ if self.rodada.rodando() => ("Nada até agora.", Tom::Neutro),
            Ver::Descartados => ("Nenhum apontamento descartado.", Tom::Neutro),
            _ if self.lista.iter().any(|a| self.pendente(a)) => {
                ("Nenhum apontamento com esses filtros.", Tom::Neutro)
            }
            _ => ("Nenhum apontamento pendente nesta competência.", Tom::Ok),
        };
        crate::comum::tela::aviso(ui, t, tom);
    }

    fn lista_ui(&mut self, ui: &mut Ui, l: &[Apontamento], altura: f32, rolar: bool) {
        cartao(ui, |ui| {
            ui.set_width(ui.available_width());
            if l.is_empty() {
                self.vazio_ui(ui);
                return;
            }
            ui.spacing_mut().item_spacing.y = 2.0;
            ScrollArea::vertical()
                .id_salt("lista de apontamentos")
                .max_height(altura)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 12.0);
                    for a in l {
                        let k = a.chave();
                        let atual = self.escolhido.as_ref() == Some(&k);
                        let resp = linha_ui(ui, a, atual);
                        if atual && rolar {
                            resp.scroll_to_me(None);
                        }
                        if resp.clicked() && !atual {
                            self.escolhido = Some(k);
                            self.motivo.clear();
                        }
                    }
                });
        });
    }

    fn detalhe_ui(&mut self, ui: &mut Ui, a: &Apontamento) {
        let marca = self.marca(a).cloned();
        let pode = self.marcas.is_some();
        cartao(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal_wrapped(|ui| {
                selo_tom(ui, a.nivel.texto(), tom(a.nivel));
                ui.label(
                    RichText::new(format!("{} · {}", nome_curto(&a.empresa), a.nome))
                        .font(fonte("corpo_m"))
                        .color(tema().tinta),
                )
                .on_hover_text(&a.empresa);
            });
            ui.add(
                egui::Label::new(
                    RichText::new(&a.texto)
                        .font(fonte("corpo"))
                        .color(tema().tinta),
                )
                .wrap(),
            );
            if ui.add(Botao::new("Abrir a automação")).clicked() {
                self.pedido = Some((a.empresa.clone(), a.automacao.clone()));
            }
            divisor(ui);
            match &marca {
                Some(Marca {
                    situacao: Situacao::Descartado(motivo),
                    data,
                }) => {
                    nota(ui, &format!("Descartado em {data}. Motivo: {motivo}"));
                    if ui.add(Botao::new("Voltar para a lista")).clicked() {
                        self.decidir(a, None, "Voltou para a lista");
                    }
                    return;
                }
                Some(Marca { data, .. }) => {
                    crate::comum::tela::aviso(
                        ui,
                        &format!("Marcado como corrigido em {data}, mas a conferência ainda acha."),
                        Tom::Atencao,
                    );
                }
                None => {}
            }
            if ui
                .add(
                    Botao::new("Marcar corrigido")
                        .estilo(Estilo::Primario)
                        .ativo(pode),
                )
                .clicked()
            {
                self.decidir(a, Some(Situacao::Corrigido), "Marcado como corrigido");
                return;
            }
            crate::comum::tela::rotulo(ui, "Motivo, se for descartar");
            ui.add(
                TextEdit::singleline(&mut self.motivo)
                    .hint_text("Ex.: estorno lançado em dezembro")
                    .font(fonte("corpo"))
                    .margin(vec2(10.0, 8.0))
                    .desired_width(f32::INFINITY),
            );
            let motivo = self.motivo.trim().to_string();
            if ui
                .add(Botao::new("Descartar com motivo").ativo(pode && !motivo.is_empty()))
                .clicked()
            {
                self.decidir(a, Some(Situacao::Descartado(motivo)), "Descartado");
            }
        });
    }

    fn rodape_ui(&mut self, ui: &mut Ui) {
        if let Some(e) = &self.erro {
            crate::comum::tela::aviso(ui, e, Tom::Erro);
            ui.add_space(10.0);
        }
        let mut desfazer = false;
        if let Some((t, k, _)) = &self.ultima {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.set_min_height(34.0);
                ui.label(
                    RichText::new(format!("{t}: {}", nome_curto(&k.0)))
                        .font(fonte("corpo"))
                        .color(tema().tinta),
                );
                desfazer = ui.add(Botao::new("Desfazer")).clicked();
            });
            ui.add_space(10.0);
        }
        if desfazer {
            self.desfazer();
        }
    }

    fn conteudo(&mut self, ui: &mut Ui) {
        if self.rodada.comp_feita.is_empty() {
            nota(
                ui,
                "\"Conferir agora\" roda as automações de todas as empresas com os arquivos da pasta do mês, sem \
                 gerar TXT. Só fica gravado o que você marcar como corrigido ou descartar.",
            );
            return;
        }
        self.filtros_ui(ui);
        ui.add_space(12.0);
        self.rodape_ui(ui);
        let faltas = com_falta(&self.rodada.resultados);
        if faltas > 0 {
            nota(
                ui,
                &format!(
                    "Falta arquivo em {faltas} automação(ões), que podem ter mais apontamentos. Veja quais em \
                     \"Fechar o mês em lote\"."
                ),
            );
            ui.add_space(10.0);
        }
        let l = self.visiveis();
        let mut pos = l
            .iter()
            .position(|a| self.escolhido.as_ref() == Some(&a.chave()));
        if pos.is_none() && !l.is_empty() {
            pos = Some(0);
        }
        let ctx = ui.ctx().clone();
        let desce = tecla(&ctx, Key::J) || tecla(&ctx, Key::ArrowDown);
        let sobe = tecla(&ctx, Key::K) || tecla(&ctx, Key::ArrowUp);
        if let Some(p) = &mut pos {
            if desce {
                *p = (*p + 1).min(l.len() - 1);
            }
            if sobe {
                *p = p.saturating_sub(1);
            }
        }
        let novo = pos.map(|p| l[p].chave());
        if novo != self.escolhido {
            self.motivo.clear();
            self.escolhido = novo;
        }
        let atual = pos.map(|p| l[p].clone());
        let rolar = desce || sobe;
        let altura = (ui.available_height() - 40.0).max(180.0);
        let largura = ui.available_width();
        if largura >= 820.0 {
            let vao = 14.0;
            let esq = (largura - vao) * 0.56;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = vao;
                ui.allocate_ui_with_layout(vec2(esq, altura), Layout::top_down(Align::Min), |ui| {
                    self.lista_ui(ui, &l, altura, rolar)
                });
                if let Some(a) = &atual {
                    ui.allocate_ui_with_layout(
                        vec2(largura - vao - esq, altura),
                        Layout::top_down(Align::Min),
                        |ui| self.detalhe_ui(ui, a),
                    );
                }
            });
        } else {
            self.lista_ui(ui, &l, 4.0 * (ALTURA + 2.0), rolar);
            if let Some(a) = &atual {
                ui.add_space(12.0);
                self.detalhe_ui(ui, a);
            }
        }
    }
}

fn hoje(situacao: Situacao) -> Marca {
    Marca {
        situacao,
        data: chrono::Local::now().format("%d/%m/%Y").to_string(),
    }
}

/// Linha da lista: o texto em cima; embaixo, a empresa e a automação; o selo à direita.
fn linha_ui(ui: &mut Ui, a: &Apontamento, atual: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if atual || resp.hovered() {
        ui.painter().rect_filled(r, 10.0, tema().painel);
    }
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(r.shrink2(vec2(10.0, 7.0)))
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            selo_tom(ui, a.nivel.texto(), tom(a.nivel));
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut linha = |t: &str, f: &str, cor| {
                    ui.add(
                        egui::Label::new(RichText::new(t).font(fonte(f)).color(cor))
                            .truncate()
                            .selectable(false),
                    );
                };
                linha(&a.texto, "corpo_m", tema().tinta);
                linha(
                    &format!("{} · {}", nome_curto(&a.empresa), a.nome),
                    "legenda",
                    tema().apagado,
                );
            });
        },
    );
    resp
}

impl Automacao for Apontamentos {
    fn ui(&mut self, ui: &mut Ui) {
        self.rodada.receber();
        if self.rodada.resultados.len() != self.lidos {
            self.lidos = self.rodada.resultados.len();
            self.lista = juntar(&self.rodada.resultados);
        }
        self.topo(ui);
        ui.add_space(14.0);
        self.conteudo(ui);
    }

    fn pedido_abrir(&mut self) -> Option<(String, String)> {
        self.pedido.take()
    }
}
