//! As cores do programa ("grafite e jade", 23/12/2026), nos temas claro e escuro. Nenhuma tela tem cor própria:
//! todas pedem [`tema()`], que devolve as do tema em uso. O contraste dos textos é conferido nos testes deste
//! arquivo.

use eframe::egui::{Color32, Context, Theme};
use std::sync::atomic::{AtomicBool, Ordering};

/// As cores de um tema, pelo papel de cada uma.
pub struct Tema {
    /// fundo da janela
    pub principal: Color32,
    /// cartões, janelas e menus
    pub elevado: Color32,
    /// faixas e colunas dentro ou ao lado dos cartões
    pub painel: Color32,
    /// campos de texto e registro
    pub afundado: Color32,
    /// o que está sob o mouse
    pub sobre: Color32,
    /// botão comum, contagem e trilho das barras de progresso
    pub contagem: Color32,
    /// linha marcada numa tabela, chip ligado e item atual do menu
    pub marcado: Color32,
    /// texto principal
    pub tinta: Color32,
    /// texto secundário
    pub apagado: Color32,
    /// texto de apoio (legendas, rótulos pequenos)
    pub sutil: Color32,
    /// o que está desligado (não carrega informação)
    pub inativo: Color32,
    /// divisórias e contorno dos cartões
    pub linha: Color32,
    /// contorno de campo, caixinha e chip
    pub linha_campo: Color32,
    /// jade: marca, link, progresso e "hoje"
    pub acento: Color32,
    /// o botão principal (um por tela), o mesmo sob o mouse e o texto dele
    pub primaria: Color32,
    pub primaria_sobre: Color32,
    pub primaria_tinta: Color32,
    /// texto em cima de uma cor forte (faixa de departamento, caixinha marcada)
    pub sobre_forte: Color32,
    /// feito, confere
    pub verde: Color32,
    pub positivo: Color32,
    pub positivo_fundo: Color32,
    /// espera, falta alguma coisa
    pub ambar: Color32,
    pub ambar_tinta: Color32,
    pub ambar_fundo: Color32,
    /// erro ou atraso
    pub vermelho: Color32,
    pub vermelho_tinta: Color32,
    pub vermelho_fundo: Color32,
    /// informação neutra (gerado pelo OFX, lendo)
    pub info: Color32,
    pub info_tinta: Color32,
    pub info_fundo: Color32,
}

/// Cor forte, fundo do selo e texto do selo.
type Depto = (Color32, Color32, Color32);

const fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub static CLARO: Tema = Tema {
    principal: c(0xF6F6F4),
    elevado: c(0xFFFFFF),
    painel: c(0xF0F0ED),
    afundado: c(0xFAFAF9),
    sobre: c(0xEDEDEA),
    contagem: c(0xEAEAE6),
    marcado: c(0xE6E6E2),
    tinta: c(0x171717),
    apagado: c(0x525252),
    sutil: c(0x626260),
    inativo: c(0x92928D),
    linha: c(0xE4E4E0),
    linha_campo: c(0x85857F),
    acento: c(0x1F7A63),
    primaria: c(0x1F7A63),
    primaria_sobre: c(0x196652),
    primaria_tinta: c(0xFFFFFF),
    sobre_forte: c(0xFFFFFF),
    verde: c(0x1F7A63),
    positivo: c(0x1A6B56),
    positivo_fundo: c(0xE3F1EC),
    ambar: c(0xB7600F),
    ambar_tinta: c(0x984306),
    ambar_fundo: c(0xF8ECDF),
    vermelho: c(0xC81E1E),
    vermelho_tinta: c(0xB91C1C),
    vermelho_fundo: c(0xFBE9E9),
    info: c(0x3E6FB5),
    info_tinta: c(0x2F5890),
    info_fundo: c(0xE8EEF7),
};

