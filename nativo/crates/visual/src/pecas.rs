//! As peças do `visual.py` no egui: `Botao`, `Pilula`, o fundo do `Bloco(..., elevado=True)` e `iniciais`.

use crate::{
    fonte, icone, APAGADO, BRILHO, CONTAGEM, ELEVADO, INATIVO, LINHA, LINHA_CAMPO, SOBRE, SOMBRA,
    TINTA, TRILHO, TRILHO_ATIVO, TRILHO_TINTA,
};
use eframe::egui::{
    pos2, vec2, Align, Align2, Color32, CursorIcon, FontId, Layout, Painter, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2, Widget,
};

/// Estilos do `Botao`: comum, escuro (um por tela) e sem borda.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Estilo {
    Contorno,
    Primario,
    Fantasma,
}

/// Botão de cantos arredondados de 36 px. `icone("seta")` põe a seta ↗ depois do texto (os outros, antes);
/// `min_texto` reserva a largura de outro texto ("Abrindo..."), para o botão não mudar de tamanho.
pub struct Botao<'a> {
    texto: &'a str,
    estilo: Estilo,
    icone: Option<&'static str>,
    min_texto: &'a str,
    ativo: bool,
}

impl<'a> Botao<'a> {
    pub fn new(texto: &'a str) -> Self {
        Self {
            texto,
            estilo: Estilo::Contorno,
            icone: None,
            min_texto: "",
            ativo: true,
        }
    }
    pub fn estilo(mut self, estilo: Estilo) -> Self {
        self.estilo = estilo;
        self
    }
    pub fn icone(mut self, nome: &'static str) -> Self {
        self.icone = Some(nome);
        self
    }
    pub fn min_texto(mut self, texto: &'a str) -> Self {
        self.min_texto = texto;
        self
    }
    pub fn ativo(mut self, ativo: bool) -> Self {
        self.ativo = ativo;
        self
    }
}

