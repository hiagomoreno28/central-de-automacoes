//! Visual da Central nativa: as cores (`tema`), fontes e peças do `ESTILO.md` no egui.
//! O egui desenha tudo na placa de vídeo, então cantos arredondados, sombra e transparência são de verdade;
//! as "Limites do Tk" do `ESTILO.md` não valem aqui.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Shadow, Stroke, TextStyle, Ui,
};
use std::sync::Arc;

mod icones;
mod pecas;
mod teclas;
mod tema;
pub use icones::{icone, ICONES};
pub use pecas::{
    bloco_elevado, botao, cabecalho, chip, dica, iniciais, medir, pilula, selo, Botao, Estilo,
};
pub use teclas::{comecar_teclas, tecla, terminar_teclas};
pub use tema::{acompanhar, cor_depto, tema, Tema, CLARO, ESCURO};

/// Geist 500 ("Geist Medium" no Python): nomes nos cartões, itens do painel, botões.
pub const MEDIO: &str = "Geist Medium";

/// Tamanhos de `fonte(...)` do Python, em pixels.
pub fn fonte(nome: &str) -> FontId {
    let medio = FontFamily::Name(MEDIO.into());
    match nome {
        "titulo" => FontId::proportional(28.0),
        "secao" => FontId::proportional(24.0),
        "nav" => FontId::new(15.0, medio),
        "corpo_m" => FontId::new(14.0, medio),
        "legenda" => FontId::proportional(13.0),
        "legenda_m" => FontId::new(13.0, medio),
        "contagem" => FontId::new(11.0, medio),
        "texto" => FontId::monospace(12.0), // textos longos (validação, log)
        _ => FontId::proportional(14.0),    // corpo
    }
}

/// Fontes de `fontes/` dentro do .exe (não precisa instalar nada no Windows), e as cores dos dois temas.
pub fn aplicar(ctx: &egui::Context) {
    let mut fontes = FontDefinitions::default();
    let embutidas: [(&str, &'static [u8]); 3] = [
        (
            "Geist",
            include_bytes!("../../../../fontes/Geist-Regular.ttf"),
        ),
        (MEDIO, include_bytes!("../../../../fontes/Geist-Medium.ttf")),
        (
            "Geist Mono",
            include_bytes!("../../../../fontes/GeistMono-Medium.ttf"),
        ),
    ];
    for (nome, bytes) in embutidas {
        fontes
            .font_data
            .insert(nome.into(), Arc::new(FontData::from_static(bytes)));
    }
    fontes
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Geist".into());
    fontes
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "Geist Mono".into());
    // o que a Geist não tiver (símbolos) cai nas fontes padrão do egui
    let reserva = fontes.families[&FontFamily::Proportional].clone();
    fontes.families.insert(
        FontFamily::Name(MEDIO.into()),
        [vec![MEDIO.to_string()], reserva].concat(),
    );
    ctx.set_fonts(fontes);

    // claro, escuro ou o do Windows: quem escolhe é a pessoa, no menu, e o egui guarda a escolha
    estilo(ctx, egui::Theme::Light, &CLARO);
    estilo(ctx, egui::Theme::Dark, &ESCURO);
    acompanhar(ctx);
}

/// As cores e medidas dos campos, menus e janelas do próprio egui em um dos temas.
fn estilo(ctx: &egui::Context, qual: egui::Theme, t: &Tema) {
    ctx.style_mut_of(qual, |s| {
        s.text_styles.insert(TextStyle::Heading, fonte("titulo"));
        s.text_styles.insert(TextStyle::Body, fonte("corpo"));
        s.text_styles.insert(TextStyle::Button, fonte("corpo_m"));
        s.text_styles.insert(TextStyle::Small, fonte("legenda"));
        s.interaction.tooltip_delay = 0.5;
        s.spacing.scroll.dormant_handle_opacity = 0.35;
        s.spacing.scroll.active_handle_opacity = 0.45;
        s.spacing.scroll.interact_handle_opacity = 0.7;
        let v = &mut s.visuals;
        v.override_text_color = Some(t.tinta);
        v.weak_text_color = Some(t.sutil); // dicas dentro dos campos
        v.panel_fill = t.principal;
        v.window_fill = t.elevado;
        v.window_stroke = Stroke::new(1.0, t.linha);
        v.window_corner_radius = CornerRadius::same(16);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = t.afundado; // campos de texto
        v.faint_bg_color = t.painel;
        v.hyperlink_color = t.acento;
        v.selection.bg_fill = t.marcado;
        v.selection.stroke = Stroke::new(1.0, t.tinta);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(10);
            w.bg_stroke = Stroke::new(1.0, t.linha_campo);
            w.fg_stroke = Stroke::new(1.5, t.tinta);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.linha);
        v.widgets.inactive.bg_fill = t.contagem;
        v.widgets.inactive.weak_bg_fill = t.elevado;
        v.widgets.hovered.weak_bg_fill = t.sobre;
        v.widgets.active.weak_bg_fill = t.contagem;
        v.widgets.open.weak_bg_fill = t.sobre;
    });
}

/// Cartão elevado (`Bloco(..., elevado=True)` do Python): fundo `elevado`, contorno fino, raio 16 e sombra curta.
pub fn cartao<R>(ui: &mut Ui, conteudo: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::NONE
        .fill(tema().elevado)
        .stroke(Stroke::new(1.0, tema().linha))
        .corner_radius(16)
        .inner_margin(Margin::same(18))
        .shadow(Shadow {
            offset: [0, 2],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(14),
        })
        .show(ui, conteudo)
        .inner
}

/// Cartão de seção (como "Linha do fechamento" e "Em aberto neste mês"): cartão branco com o título em
/// `nav`, uma nota em legenda ao lado e, à direita, o que `direita` desenhar (contagem, botões); o conteúdo
/// vem embaixo, com 12 px de espaço. Ocupa a largura toda.
pub fn secao<R>(
    ui: &mut Ui,
    titulo: &str,
    nota: &str,
    direita: impl FnOnce(&mut Ui),
    conteudo: impl FnOnce(&mut Ui) -> R,
) -> R {
    cartao(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(
                egui::RichText::new(titulo)
                    .font(fonte("nav"))
                    .color(tema().tinta),
            );
            if !nota.is_empty() {
                ui.label(
                    egui::RichText::new(nota)
                        .font(fonte("legenda"))
                        .color(tema().apagado),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                direita(ui);
            });
        });
        ui.add_space(12.0);
        conteudo(ui)
    })
}
