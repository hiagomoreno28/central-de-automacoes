//! Cadastro da empresa (`FichaEmpresa` da Central Python, v3.2): dados, automações ligadas e, nas EFDs e no
//! Estoque, conta débito, conta crédito e histórico de cada lançamento. Grava pelo `nucleo::ficha::salvar_ficha`
//! (só o que difere do geral), igual ao `cadastro.salvar_ficha`. Cada lançamento diz se segue a regra geral ou se é
//! desta empresa, e a janela conta o que mudou e ainda não foi salvo: fechar com mudança pergunta antes.

use crate::{Central, Tela};
use eframe::egui::{
    self, text::CCursorRange, vec2, Align, Frame, Id, Key, Layout, Margin, RichText, Sense, Stroke,
    TextEdit, Ui,
};
use nucleo::cadastro::{self, Cadastro};
use nucleo::ficha::{self, VARIAVEIS_HISTORICO};
use serde_json::Value;
use std::path::PathBuf;
use visual::{fonte, medir, tema, Botao, Estilo};

/// Os campos de cima: (chave na ficha, rótulo, largura em caracteres).
const CAMPOS: [(&str, &str, f32); 5] = [
    ("nome", "Nome da empresa", 40.0),
    ("codigo_dominio", "Código no Domínio", 10.0),
    ("cnpj", "CNPJ da matriz", 22.0),
    ("filial", "Filial", 10.0),
    ("pasta", "Pasta da empresa", 70.0),
];
const LARGURA_CARACTERE: f32 = 7.5;

/// Uma linha de lançamento na tela (o resto fica na ficha).
struct Linha {
    ligado: bool,
    historico: String,
}

/// A janela de cadastro aberta: a ficha e o que está sendo editado nela.
pub(crate) struct Ficha {
    f: Value,
    titulo: String,
    /// pasta da empresa em cadastro/empresas/ (sem ela: empresa nova)
    pasta_cadastro: Option<PathBuf>,
    campos: Vec<String>,
    /// (automação, ligada), na ordem do catálogo
    ligadas: Vec<(String, bool)>,
    /// (chave da conta, código), na ordem da ficha
    contas: Vec<(String, String)>,
    linhas: Vec<(String, Vec<Linha>)>,
    aba: Option<String>,
    /// histórico em que os botões de variável escrevem
    historico_ativo: Option<Id>,
    /// "Adicionar inventário" aberto, com o nome digitado
    inventario: Option<String>,
    /// a ficha como foi aberta, para contar o que mudou
    original: Value,
    /// tentou fechar com alterações não salvas
    fechando: bool,
    focar_nome: bool,
    focar_inventario: bool,
}

impl Ficha {
    fn new(f: Value, cat: &serde_json::Map<String, Value>, pasta: Option<PathBuf>) -> Self {
        let titulo = match &pasta {
            Some(_) => format!("Cadastro - {}", nucleo::py::texto_ou_vazio(f.get("nome"))),
            None => "Nova empresa".to_string(),
        };
        let ligadas_f: Vec<&str> = nucleo::py::lista(&f, "automacoes")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let ligadas = cat
            .keys()
            .map(|k| (k.clone(), ligadas_f.contains(&k.as_str())))
            .collect();
        let campos = CAMPOS
            .iter()
            .map(|(k, _, _)| match f.get(*k) {
                None | Some(Value::Null) => String::new(),
                Some(v) => nucleo::py::texto(v),
            })
            .collect();
        let mut t = Self {
            f,
            titulo,
            pasta_cadastro: pasta,
            campos,
            ligadas,
            contas: Vec::new(),
            linhas: Vec::new(),
            aba: None,
            historico_ativo: None,
            inventario: None,
            original: Value::Null,
            fechando: false,
            focar_nome: true,
            focar_inventario: false,
        };
        t.espelhar();
        t.recolher();
        t.original = t.f.clone();
        t
    }