impl Widget for Botao<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let f = fonte("corpo_m");
        let larg_txt = medir(ui, self.texto, f.clone(), f32::INFINITY)
            .x
            .max(medir(ui, self.min_texto, f.clone(), f32::INFINITY).x);
        let ic = if self.icone.is_some() { 24.0 } else { 0.0 };
        let tam = vec2(12.0 + larg_txt + ic + 12.0, 36.0);
        let sentido = if self.ativo {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (ret, resp) = ui.allocate_exact_size(tam, sentido);
        let (fundo, hover, cor_txt, borda) = match self.estilo {
            Estilo::Contorno => (None, SOBRE, TINTA, Some(LINHA_CAMPO)),
            Estilo::Primario => (Some(TRILHO), TRILHO_ATIVO, TRILHO_TINTA, None),
            Estilo::Fantasma => (None, SOBRE, TINTA, None),
        };
        let p = ui.painter();
        let ret_d = ret.shrink(0.5);
        let cor_fundo = if resp.hovered() && self.ativo {
            Some(hover)
        } else {
            fundo
        };
        if let Some(c) = cor_fundo {
            p.rect_filled(ret_d, 10.0, c);
        }
        if resp.has_focus() {
            p.rect_stroke(ret_d, 10.0, Stroke::new(2.0, TINTA), StrokeKind::Inside);
        } else if let Some(b) = borda {
            p.rect_stroke(ret_d, 10.0, Stroke::new(1.0, b), StrokeKind::Inside);
        }
        let cor = if self.ativo { cor_txt } else { INATIVO };
        let depois = self.icone == Some("seta");
        let x = if depois || self.icone.is_none() {
            12.0
        } else {
            12.0 + ic
        };
        p.text(
            pos2(ret.left() + x, ret.center().y),
            Align2::LEFT_CENTER,
            self.texto,
            f,
            cor,
        );
        if let Some(nome) = self.icone {
            let ix = if depois { 12.0 + larg_txt + 8.0 } else { 12.0 };
            icone(
                p,
                nome,
                pos2(ret.left() + ix, ret.center().y - 8.0),
                16.0,
                cor,
            );
        }
        if self.ativo {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}

/// `Botao(...)` comum ou escuro, sem ícone.
pub fn botao(ui: &mut Ui, texto: &str, estilo: Estilo) -> Response {
    ui.add(Botao::new(texto).estilo(estilo))
}

/// Pílula de contagem (CountBadge) ou selo com ponto ("Aberta"); `forte` = escura, para o que pede ação.
pub fn pilula(ui: &mut Ui, texto: &str, forte: bool, ponto: bool) -> Response {
    let f = fonte("contagem");
    let pto = if ponto { 12.0 } else { 0.0 };
    let w = (medir(ui, texto, f.clone(), f32::INFINITY).x + 12.0 + pto).max(20.0);
    let (ret, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(ret, 10.0, if forte { TRILHO } else { CONTAGEM });
    if ponto {
        p.circle_filled(pos2(ret.left() + 11.0, ret.center().y), 3.0, TINTA);
    }
    p.text(
        pos2(ret.left() + (w + pto) / 2.0, ret.center().y),
        Align2::CENTER_CENTER,
        texto,
        f,
        if forte { TRILHO_TINTA } else { APAGADO },
    );
    resp
}

/// Fundo do cartão elevado (`Bloco(..., elevado=True)`): sombra `SOMBRA` 2 px abaixo, a cor, a borda (hover)
/// e o brilho de 1 px no topo. Ocupa `ret` inteiro; o conteúdo fica 3 px acima do fim (a sombra).
pub fn bloco_elevado(p: &Painter, ret: Rect, raio: f32, cor: Color32, borda: Option<Stroke>) {
    let base = Rect::from_min_max(ret.min, pos2(ret.max.x, ret.max.y - 2.0));
    p.rect_filled(base.translate(vec2(0.0, 2.0)), raio, SOMBRA);
    p.rect_filled(base, raio, cor);
    if let Some(b) = borda {
        p.rect_stroke(base, raio, b, StrokeKind::Inside);
    }
    p.line_segment(
        [
            pos2(ret.left() + raio, ret.top() + 1.0),
            pos2(ret.right() - raio, ret.top() + 1.0),
        ],
        Stroke::new(1.0, BRILHO),
    );
}

/// Chip de filtro em cápsula (raio 15, 30 px): o ligado escuro (`TRILHO`), os outros brancos com contorno.
/// `cor` põe o pontinho da cor antes do texto (departamento, situação). Os filtros do Mês e as abas das
/// automações.
pub fn chip(ui: &mut Ui, texto: &str, ligado: bool, cor: Option<Color32>) -> Response {
    let f = fonte("legenda_m");
    let w = medir(ui, texto, f.clone(), f32::INFINITY).x
        + 24.0
        + if cor.is_some() { 14.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let p = ui.painter();
    if ligado {
        p.rect_filled(r, 15.0, TRILHO);
    } else {
        p.rect_filled(r, 15.0, if resp.hovered() { SOBRE } else { ELEVADO });
        p.rect_stroke(r, 15.0, Stroke::new(1.0, LINHA), StrokeKind::Inside);
    }
    if resp.has_focus() {
        p.rect_stroke(r, 15.0, Stroke::new(2.0, TINTA), StrokeKind::Inside);
    }
    let mut x = r.left() + 12.0;
    if let Some(c) = cor {
        p.circle_filled(pos2(x + 4.0, r.center().y), 4.0, c);
        x += 14.0;
    }
    p.text(
        pos2(x, r.center().y),
        Align2::LEFT_CENTER,
        texto,
        f,
        if ligado { TRILHO_TINTA } else { TINTA },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Selo de raio 6 com texto pequeno (departamento, situação, "não encontrado"), no fundo claro e com a
/// tinta escura do mesmo tom (`*_FUNDO`, `*_TINTA`).
pub fn selo(ui: &mut Ui, texto: &str, fundo: Color32, cor: Color32) -> Response {
    let f = fonte("contagem");
    let w = medir(ui, texto, f.clone(), f32::INFINITY).x + 12.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
    ui.painter().rect_filled(r, 6.0, fundo);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, texto, f, cor);
    resp
}

/// Título da página (`titulo`) com o subtítulo em legenda embaixo; as ações (da direita para a esquerda)
/// ficam à direita, alinhadas à base. O mesmo cabeçalho das telas principais e das automações.
pub fn cabecalho(ui: &mut Ui, titulo: &str, subtitulo: &str, acoes: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(titulo).font(fonte("titulo")).color(TINTA));
            if !subtitulo.is_empty() {
                ui.label(
                    RichText::new(subtitulo)
                        .font(fonte("legenda"))
                        .color(APAGADO),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            acoes(ui);
        });
    });
}

/// Tamanho do texto na fonte, quebrando em `largura` (`f32::INFINITY` = sem quebra).
pub fn medir(ui: &Ui, texto: &str, f: FontId, largura: f32) -> Vec2 {
    ui.fonts_mut(|fs| fs.layout(texto.to_owned(), f, TINTA, largura).size())
}

/// Duas letras para a marca da empresa: as iniciais das duas primeiras palavras (sem LTDA, parênteses...).
pub fn iniciais(nome: &str) -> String {
    const FORA: [&str; 9] = ["LTDA", "ME", "EPP", "SA", "S/A", "DE", "DA", "DO", "E"];
    let limpo = nome.replace(['(', ')'], " ");
    let palavras: Vec<&str> = limpo
        .split_whitespace()
        .filter(|p| p.chars().next().is_some_and(char::is_alphanumeric))
        .filter(|p| !FORA.contains(&p.to_uppercase().as_str()))
        .collect();
    match palavras.as_slice() {
        [] => "?".into(),
        [uma] => uma.chars().take(2).collect::<String>().to_uppercase(),
        [a, b, ..] => a
            .chars()
            .take(1)
            .chain(b.chars().take(1))
            .collect::<String>()
            .to_uppercase(),
    }
}

#[cfg(test)]
mod testes {
    use super::iniciais;

    #[test]
    fn iniciais_como_no_python() {
        assert_eq!(iniciais("Cd Produtos (Norte Supermercados)"), "CP");
        assert_eq!(iniciais("Perrone Móveis LTDA"), "PM");
        assert_eq!(iniciais("Tecmobil"), "TE");
        assert_eq!(iniciais("Casa da Ração"), "CR");
        assert_eq!(iniciais("- ME"), "?");
    }
}
