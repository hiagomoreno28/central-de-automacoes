//! Visual da Central nativa: as cores, fontes e peças do `ESTILO.md` (as mesmas do `visual.py`) no egui.
//! O egui desenha tudo na placa de vídeo, então cantos arredondados, sombra e transparência são de verdade;
//! as "Limites do Tk" do `ESTILO.md` não valem aqui.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Shadow, Stroke, TextStyle, Ui,
};
use std::sync::Arc;

mod icones;
mod pecas;
pub use icones::{icone, ICONES};
pub use pecas::{
    bloco_elevado, botao, cabecalho, chip, iniciais, medir, pilula, selo, Botao, Estilo,
};

// Visual do redesenho (04/12/2026, canvas "Versão livre" aprovado pelo escritório): fundo creme claro, cartões
// brancos, trilho escuro com acento lima e cores de situação e de departamento. Os nomes continuam os do
// ESTILO.md, para as automações mudarem junto.
// Camadas, de trás para frente: CANVAS -> PRINCIPAL -> PAINEL -> ELEVADO; campos em AFUNDADO
pub const CANVAS: Color32 = Color32::from_rgb(0xE9, 0xE8, 0xE2);
pub const PRINCIPAL: Color32 = Color32::from_rgb(0xF3, 0xF2, 0xEE);
pub const PAINEL: Color32 = Color32::from_rgb(0xEC, 0xEA, 0xE3);
pub const ELEVADO: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const AFUNDADO: Color32 = Color32::from_rgb(0xF7, 0xF6, 0xF2);
pub const SOBRE: Color32 = Color32::from_rgb(0xF0, 0xEF, 0xEA);
pub const TRILHO: Color32 = Color32::from_rgb(0x16, 0x17, 0x1B);
pub const TRILHO_ATIVO: Color32 = Color32::from_rgb(0x2A, 0x2C, 0x33);
pub const TRILHO_TINTA: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// texto do trilho escuro que não é o item atual
pub const TRILHO_APAGADO: Color32 = Color32::from_rgb(0xC9, 0xCA, 0xD0);
/// rótulos de seção e linhas no trilho escuro
pub const TRILHO_SUTIL: Color32 = Color32::from_rgb(0x6E, 0x70, 0x7A);
pub const TRILHO_LINHA: Color32 = Color32::from_rgb(0x2A, 0x2C, 0x33);
pub const TINTA: Color32 = Color32::from_rgb(0x16, 0x17, 0x1B);
pub const APAGADO: Color32 = Color32::from_rgb(0x5B, 0x5D, 0x66);
pub const SUTIL: Color32 = Color32::from_rgb(0x7A, 0x7C, 0x85);
pub const INATIVO: Color32 = Color32::from_rgb(0xA3, 0xA5, 0xAD);
pub const LINHA: Color32 = Color32::from_rgb(0xE3, 0xE1, 0xDA);
pub const LINHA_CAMPO: Color32 = Color32::from_rgb(0xD6, 0xD4, 0xCC);
pub const CONTAGEM: Color32 = Color32::from_rgb(0xEC, 0xEA, 0xE3);
pub const POSITIVO: Color32 = Color32::from_rgb(0x14, 0x63, 0x3C);
pub const POSITIVO_FUNDO: Color32 = Color32::from_rgb(0xDD, 0xF5, 0xE8);
pub const ERRO: Color32 = Color32::from_rgb(0xB3, 0x26, 0x1E);
pub const OK: Color32 = POSITIVO;
/// brilho interno de 1 px no topo do "vidro"
pub const BRILHO: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// sombra curta dos cartões
pub const SOMBRA: Color32 = Color32::from_rgb(0xE2, 0xE0, 0xD8);
/// hover dos itens do painel lateral
pub const SOBRE_PAINEL: Color32 = Color32::from_rgb(0x22, 0x24, 0x2A);