    /// Contas e linhas da ficha para a tela (de novo depois de um inventário novo, mantendo o que foi digitado).
    fn espelhar(&mut self) {
        let antes: Vec<(String, String)> = std::mem::take(&mut self.contas);
        if let Some(Value::Object(cs)) = self.f.get("contas") {
            self.contas = cs
                .iter()
                .map(|(k, v)| {
                    let digitado = antes.iter().find(|(a, _)| a == k).map(|(_, c)| c.clone());
                    (k.clone(), digitado.unwrap_or_else(|| nucleo::py::texto(v)))
                })
                .collect();
        }
        self.linhas = match self.f.get("lancamentos") {
            Some(Value::Object(ls)) => ls
                .iter()
                .map(|(aut, linhas)| {
                    let ls = linhas
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|l| Linha {
                            ligado: l["ligado"].as_bool() == Some(true),
                            historico: nucleo::py::texto_ou_vazio(l.get("historico")),
                        })
                        .collect();
                    (aut.clone(), ls)
                })
                .collect(),
            _ => Vec::new(),
        };
    }

    /// Passa o que está na tela para a ficha.
    fn recolher(&mut self) {
        for ((k, _, _), v) in CAMPOS.iter().zip(&self.campos) {
            self.f[*k] = Value::String(v.clone());
        }
        // as que não aparecem nos botões (fora do catálogo) ficam como estão
        let fora: Vec<Value> = nucleo::py::lista(&self.f, "automacoes")
            .iter()
            .filter(|a| !self.ligadas.iter().any(|(k, _)| a.as_str() == Some(k)))
            .cloned()
            .collect();
        let mut auts: Vec<Value> = self
            .ligadas
            .iter()
            .filter(|(_, l)| *l)
            .map(|(k, _)| Value::String(k.clone()))
            .collect();
        auts.extend(fora);
        self.f["automacoes"] = Value::Array(auts);
        let contas: serde_json::Map<String, Value> = self
            .contas
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        self.f["contas"] = Value::Object(contas);
        for (aut, linhas) in &self.linhas {
            if let Some(ls) = self.f["lancamentos"][aut.as_str()].as_array_mut() {
                for (l, t) in ls.iter_mut().zip(linhas) {
                    l["ligado"] = Value::Bool(t.ligado);
                    l["historico"] = Value::String(t.historico.clone());
                }
            }
        }
    }

    /// Quantas coisas mudaram desde que a janela abriu.
    fn mudancas(&mut self) -> usize {
        self.recolher();
        diferencas(&self.original, &self.f)
    }

    fn ligada(&self, aut: &str) -> bool {
        self.ligadas.iter().any(|(k, l)| k == aut && *l)
    }
}

/// Quantos valores são diferentes nas duas fichas. Nas listas de nomes (automações), conta os que entraram e saíram.
fn diferencas(a: &Value, b: &Value) -> usize {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let dos_dois: usize = x
                .iter()
                .map(|(k, v)| y.get(k).map_or(1, |w| diferencas(v, w)))
                .sum();
            dos_dois + y.keys().filter(|k| !x.contains_key(*k)).count()
        }
        (Value::Array(x), Value::Array(y)) if x.iter().chain(y).all(Value::is_string) => {
            x.iter().filter(|v| !y.contains(v)).count()
                + y.iter().filter(|v| !x.contains(v)).count()
        }
        (Value::Array(x), Value::Array(y)) => {
            let iguais: usize = x.iter().zip(y).map(|(v, w)| diferencas(v, w)).sum();
            iguais + x.len().abs_diff(y.len())
        }
        _ => usize::from(a != b),
    }
}

/// O histórico digitado é só desta empresa (em branco ou igual ao geral, vale a regra geral).
fn historico_proprio(digitado: &str, geral: &str) -> bool {
    let t = digitado.trim();
    !t.is_empty() && t != geral
}

/// O que falta no CNPJ digitado. Vazio ou completo: nada.
fn falta_no_cnpj(texto: &str) -> Option<String> {
    let n = texto.chars().filter(char::is_ascii_alphanumeric).count();
    match n {
        0 | 14 => None,
        1..=13 => Some(format!("CNPJ incompleto: tem {n} de 14 dígitos.")),
        _ => Some(format!("CNPJ com dígitos a mais: tem {n}, e são 14.")),
    }
}

/// O que a janela pediu para a Central fazer.
enum Pedido {
    Nada,
    Fechar,
    Salvar,
    PastaCadastro,
    Inventario(String),
}

fn rotulo(ui: &mut Ui, texto: &str) {
    ui.label(
        RichText::new(texto)
            .font(fonte("corpo"))
            .color(tema().tinta),
    );
}