pub static ESCURO: Tema = Tema {
    principal: c(0x141415),
    elevado: c(0x19191B),
    painel: c(0x1F1F22),
    afundado: c(0x141415),
    sobre: c(0x242427),
    contagem: c(0x28282B),
    marcado: c(0x2C2C30),
    tinta: c(0xEDEDED),
    apagado: c(0xA1A1A6),
    sutil: c(0x96969C),
    inativo: c(0x6B6B71),
    linha: c(0x2A2A2D),
    linha_campo: c(0x73737A),
    acento: c(0x5EC4A6),
    primaria: c(0x5EC4A6),
    primaria_sobre: c(0x74D1B6),
    primaria_tinta: c(0x0F2A22),
    sobre_forte: c(0x141415),
    verde: c(0x5EC4A6),
    positivo: c(0x5EC4A6),
    positivo_fundo: c(0x1A2C27),
    ambar: c(0xE0A050),
    ambar_tinta: c(0xE0A050),
    ambar_fundo: c(0x2E261B),
    vermelho: c(0xF0686C),
    vermelho_tinta: c(0xF27E81),
    vermelho_fundo: c(0x33201F),
    info: c(0x7EA2DC),
    info_tinta: c(0x9BB8E6),
    info_fundo: c(0x1E2633),
};

static ESCURO_EM_USO: AtomicBool = AtomicBool::new(false);

/// As cores do tema em uso.
pub fn tema() -> &'static Tema {
    if ESCURO_EM_USO.load(Ordering::Relaxed) {
        &ESCURO
    } else {
        &CLARO
    }
}

/// Acerta [`tema()`] com o tema do egui; a Central chama no começo de cada quadro (o Windows pode ter mudado).
pub fn acompanhar(ctx: &Context) {
    ESCURO_EM_USO.store(ctx.theme() == Theme::Dark, Ordering::Relaxed);
}

/// Cor dos departamentos (forte, fundo do selo, texto do selo): a mesma para todos, a pedido do escritório
/// (23/12/2026). O nome diz qual é; a cor fica livre para erro, atraso e espera.
pub fn cor_depto(_nome: &str) -> Depto {
    let t = tema();
    (t.acento, t.contagem, t.apagado)
}

#[cfg(test)]
mod testes {
    use super::{Color32, Tema, CLARO, ESCURO};

    fn luz(c: Color32) -> f64 {
        let canal = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * canal(c.r()) + 0.7152 * canal(c.g()) + 0.0722 * canal(c.b())
    }

    fn contraste(a: Color32, b: Color32) -> f64 {
        let (a, b) = (luz(a), luz(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn conferir(nome: &str, t: &Tema) {
        let fundos = [
            t.principal,
            t.elevado,
            t.painel,
            t.afundado,
            t.sobre,
            t.contagem,
            t.marcado,
        ];
        let mut ruins = Vec::new();
        let mut par = |que: &str, a: Color32, b: Color32, minimo: f64| {
            let k = contraste(a, b);
            if k < minimo {
                ruins.push(format!("{nome}: {que} {k:.2} (mínimo {minimo})"));
            }
        };
        for (i, f) in fundos.into_iter().enumerate() {
            for (que, cor) in [
                ("tinta", t.tinta),
                ("apagado", t.apagado),
                ("sutil", t.sutil),
                ("positivo", t.positivo),
                ("âmbar", t.ambar_tinta),
                ("vermelho", t.vermelho_tinta),
                ("info", t.info_tinta),
            ] {
                par(&format!("{que} no fundo {i}"), cor, f, 4.5);
            }
        }
        for f in [t.principal, t.elevado] {
            par("link", t.acento, f, 4.5);
        }
        for f in [t.principal, t.elevado, t.painel, t.afundado] {
            par("contorno de campo", t.linha_campo, f, 3.0);
        }
        par("botão", t.primaria_tinta, t.primaria, 4.5);
        par("botão sob o mouse", t.primaria_tinta, t.primaria_sobre, 4.5);
        par("selo feito", t.positivo, t.positivo_fundo, 4.5);
        par("selo espera", t.ambar_tinta, t.ambar_fundo, 4.5);
        par("selo erro", t.vermelho_tinta, t.vermelho_fundo, 4.5);
        par("selo info", t.info_tinta, t.info_fundo, 4.5);
        par("sobre o verde", t.sobre_forte, t.verde, 4.5);
        {
            let (forte, fundo, tinta) = (t.acento, t.contagem, t.apagado);
            par("departamento no cartão", forte, t.elevado, 4.5);
            par("selo do departamento", tinta, fundo, 4.5);
            par("texto na faixa cheia", t.sobre_forte, forte, 4.5);
        }
        assert!(ruins.is_empty(), "{}", ruins.join("\n"));
    }

    #[test]
    fn textos_legiveis_nos_dois_temas() {
        conferir("claro", &CLARO);
        conferir("escuro", &ESCURO);
    }
}