/// Acento do trilho escuro (marca, progresso, "hoje").
pub const ACENTO: Color32 = Color32::from_rgb(0xD4, 0xF2, 0x5A);
/// Azul de ação e de "aguardando" (links, seleção, previsão).
pub const AZUL: Color32 = Color32::from_rgb(0x3B, 0x5B, 0xFD);
pub const AZUL_FUNDO: Color32 = Color32::from_rgb(0xDC, 0xE3, 0xFF);
pub const AZUL_TINTA: Color32 = Color32::from_rgb(0x22, 0x38, 0xB8);
/// Situações: feita, perto do prazo, com erro.
pub const VERDE: Color32 = Color32::from_rgb(0x1F, 0x9D, 0x63);
pub const AMBAR: Color32 = Color32::from_rgb(0xE0, 0xA1, 0x00);
pub const AMBAR_FUNDO: Color32 = Color32::from_rgb(0xFF, 0xF1, 0xC7);
pub const AMBAR_TINTA: Color32 = Color32::from_rgb(0x7A, 0x56, 0x00);
pub const VERMELHO: Color32 = Color32::from_rgb(0xD6, 0x45, 0x35);
pub const VERMELHO_FUNDO: Color32 = Color32::from_rgb(0xFD, 0xE3, 0xDF);
pub const VERMELHO_TINTA: Color32 = Color32::from_rgb(0x9E, 0x2B, 0x1F);

/// Cor de cada departamento (texto/forte, fundo do selo, texto do selo): Folha verde-azulado, Balancete
/// índigo, Fiscal laranja, Impostos rosa.
pub fn cor_depto(nome: &str) -> (Color32, Color32, Color32) {
    match nome {
        "Folha" => (
            Color32::from_rgb(0x0F, 0x76, 0x6E),
            Color32::from_rgb(0xD5, 0xF2, 0xEE),
            Color32::from_rgb(0x0B, 0x5A, 0x54),
        ),
        "Balancete" => (
            Color32::from_rgb(0x43, 0x38, 0xCA),
            Color32::from_rgb(0xE2, 0xE1, 0xFB),
            Color32::from_rgb(0x37, 0x30, 0xA3),
        ),
        "Fiscal" => (
            Color32::from_rgb(0xC2, 0x62, 0x0A),
            Color32::from_rgb(0xFC, 0xE9, 0xD2),
            Color32::from_rgb(0x8A, 0x43, 0x05),
        ),
        _ => (
            Color32::from_rgb(0xBE, 0x18, 0x5D),
            Color32::from_rgb(0xFC, 0xE1, 0xEC),
            Color32::from_rgb(0x9D, 0x17, 0x4D),
        ),
    }
}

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

/// Fontes de `fontes/` dentro do .exe (não precisa instalar nada no Windows), tema claro e cores do design.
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

    ctx.set_theme(egui::Theme::Light); // tema escuro do design ainda não existe
    ctx.all_styles_mut(|s| {
        s.text_styles.insert(TextStyle::Heading, fonte("titulo"));
        s.text_styles.insert(TextStyle::Body, fonte("corpo"));
        s.text_styles.insert(TextStyle::Button, fonte("corpo_m"));
        s.text_styles.insert(TextStyle::Small, fonte("legenda"));
        let v = &mut s.visuals;
        v.override_text_color = Some(TINTA);
        v.panel_fill = PRINCIPAL;
        v.window_fill = ELEVADO;
        v.extreme_bg_color = AFUNDADO; // campos de texto
        v.faint_bg_color = PAINEL;
        v.selection.bg_fill = CONTAGEM;
        v.selection.stroke = Stroke::new(1.0, TINTA);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = CornerRadius::same(10);
            w.bg_stroke = Stroke::new(1.0, LINHA_CAMPO);
        }
        v.widgets.inactive.weak_bg_fill = ELEVADO;
        v.widgets.hovered.weak_bg_fill = SOBRE;
        v.widgets.active.weak_bg_fill = CONTAGEM;
    });
}

/// Cartão elevado (`Bloco(..., elevado=True)` do Python): `ELEVADO`, raio 14, 16 por dentro e sombra curta.
pub fn cartao<R>(ui: &mut Ui, conteudo: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::NONE
        .fill(ELEVADO)
        .corner_radius(18)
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
            ui.label(egui::RichText::new(titulo).font(fonte("nav")).color(TINTA));
            if !nota.is_empty() {
                ui.label(
                    egui::RichText::new(nota)
                        .font(fonte("legenda"))
                        .color(APAGADO),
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
