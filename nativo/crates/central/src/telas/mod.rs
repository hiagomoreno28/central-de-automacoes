//! As telas da Central e o que elas têm em comum: a busca de empresa, "← Empresas" e as janelas por cima
//! (avisos e "Validar cadastro").

pub(crate) mod analise;
pub(crate) mod busca;
pub(crate) mod cadastro;
mod config;
pub(crate) mod copia;
pub(crate) mod empresa;
mod gargalos;
mod grade;
pub(crate) mod mes;

use crate::{Acao, Central};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, CursorIcon, Frame, Id, Key, Layout, Margin, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui,
};
use visual::{fonte, icone, medir, tema, Botao, Estilo};

fn plural(n: usize, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

pub(crate) use visual::cabecalho;

/// Mensagem no topo da área dos cartões (lista vazia).
fn vazio(ui: &mut Ui, texto: &str) {
    ui.label(
        RichText::new(texto)
            .font(fonte("corpo"))
            .color(tema().apagado),
    );
}

impl Central {
    /// Campo de busca (360 x 38, lupa e "Buscar empresa"); devolve se apertou Enter nele.
    fn busca_ui(&mut self, ui: &mut Ui) -> bool {
        let id = Id::unique("busca");
        let (r, _) = ui.allocate_exact_size(vec2(360.0, 38.0), Sense::hover());
        let foco = ui.memory(|m| m.has_focus(id));
        let p = ui.painter();
        p.rect_filled(r, 10.0, tema().afundado);
        p.rect_stroke(
            r.shrink(0.5),
            10.0,
            Stroke::new(
                1.0,
                if foco {
                    tema().tinta
                } else {
                    tema().linha_campo
                },
            ),
            StrokeKind::Inside,
        );
        icone(
            p,
            "busca",
            pos2(r.left() + 12.0, r.center().y - 9.0),
            18.0,
            tema().sutil,
        );
        let campo = Rect::from_min_max(
            pos2(r.left() + 38.0, r.top() + 4.0),
            pos2(r.right() - 12.0, r.bottom() - 4.0),
        );
        let resp = ui.put(
            campo,
            egui::TextEdit::singleline(&mut self.busca)
                .id(id)
                .frame(egui::Frame::NONE)
                .font(fonte("corpo"))
                .text_color(tema().tinta)
                .align(Align2::LEFT_CENTER)
                .hint_text(RichText::new("Buscar empresa").color(tema().apagado))
                .desired_width(campo.width()),
        );
        if self.focar_busca {
            resp.request_focus();
            self.focar_busca = false;
        }
        resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    }

    /// "← Empresas" (ou Esc), em legenda; escurece no hover.
    fn voltar_ui(&mut self, ui: &mut Ui) -> bool {
        let f = fonte("legenda");
        let w = 18.0 + medir(ui, "Empresas", f.clone(), f32::INFINITY).x;
        let (r, resp) = ui.allocate_exact_size(vec2(w, 18.0), Sense::click());
        let cor = if resp.hovered() {
            tema().tinta
        } else {
            tema().apagado
        };
        let p = ui.painter();
        icone(p, "voltar", pos2(r.left(), r.center().y - 7.0), 14.0, cor);
        p.text(
            pos2(r.left() + 18.0, r.center().y),
            Align2::LEFT_CENTER,
            "Empresas",
            f,
            cor,
        );
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    // ---------- janelas por cima ----------
    pub(crate) fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(v) = &self.validacao {
            let mut aberta = true;
            egui::Window::new(RichText::new(v.titulo.as_str()).font(fonte("nav")))
                .id(Id::unique("validacao"))
                .open(&mut aberta)
                .default_size([820.0, 480.0])
                .collapsible(false)
                .frame(
                    Frame::window(&ctx.global_style())
                        .fill(tema().principal)
                        .inner_margin(Margin::same(12)),
                )
                .show(ctx, |ui| {
                    let (texto, fundo, cor) = if v.erro {
                        (
                            "Há pendências (!!): veja o que falta abaixo.",
                            tema().vermelho_fundo,
                            tema().vermelho_tinta,
                        )
                    } else {
                        ("Tudo certo.", tema().positivo_fundo, tema().positivo)
                    };
                    Frame::NONE
                        .fill(fundo)
                        .corner_radius(10)
                        .inner_margin(Margin::symmetric(14, 6))
                        .show(ui, |ui| {
                            ui.label(RichText::new(texto).font(fonte("corpo_m")).color(cor));
                        });
                    ui.add_space(12.0);
                    Frame::NONE
                        .fill(tema().elevado)
                        .corner_radius(14)
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let mut t = v.texto.as_str();
                                ui.add(
                                    egui::TextEdit::multiline(&mut t)
                                        .font(fonte("texto"))
                                        .frame(Frame::NONE)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        });
                });
            if !aberta {
                self.validacao = None;
            }
        }

        let Some(aviso) = self.avisos.first() else {
            return;
        };
        let mut resposta = None;
        egui::Modal::new(Id::unique("aviso"))
            .frame(
                Frame::NONE
                    .fill(tema().elevado)
                    .stroke(Stroke::new(1.0, tema().linha))
                    .corner_radius(16)
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(
                    RichText::new(&aviso.titulo)
                        .font(fonte("nav"))
                        .color(if aviso.erro {
                            tema().vermelho_tinta
                        } else {
                            tema().tinta
                        }),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(&aviso.texto)
                        .font(fonte("corpo"))
                        .color(tema().tinta),
                );
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if aviso.acao.is_some() {
                        if ui.add(Botao::new("Sim").estilo(Estilo::Primario)).clicked() {
                            resposta = Some(true);
                        }
                        if ui.add(Botao::new("Não")).clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            resposta = Some(false);
                        }
                    } else if ui.add(Botao::new("OK").estilo(Estilo::Primario)).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                    {
                        resposta = Some(false);
                    }
                });
            });
        if let Some(sim) = resposta {
            let aviso = self.avisos.remove(0);
            if let (true, Some(Acao::AbrirCfg)) = (sim, aviso.acao) {
                self.abrir_cfg();
            }
        }
    }
}

/// O nome tem o que foi digitado na busca, sem ligar para acento nem maiúscula.
fn busca_vale(nome: &str, termo: &str) -> bool {
    let limpo = nucleo::central::sem_acento;
    limpo(nome).contains(&limpo(termo.trim()))
}
