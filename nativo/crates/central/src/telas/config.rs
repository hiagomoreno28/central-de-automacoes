//! Configurações: o tema, com uma amostra de cada um; o cadastro (conferir e recarregar); a pasta dos dados e o
//! `central.json`; a cópia de segurança (`copia.rs`); os atalhos de teclado e a versão. Tudo vale só para este computador.

use super::cabecalho;
use crate::{Central, VERSAO};
use eframe::egui::{
    self, pos2, vec2, Align, CursorIcon, Layout, Painter, Rect, RichText, Sense, Stroke,
    StrokeKind, ThemePreference, Ui,
};
use visual::{fonte, secao, tema, Botao, Tema, CLARO, ESCURO};

const TEMAS: [(ThemePreference, &str); 3] = [
    (ThemePreference::Light, "Claro"),
    (ThemePreference::Dark, "Escuro"),
    (ThemePreference::System, "Seguir o Windows"),
];

const ATALHOS: [(&str, &str); 8] = [
    ("Ctrl K", "buscar em toda a Central"),
    ("Ctrl 1 a 5", "Mês, Empresas, Gargalos, Prazos e Comparar"),
    ("Ctrl ,", "esta tela"),
    ("Esc", "fechar o que está aberto por cima"),
    ("Ctrl Enter", "simular, ou conciliar os marcados"),
    ("J e K", "próximo e anterior nos Apontamentos"),
    ("Ctrl S", "salvar o cadastro da empresa"),
    ("Enter", "abrir o que está escolhido na busca"),
];

enum Clique {
    Conferir,
    Recarregar,
    Pasta,
    Arquivo,
}

impl Central {
    pub(crate) fn tela_config(&mut self, ui: &mut Ui) {
        let mut clique = None;
        let base = self
            .base
            .as_ref()
            .map(|b| b.display().to_string())
            .unwrap_or_default();
        egui::ScrollArea::vertical()
            .id_salt("configurações")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 14.0).min(980.0));
                cabecalho(ui, "Configurações", "Valem só para este computador", |_| {});
                ui.add_space(16.0);
                secao(ui, "Tema", "", |_| {}, temas_ui);
                ui.add_space(16.0);
                secao(
                    ui,
                    "Dados",
                    "",
                    |_| {},
                    |ui| {
                        if linha_ui(
                            ui,
                            "Conferir o cadastro",
                            "Mostra o que falta no cadastro de cada empresa.",
                            false,
                            &["Conferir"],
                        )
                        .is_some()
                        {
                            clique = Some(Clique::Conferir);
                        }
                        if linha_ui(
                            ui,
                            "Recarregar",
                            "Lê de novo o cadastro, se algum arquivo mudou fora da Central.",
                            false,
                            &["Recarregar"],
                        )
                        .is_some()
                        {
                            clique = Some(Clique::Recarregar);
                        }
                        if linha_ui(ui, "Pasta dos dados", &base, false, &["Abrir a pasta"])
                            .is_some()
                        {
                            clique = Some(Clique::Pasta);
                        }
                        if linha_ui(
                            ui,
                            "Arquivo central.json",
                            "Ajustes avançados. Depois de mudar, use Recarregar.",
                            false,
                            &["Abrir o arquivo"],
                        )
                        .is_some()
                        {
                            clique = Some(Clique::Arquivo);
                        }
                    },
                );
                ui.add_space(16.0);
                self.copia_ui(ui);
                ui.add_space(16.0);
                secao(ui, "Atalhos de teclado", "", |_| {}, atalhos_ui);
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("Central de Automações {VERSAO}"))
                        .font(fonte("legenda"))
                        .color(tema().apagado),
                );
                ui.add_space(12.0);
            });
        match clique {
            Some(Clique::Conferir) => self.validar(None),
            Some(Clique::Recarregar) => {
                self.carregar();
                if self.avisos.is_empty() {
                    let n = self.empresas.len();
                    self.avisar(
                        "Central",
                        format!("Cadastro lido de novo: {n} empresa(s)."),
                        false,
                    );
                }
            }
            Some(Clique::Pasta) => self.abrir_pasta(&base),
            Some(Clique::Arquivo) => self.abrir_cfg(),
            None => {}
        }
    }
}

fn temas_ui(ui: &mut Ui) {
    let atual = ui.ctx().options(|o| o.theme_preference);
    let vao = 14.0;
    let largura = ((ui.available_width() - 2.0 * vao) / 3.0).min(240.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = vao;
        for (p, nome) in TEMAS {
            if tema_ui(ui, largura, p, nome, atual == p) {
                ui.ctx().set_theme(p);
            }
        }
    });
}