fn campo(ui: &mut Ui, texto: &mut String, largura: f32) -> egui::Response {
    ui.add(
        TextEdit::singleline(texto)
            .font(fonte("corpo"))
            .desired_width(largura)
            .min_size(vec2(largura, 0.0))
            .margin(Margin::symmetric(8, 5)),
    )
}

/// Botão liga/desliga das automações: contorno desligado, jade ligado.
fn chip(ui: &mut Ui, texto: &str, ligado: bool) -> bool {
    let f = fonte("legenda_m");
    let w = visual::medir(ui, texto, f.clone(), f32::INFINITY).x + 20.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let p = ui.painter();
    let (fundo, cor, borda) = if ligado {
        (tema().positivo_fundo, tema().positivo, tema().positivo)
    } else if resp.hovered() {
        (
            visual::tema().sobre,
            tema().tinta,
            visual::tema().linha_campo,
        )
    } else {
        (tema().principal, tema().tinta, visual::tema().linha_campo)
    };
    p.rect_filled(r, 8.0, fundo);
    p.rect_stroke(r, 8.0, Stroke::new(1.0, borda), egui::StrokeKind::Inside);
    p.text(r.center(), egui::Align2::CENTER_CENTER, texto, f, cor);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

impl Ficha {
    fn mostrar(&mut self, ui: &mut Ui, cat: &serde_json::Map<String, Value>) -> Pedido {
        let mut pedido = Pedido::Nada;
        // dados
        egui::Grid::new("dados")
            .num_columns(4)
            .spacing(vec2(12.0, 8.0))
            .show(ui, |ui| {
                for (i, (_, rot, larg)) in CAMPOS.iter().enumerate().take(4) {
                    rotulo(ui, rot);
                    let r = campo(ui, &mut self.campos[i], larg * LARGURA_CARACTERE);
                    if i == 0 && self.focar_nome {
                        r.request_focus();
                        self.focar_nome = false;
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        if let Some(t) = falta_no_cnpj(&self.campos[2]) {
            ui.add_space(4.0);
            ui.label(
                RichText::new(t)
                    .font(fonte("legenda"))
                    .color(tema().vermelho_tinta),
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            // alinhado com os campos de cima
            ui.spacing_mut().item_spacing.x = 12.0;
            let largura = medir(ui, CAMPOS[0].1, fonte("corpo"), f32::INFINITY).x;
            ui.allocate_ui_with_layout(
                vec2(largura, 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(largura);
                    rotulo(ui, CAMPOS[4].1);
                },
            );
            campo(ui, &mut self.campos[4], CAMPOS[4].2 * LARGURA_CARACTERE);
            if cfg!(windows) && ui.add(Botao::new("Procurar")).clicked() {
                if let Some(p) = procurar_pasta("Pasta da empresa", &self.campos[4]) {
                    self.campos[4] = p;
                }
            }
        });

        // automações (liga/desliga)
        ui.add_space(16.0);
        ui.label(
            RichText::new("Automações")
                .font(fonte("legenda_m"))
                .color(tema().apagado),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (k, ligada) in self.ligadas.iter_mut() {
                let a = &cat[k.as_str()];
                let nome = a
                    .get("curto")
                    .or_else(|| a.get("nome"))
                    .and_then(Value::as_str)
                    .unwrap_or(k);
                if chip(ui, nome, *ligada) {
                    *ligada = !*ligada;
                }
            }
        });

        // abas: uma por automação com lançamentos (EFDs, Estoque) ligada
        ui.add_space(16.0);
        let abas: Vec<String> = self
            .linhas
            .iter()
            .map(|(a, _)| a.clone())
            .filter(|a| self.ligada(a))
            .collect();
        if !self.aba.as_ref().is_some_and(|a| abas.contains(a)) {
            self.aba = abas.first().cloned();
        }
        let rodape_h = 60.0;
        let alto = (ui.available_height() - rodape_h).max(120.0);
        ui.allocate_ui(vec2(ui.available_width(), alto), |ui| {
            ui.set_min_height(alto);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for a in &abas {
                    let nome = cat
                        .get(a)
                        .and_then(|x| x.get("nome"))
                        .and_then(Value::as_str)
                        .unwrap_or(a);
                    let atual = self.aba.as_deref() == Some(a.as_str());
                    let texto = RichText::new(nome)
                        .font(fonte("legenda_m"))
                        .color(if atual { tema().tinta } else { tema().apagado });
                    let b = egui::Button::new(texto)
                        .fill(if atual {
                            tema().elevado
                        } else {
                            tema().principal
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if atual {
                                tema().linha
                            } else {
                                tema().principal
                            },
                        ))
                        .corner_radius(egui::CornerRadius {
                            nw: 8,
                            ne: 8,
                            sw: 0,
                            se: 0,
                        })
                        .min_size(vec2(0.0, 30.0));
                    if ui.add(b).clicked() {
                        self.aba = Some(a.clone());
                    }
                }
            });
            if let Some(aba) = self.aba.clone() {
                Frame::NONE
                    .fill(tema().elevado)
                    .stroke(Stroke::new(1.0, tema().linha))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_min_size(vec2(ui.available_width(), ui.available_height() - 8.0));
                        if let Some(p) = self.pagina(ui, &aba) {
                            pedido = p;
                        }
                    });
            } else {
                ui.label(
                    RichText::new("Ligue uma EFD ou o Estoque para editar os lançamentos.")
                        .font(fonte("corpo"))
                        .color(tema().apagado),
                );
            }
        });

        // rodapé
        let mudou = self.mudancas();
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.label(
                RichText::new(match mudou {
                    0 => "Só o que muda nesta empresa fica gravado nela.".to_string(),
                    1 => "1 alteração não salva.".to_string(),
                    n => format!("{n} alterações não salvas."),
                })
                .font(fonte("corpo"))
                .color(if mudou > 0 {
                    tema().ambar_tinta
                } else {
                    tema().apagado
                }),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let salvar = ui.add(Botao::new("Salvar").estilo(Estilo::Primario));
                if visual::dica(salvar, "Gravar no cadastro", Some("Ctrl S")).clicked()
                    || ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::S))
                {
                    pedido = Pedido::Salvar;
                }
                if ui.add(Botao::new("Cancelar")).clicked() {
                    pedido = Pedido::Fechar;
                }
                if self.pasta_cadastro.is_some()
                    && ui.add(Botao::new("Pasta do cadastro")).clicked()
                {
                    pedido = Pedido::PastaCadastro;
                }
            });
        });
        pedido
    }

    /// A aba de uma automação: Ligado, Lançamento, Débito, Crédito e Histórico; embaixo, as variáveis.
    fn pagina(&mut self, ui: &mut Ui, aut: &str) -> Option<Pedido> {
        let mut pedido = None;
        let i_aut = self.linhas.iter().position(|(a, _)| a == aut)?;
        let ficha_linhas: Vec<Value> = nucleo::py::lista(&self.f["lancamentos"], aut).to_vec();
        let cab = |ui: &mut Ui, t: &str| {
            ui.label(
                RichText::new(t)
                    .font(fonte("legenda_m"))
                    .color(tema().apagado),
            );
        };
        // embaixo: as variáveis e, no Estoque, o "Adicionar inventário"
        let embaixo = if aut == "estoque" { 122.0 } else { 74.0 };
        let alto = (ui.available_height() - embaixo).max(80.0);
        egui::ScrollArea::vertical()
            .max_height(alto)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new(("linhas", aut))
                    .num_columns(6)
                    .spacing(vec2(10.0, 6.0))
                    .show(ui, |ui| {
                        for t in [
                            "Ligado",
                            "Lançamento",
                            "Débito",
                            "Crédito",
                            "Regra",
                            "Histórico",
                        ] {
                            cab(ui, t);
                        }
                        ui.end_row();
                        for (i, l) in ficha_linhas.iter().enumerate() {
                            let Some(t) = self.linhas[i_aut].1.get_mut(i) else {
                                continue;
                            };
                            ui.checkbox(&mut t.ligado, "");
                            ui.label(
                                RichText::new(nucleo::py::texto_ou_vazio(l.get("nome")))
                                    .font(fonte("corpo"))
                                    .color(tema().tinta),
                            );
                            for c in ["debito", "credito"] {
                                match l.get(c).and_then(Value::as_str) {
                                    Some(chave) => {
                                        if let Some((_, v)) =
                                            self.contas.iter_mut().find(|(k, _)| k == chave)
                                        {
                                            campo(ui, v, 9.0 * LARGURA_CARACTERE);
                                        } else {
                                            ui.label("");
                                        }
                                    }
                                    None => {
                                        ui.label(
                                            RichText::new("fixa")
                                                .font(fonte("corpo"))
                                                .color(tema().apagado),
                                        );
                                    }
                                }
                            }
                            let geral = nucleo::py::texto_ou_vazio(l.get("historico_geral"));
                            regra_ui(ui, t, &geral);
                            let id = Id::unique(("historico", aut, i));
                            let r = ui.add(
                                TextEdit::singleline(&mut t.historico)
                                    .id(id)
                                    .hint_text(geral)
                                    .font(fonte("corpo"))
                                    .desired_width((ui.available_width() - 8.0).max(260.0))
                                    .margin(Margin::symmetric(8, 5)),
                            );
                            if r.gained_focus() || r.has_focus() {
                                self.historico_ativo = Some(id);
                            }
                            ui.end_row();
                        }
                    });
            });

        // variáveis do histórico e, no Estoque, inventário novo
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "A mesma conta muda junto em todas as linhas que a usam. Histórico em branco usa a regra geral.",
            )
            .font(fonte("legenda"))
            .color(tema().apagado),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new("Inserir no histórico:")
                    .font(fonte("corpo"))
                    .color(tema().apagado),
            );
            ui.add_space(4.0);
            for nome in VARIAVEIS_HISTORICO {
                let b = egui::Button::new(
                    RichText::new(format!("{{{nome}}}")).font(fonte("legenda_m")),
                )
                .min_size(vec2(0.0, 28.0));
                if ui.add(b).clicked() {
                    self.inserir_variavel(ui.ctx(), aut, nome);
                }
            }
        });
        if aut == "estoque" {
            ui.add_space(10.0);
            match &mut self.inventario {
                None => {
                    if ui.add(Botao::new("Adicionar inventário")).clicked() {
                        self.inventario = Some(String::new());
                        self.focar_inventario = true;
                    }
                }
                Some(nome) => {
                    ui.horizontal(|ui| {
                        rotulo(ui, "Nome do inventário (ex.: Produto acabado):");
                        let r = campo(ui, nome, 220.0);
                        if std::mem::take(&mut self.focar_inventario) {
                            r.request_focus();
                        }
                        let enter = (r.has_focus() || r.lost_focus())
                            && ui.input(|i| i.key_pressed(Key::Enter));
                        if ui
                            .add(Botao::new("Adicionar").estilo(Estilo::Primario))
                            .clicked()
                            || enter
                        {
                            pedido = Some(Pedido::Inventario(nome.clone()));
                        }
                        if ui.add(Botao::new("Cancelar")).clicked() {
                            pedido = Some(Pedido::Inventario(String::new()));
                        }
                    });
                }
            }
        }
        pedido
    }

    /// Põe `{nome}` no histórico clicado por último, onde estava o cursor.
    fn inserir_variavel(&mut self, ctx: &egui::Context, aut: &str, nome: &str) {
        let Some(id) = self.historico_ativo else {
            return;
        };
        let Some(i_aut) = self.linhas.iter().position(|(a, _)| a == aut) else {
            return;
        };
        let Some(i) =
            (0..self.linhas[i_aut].1.len()).find(|i| Id::unique(("historico", aut, *i)) == id)
        else {
            return;
        };
        let texto = &mut self.linhas[i_aut].1[i].historico;
        let mut estado = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let total = texto.chars().count();
        let pos = estado
            .cursor
            .char_range()
            .map_or(total, |r| r.primary.index.0.min(total));
        let byte = texto
            .char_indices()
            .nth(pos)
            .map_or(texto.len(), |(b, _)| b);
        let novo = format!("{{{nome}}}");
        texto.insert_str(byte, &novo);
        let fim = egui::text::CCursor::new(pos + novo.chars().count());
        estado.cursor.set_char_range(Some(CCursorRange::one(fim)));
        egui::TextEdit::store_state(ctx, id, estado);
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

/// "Regra geral" ou "Desta empresa", com o histórico do geral de volta num clique.
fn regra_ui(ui: &mut Ui, linha: &mut Linha, geral: &str) {
    ui.horizontal(|ui| {
        ui.set_min_width(178.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        let proprio = historico_proprio(&linha.historico, geral);
        let (t, f, cor) = if proprio {
            ("Desta empresa", "corpo_m", tema().tinta)
        } else {
            ("Regra geral", "corpo", tema().apagado)
        };
        ui.label(RichText::new(t).font(fonte(f)).color(cor));
        if proprio {
            let link = egui::Label::new(
                RichText::new("Voltar à geral")
                    .font(fonte("legenda_m"))
                    .color(tema().acento),
            )
            .sense(Sense::click());
            let resp = ui
                .add(link)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("Histórico da regra geral: {geral}"));
            if resp.clicked() {
                linha.historico = geral.to_string();
            }
        }
    });
}

/// A janela de escolher pasta do Windows, começando na pasta atual.
#[cfg(windows)]
pub(super) fn procurar_pasta(titulo: &str, atual: &str) -> Option<String> {
    let mut d = rfd::FileDialog::new().set_title(titulo);
    if !atual.is_empty() && std::path::Path::new(atual).is_dir() {
        d = d.set_directory(atual);
    }
    d.pick_folder().map(|p| p.display().to_string())
}

#[cfg(not(windows))]
pub(super) fn procurar_pasta(_titulo: &str, _atual: &str) -> Option<String> {
    None
}

impl Central {
    /// Abre a tela de cadastro da empresa `emp` (índice em `empresas`) ou de uma nova.
    pub(crate) fn abrir_ficha(&mut self, emp: Option<usize>) {
        let Some(base) = self.base.clone() else {
            return;
        };
        let cad = Cadastro::da_raiz(&base);
        if !cad.pasta.is_dir() {
            self.avisar(
                "Central",
                format!("Não achei a pasta cadastro/ em\n{}", base.display()),
                true,
            );
            return;
        }
        let (todas, _) = cad.empresas();
        let achada = match emp {
            None => None,
            Some(i) => {
                let nome = self.empresas[i].nome.clone();
                match cadastro::achar(&todas, &nome) {
                    Some(e) => Some(e),
                    None => {
                        self.avisar(
                            "Cadastro",
                            format!("{nome} não foi achada no cadastro/."),
                            false,
                        );
                        return;
                    }
                }
            }
        };
        match ficha::ficha(&cad, achada) {
            Ok(f) => {
                let pasta = achada.map(|e| e.pasta_cadastro.clone());
                self.ficha = Some(Ficha::new(f, &self.cat, pasta));
            }
            Err(e) => self.avisar("Cadastro", e.to_string(), true),
        }
    }

    /// A janela de cadastro, por cima da Central (1100 x 720, como a da Python).
    pub(crate) fn janela_ficha(&mut self, ctx: &egui::Context) {
        let Some(mut t) = self.ficha.take() else {
            return;
        };
        let mut aberta = true;
        let mut pedido = Pedido::Nada;
        let tela = ctx.content_rect();
        let tamanho = vec2(
            1100.0_f32.min(tela.width() - 24.0),
            900.0_f32.min(tela.height() - 24.0),
        );
        egui::Window::new(RichText::new(t.titulo.clone()).font(fonte("nav")))
            .id(Id::unique("ficha"))
            .open(&mut aberta)
            .collapsible(false)
            .resizable(false)
            .fixed_size(tamanho - vec2(48.0, 60.0))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(
                Frame::window(&ctx.global_style())
                    .fill(tema().principal)
                    .inner_margin(Margin::symmetric(24, 16)),
            )
            .show(ctx, |ui| {
                pedido = t.mostrar(ui, &self.cat);
            });
        let perguntando = t.fechando;
        if perguntando {
            pedido = Pedido::Nada;
            aberta = true;
            let mudou = t.mudancas();
            match automacoes::comum::tela::modal(
                ctx,
                "fechar o cadastro",
                "Salvar antes de fechar?",
                &format!(
                    "Você tem {}. Se descartar, o cadastro continua como estava.",
                    super::plural(mudou, "alteração não salva", "alterações não salvas")
                ),
                &["Salvar", "Descartar", "Continuar editando"],
            ) {
                Some(0) => {
                    t.fechando = false;
                    pedido = Pedido::Salvar;
                }
                Some(1) => return,
                Some(_) => t.fechando = false,
                None => {}
            }
        }
        // Esc fecha (se não houver aviso por cima)
        if !perguntando
            && self.avisos.is_empty()
            && t.inventario.is_none()
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            aberta = false;
        }
        if !aberta || matches!(pedido, Pedido::Fechar) {
            if t.mudancas() > 0 {
                t.fechando = true;
                self.ficha = Some(t);
            }
            return;
        }
        match pedido {
            Pedido::Nada | Pedido::Fechar => {}
            Pedido::PastaCadastro => {
                if let Some(p) = &t.pasta_cadastro {
                    self.abrir_pasta(&p.display().to_string());
                }
            }
            Pedido::Inventario(nome) if nome.trim().is_empty() => t.inventario = None,
            Pedido::Inventario(nome) => {
                t.recolher();
                match ficha::inventario_novo(&mut t.f, &nome) {
                    Ok(_) => {
                        t.inventario = None;
                        t.espelhar();
                    }
                    Err(e) => self.avisar("Cadastro", e.to_string(), true),
                }
            }
            Pedido::Salvar => {
                t.recolher();
                let Some(base) = self.base.clone() else {
                    return;
                };
                match ficha::salvar_ficha(&Cadastro::da_raiz(&base), &t.f) {
                    Ok(pasta) => {
                        self.depois_de_salvar(&pasta);
                        return;
                    }
                    Err(e) => self.avisar("Cadastro", e.to_string(), true),
                }
            }
        }
        self.ficha = Some(t);
    }

    /// Recarrega, fica na empresa salva (se a tela dela estava aberta) e mostra a validação dela.
    fn depois_de_salvar(&mut self, pasta: &std::path::Path) {
        let na_empresa = matches!(self.tela, Tela::Empresa(_));
        self.carregar();
        let i = self
            .empresas
            .iter()
            .position(|e| e.cadastro.as_deref() == Some(pasta));
        if let (true, Some(i)) = (na_empresa, i) {
            self.tela = Tela::Empresa(i);
        }
        if let Some(i) = i {
            self.validar(Some(i));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn conta_o_que_mudou() {
        let a = json!({"nome": "Tecmobil", "automacoes": ["rj", "estoque"],
            "contas": {"pis": "10"}, "lancamentos": {"efd": [{"id": 1, "ligado": true}]}});
        assert_eq!(diferencas(&a, &a), 0);
        let mut b = a.clone();
        b["nome"] = json!("Tecmobil 2");
        b["automacoes"] = json!(["estoque", "folha"]);
        b["lancamentos"]["efd"][0]["ligado"] = json!(false);
        // o nome, a que saiu, a que entrou e a linha desligada
        assert_eq!(diferencas(&a, &b), 4);
        // só a ordem não é mudança
        b = a.clone();
        b["automacoes"] = json!(["estoque", "rj"]);
        assert_eq!(diferencas(&a, &b), 0);
    }

    #[test]
    fn abrir_a_ficha_nao_e_mudanca() {
        let f = json!({"id": null, "nome": "Tecmobil", "automacoes": ["fora", "rj"], "contas": {"pis": null},
            "lancamentos": {"efd_icms": [{"id": 1, "ligado": true, "historico": "ICMS"}]}});
        let cat = json!({"rj": {"nome": "RJ"}, "estoque": {"nome": "Estoque"}});
        let mut t = Ficha::new(f, cat.as_object().unwrap(), None);
        assert_eq!(t.mudancas(), 0);
        t.linhas[0].1[0].historico = "ICMS a recolher".into();
        assert_eq!(t.mudancas(), 1);
        t.linhas[0].1[0].historico = "ICMS".into();
        assert_eq!(t.mudancas(), 0);
    }

    #[test]
    fn regra_geral_ou_desta_empresa() {
        assert!(!historico_proprio("  ", "ICMS"));
        assert!(!historico_proprio("ICMS ", "ICMS"));
        assert!(historico_proprio("ICMS da filial", "ICMS"));
    }

    #[test]
    fn cnpj() {
        assert_eq!(falta_no_cnpj(""), None);
        assert_eq!(falta_no_cnpj("00.000.000/0001-00"), None);
        assert!(falta_no_cnpj("00.000.000/0001")
            .unwrap()
            .contains("12 de 14"));
        assert!(falta_no_cnpj("00.000.000/0001-000")
            .unwrap()
            .contains("a mais"));
    }
}
