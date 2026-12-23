//! O aviso curto embaixo da tela depois de mudar uma tarefa ("Feita: EFD ICMS, Tecmobil"), com Desfazer. Some
//! sozinho; o mouse em cima segura.

use crate::Central;
use eframe::egui::{self, vec2, Align2, Color32, Frame, Id, Margin, RichText, Shadow, Stroke};
use nucleo::fechamento;
use serde_json::Value;
use std::time::{Duration, Instant};
use visual::{fonte, tema, Botao};

const DURA: Duration = Duration::from_secs(8);

pub(crate) struct Brinde {
    texto: String,
    ate: Instant,
    comp: String,
    chave: String,
    /// a tarefa gravada antes e depois da mudança
    antes: Option<Value>,
    depois: Option<Value>,
}

impl Central {
    /// Depois de gravar uma mudança na tarefa `chave`: relê o Mês e mostra o aviso com Desfazer.
    pub(crate) fn oferecer_desfazer(&mut self, texto: String, chave: &str, antes: Option<Value>) {
        self.mes = None;
        let Some(base) = &self.base else { return };
        self.brinde = Some(Brinde {
            texto,
            ate: Instant::now() + DURA,
            depois: fechamento::guardada(base, &self.competencia, chave),
            comp: self.competencia.clone(),
            chave: chave.into(),
            antes,
        });
    }

    pub(crate) fn mostrar_brinde(&mut self, ctx: &egui::Context) {
        let Some(b) = &mut self.brinde else { return };
        let agora = Instant::now();
        if agora >= b.ate {
            self.brinde = None;
            return;
        }
        let mut desfazer = false;
        let resp = egui::Area::new(Id::unique("brinde"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0))
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(tema().elevado)
                    .stroke(Stroke::new(1.0, tema().linha_campo))
                    .corner_radius(16)
                    .inner_margin(Margin {
                        left: 16,
                        right: 8,
                        top: 8,
                        bottom: 8,
                    })
                    .shadow(Shadow {
                        offset: [0, 4],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_black_alpha(40),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.set_min_height(36.0); // o texto no meio, na altura do botão
                            ui.label(
                                RichText::new(&b.texto)
                                    .font(fonte("corpo"))
                                    .color(tema().tinta),
                            );
                            desfazer = ui.add(Botao::new("Desfazer")).clicked();
                        });
                    });
            })
            .response;
        if resp.contains_pointer() {
            b.ate = b.ate.max(agora + Duration::from_secs(2));
        }
        ctx.request_repaint_after(b.ate - agora);
        if desfazer {
            self.desfazer();
        }
    }

    fn desfazer(&mut self) {
        let (Some(b), Some(base)) = (self.brinde.take(), self.base.clone()) else {
            return;
        };
        match fechamento::restaurar(&base, &b.comp, &b.chave, b.antes, b.depois.as_ref()) {
            Ok(true) => self.mes = None,
            Ok(false) => self.avisar(
                "Mês",
                "Não desfiz: a tarefa mudou de novo depois disso. Confira a situação dela no Mês.",
                false,
            ),
            Err(e) => self.avisar("Mês", format!("Não desfiz a mudança:\n{e}"), true),
        }
    }
}
