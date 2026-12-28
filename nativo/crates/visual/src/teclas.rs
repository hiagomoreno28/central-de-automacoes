//! Atalhos de uma tecla só (Esc, setas): valem para a tela quando ninguém mais está usando o teclado, isto é,
//! sem campo de texto com o cursor, sem lista aberta e sem janela por cima.

use eframe::egui::{Context, Id, Key, Popup};

fn id_foco() -> Id {
    Id::unique("teclado_em_uso")
}

fn id_livre() -> Id {
    Id::unique("teclas_da_tela")
}

/// No começo do quadro: o egui já tirou o cursor do campo quando o Esc chega à tela, então vale o que havia no
/// fim do quadro anterior.
pub fn comecar_teclas(ctx: &Context, livre: bool) {
    let em_uso = ctx.data(|d| d.get_temp::<bool>(id_foco()).unwrap_or(false));
    let livre = livre && !em_uso && !Popup::is_any_open(ctx);
    ctx.data_mut(|d| d.insert_temp(id_livre(), livre));
}

/// No fim do quadro, depois de desenhar tudo.
pub fn terminar_teclas(ctx: &Context) {
    let em_uso = ctx.memory(|m| m.focused().is_some() || m.top_modal_layer().is_some());
    ctx.data_mut(|d| d.insert_temp(id_foco(), em_uso));
}

/// A tela pode usar a tecla, e ela foi apertada. Vale para uma parte da tela só: quem pergunta primeiro fica com ela.
pub fn tecla(ctx: &Context, tecla: Key) -> bool {
    let livre = ctx.data(|d| d.get_temp::<bool>(id_livre()).unwrap_or(false));
    let sim = livre && ctx.input(|i| i.modifiers.is_none() && i.key_pressed(tecla));
    if sim {
        ctx.data_mut(|d| d.insert_temp(id_livre(), false));
    }
    sim
}

#[cfg(test)]
mod testes {
    use super::*;
    use eframe::egui::{Event, Modifiers, RawInput, TextEdit};

    fn esc() -> RawInput {
        RawInput {
            events: vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        }
    }

    /// Um quadro com um campo de texto (com o cursor, se `foco`); devolve se a tela ficou com o Esc.
    fn quadro(ctx: &Context, entrada: RawInput, foco: bool) -> bool {
        let mut valeu = false;
        let mut saida = ctx.run_ui(entrada, |ui| {
            comecar_teclas(ui.ctx(), true);
            let campo = ui.add(TextEdit::singleline(&mut String::new()));
            if foco {
                campo.request_focus();
            }
            valeu = tecla(ui.ctx(), Key::Escape);
            assert!(!tecla(ui.ctx(), Key::Escape), "só um fica com a tecla");
            terminar_teclas(ui.ctx());
        });
        saida.textures_delta.clear();
        valeu
    }

    #[test]
    fn esc_primeiro_sai_do_campo() {
        let ctx = Context::default();
        assert!(quadro(&ctx, esc(), false));
        quadro(&ctx, RawInput::default(), true);
        assert!(!quadro(&ctx, esc(), false), "o cursor estava no campo");
        assert!(quadro(&ctx, esc(), false));
    }
}