/// Amostra do tema com o nome embaixo; o escolhido tem o contorno jade.
fn tema_ui(ui: &mut Ui, largura: f32, p: ThemePreference, nome: &str, atual: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(largura, 146.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, atual, nome));
    let quadro = Rect::from_min_size(r.min, vec2(largura, 112.0));
    let pt = ui.painter();
    match p {
        ThemePreference::Light => amostra(pt, quadro, &CLARO),
        ThemePreference::Dark => amostra(pt, quadro, &ESCURO),
        ThemePreference::System => {
            let (esq, dir) = quadro.split_left_right_at_fraction(0.5);
            amostra(
                &pt.with_clip_rect(esq.intersect(ui.clip_rect())),
                quadro,
                &CLARO,
            );
            amostra(
                &pt.with_clip_rect(dir.intersect(ui.clip_rect())),
                quadro,
                &ESCURO,
            );
        }
    }
    let (grossura, cor) = if atual {
        (2.0, tema().acento)
    } else if resp.hovered() || resp.has_focus() {
        (1.0, tema().linha_campo)
    } else {
        (1.0, tema().linha)
    };
    pt.rect_stroke(quadro, 10.0, Stroke::new(grossura, cor), StrokeKind::Inside);
    let y = quadro.bottom() + 20.0;
    let bola = pos2(r.left() + 9.0, y);
    pt.circle_stroke(
        bola,
        7.0,
        Stroke::new(
            1.5,
            if atual {
                tema().acento
            } else {
                tema().linha_campo
            },
        ),
    );
    if atual {
        pt.circle_filled(bola, 3.5, tema().acento);
    }
    pt.text(
        pos2(r.left() + 24.0, y),
        egui::Align2::LEFT_CENTER,
        nome,
        fonte(if atual { "corpo_m" } else { "corpo" }),
        tema().tinta,
    );
    resp.clicked()
}

/// A Central em miniatura, nas cores do tema `t`.
fn amostra(p: &Painter, r: Rect, t: &Tema) {
    p.rect_filled(r, 10.0, t.principal);
    let menu = r.left() + 40.0;
    p.line_segment(
        [pos2(menu, r.top()), pos2(menu, r.bottom())],
        Stroke::new(1.0, t.linha),
    );
    let faixa = |x: f32, y: f32, w: f32, h: f32, cor| {
        p.rect_filled(
            Rect::from_min_size(pos2(r.left() + x, r.top() + y), vec2(w, h)),
            h / 2.0,
            cor,
        );
    };
    faixa(9.0, 12.0, 22.0, 6.0, t.acento);
    for i in 0..3 {
        faixa(9.0, 28.0 + 11.0 * i as f32, 22.0, 5.0, t.contagem);
    }
    faixa(52.0, 14.0, 54.0, 8.0, t.tinta);
    faixa(r.width() - 42.0, 14.0, 28.0, 8.0, t.primaria);
    let w = (r.width() - 52.0 - 14.0 - 12.0) / 3.0;
    for i in 0..3 {
        let c = Rect::from_min_size(
            pos2(r.left() + 52.0 + (w + 6.0) * i as f32, r.top() + 36.0),
            vec2(w, 58.0),
        );
        p.rect(
            c,
            5.0,
            t.elevado,
            Stroke::new(1.0, t.linha),
            StrokeKind::Inside,
        );
    }
}

/// Nome e explicação à esquerda (em vermelho se `erro`), os botões à direita. Devolve o botão clicado.
pub(super) fn linha_ui(
    ui: &mut Ui,
    nome: &str,
    texto: &str,
    erro: bool,
    botoes: &[&str],
) -> Option<usize> {
    let mut clicou = None;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 50.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (i, b) in botoes.iter().enumerate().rev() {
                if ui.add(Botao::new(b)).clicked() {
                    clicou = Some(i);
                }
            }
            ui.add_space(10.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (t, f, cor) in [
                    (nome, "corpo_m", tema().tinta),
                    (
                        texto,
                        "legenda",
                        if erro {
                            tema().vermelho_tinta
                        } else {
                            tema().apagado
                        },
                    ),
                ] {
                    ui.add(egui::Label::new(RichText::new(t).font(fonte(f)).color(cor)).truncate());
                }
            });
        },
    );
    clicou
}

fn atalhos_ui(ui: &mut Ui) {
    egui::Grid::new("atalhos")
        .num_columns(2)
        .spacing(vec2(24.0, 10.0))
        .show(ui, |ui| {
            for (t, o_que) in ATALHOS {
                ui.label(RichText::new(t).font(fonte("corpo_m")).color(tema().tinta));
                ui.label(
                    RichText::new(o_que)
                        .font(fonte("corpo"))
                        .color(tema().apagado),
                );
                ui.end_row();
            }
        });
}
