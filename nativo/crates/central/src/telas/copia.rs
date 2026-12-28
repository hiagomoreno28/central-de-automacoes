//! Cópia de segurança nas Configurações: a automática do dia (ao abrir a Central, ou quando o dia vira com ela aberta),
//! a do botão, a segunda pasta e a volta de uma cópia. O que entra na cópia e como ela é conferida: `nucleo::copia`.

use super::config::linha_ui;
use super::plural;
use crate::Central;
use automacoes::comum::tela::{modal, SegundoPlano};
use chrono::{Local, NaiveDate, NaiveDateTime};
use eframe::egui::{self, vec2, Align, Frame, Id, Key, Layout, Margin, RichText, Stroke, Ui};
use nucleo::copia::{self, Copia, Segunda, Tipo};
use std::path::{Path, PathBuf};
use visual::{fonte, secao, tema, Botao, Estilo};

/// O que a cópia em segundo plano devolve: a cópia e como ficou a segunda pasta.
type Feita = Result<(Copia, Segunda), String>;

#[derive(Default)]
pub(crate) struct Estado {
    /// a cópia rodando, e se foi pedida pelo botão
    fazendo: Option<(SegundoPlano<Feita>, bool)>,
    /// o dia em que já se viu se faltava a cópia
    visto: Option<NaiveDate>,
    /// as cópias deste computador e a segunda pasta, lidas quando mudam
    lida: Option<(Vec<Copia>, Segunda)>,
    /// a janela de escolher a cópia para restaurar
    escolhendo: bool,
    /// a cópia escolhida, esperando a confirmação
    confirmar: Option<PathBuf>,
}

enum Clique {
    Copiar,
    Segunda(Option<String>),
    Escolher,
    Pasta,
}

/// "hoje, às 10:25" ou "28/12/2026, às 10:25".
fn dia_e_hora(d: NaiveDateTime, hoje: NaiveDate) -> String {
    let hora = d.format("%H:%M");
    match (hoje - d.date()).num_days() {
        0 => format!("hoje, às {hora}"),
        1 => format!("ontem, às {hora}"),
        _ => format!("{}, às {hora}", d.format("%d/%m/%Y")),
    }
}

fn tamanho(bytes: u64) -> String {
    match bytes {
        0..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0).replace('.', ","),
    }
}

fn copiar(base: &Path, tipo: Tipo) -> Feita {
    let agora = Local::now().naive_local();
    let pasta = copia::pasta_local(base);
    let feita = copia::fazer(base, &pasta, tipo, agora)?;
    copia::limpar(&pasta);
    let mut segunda = Segunda::ler(base);
    if let Some(p) = &segunda.pasta {
        match copia::repetir(&feita, Path::new(p)) {
            Ok(()) => {
                segunda.ultima = Some(feita.quando);
                segunda.erro = None;
            }
            Err(e) => segunda.erro = Some(e),
        }
        segunda
            .gravar(base)
            .map_err(|e| format!("A cópia foi feita, mas não gravei o copia.json: {e}"))?;
    }
    Ok((feita, segunda))
}

impl Central {
    /// Chamada a cada quadro: recebe a cópia que terminou e começa a do dia, se faltar.
    pub(crate) fn cuidar_da_copia(&mut self, ctx: &egui::Context) {
        let pronta = self
            .copia
            .fazendo
            .as_ref()
            .and_then(|(t, _)| t.terminou())
            .map(|r| r.and_then(|r| r));
        if let Some(r) = pronta {
            let pedida = self.copia.fazendo.take().is_some_and(|(_, p)| p);
            self.copia.lida = None;
            match r {
                Ok((_, s)) => {
                    if let Some(e) = s.erro {
                        self.avisar(
                            "Cópia de segurança",
                            format!(
                                "A cópia ficou só neste computador. Na segunda pasta não deu:\n{e}"
                            ),
                            true,
                        );
                    } else if pedida {
                        let onde = if s.pasta.is_some() {
                            "neste computador e na segunda pasta"
                        } else {
                            "neste computador"
                        };
                        self.avisar(
                            "Cópia de segurança",
                            format!("Cópia feita e conferida, {onde}."),
                            false,
                        );
                    }
                }
                Err(e) => self.avisar(
                    "Cópia de segurança",
                    format!("A cópia não foi feita:\n{e}"),
                    true,
                ),
            }
        }
        let hoje = Local::now().date_naive();
        if self.copia.visto == Some(hoje) || self.copia.fazendo.is_some() {
            return;
        }
        self.copia.visto = Some(hoje);
        let tem_empresa = self.empresas.iter().any(|e| e.cadastro.is_some());
        if let (Some(base), true) = (self.base.clone(), tem_empresa) {
            if copia::falta_hoje(&copia::pasta_local(&base), hoje) {
                self.comecar_copia(ctx, base, false);
            }
        }
    }

    fn comecar_copia(&mut self, ctx: &egui::Context, base: PathBuf, pedida: bool) {
        let tipo = if pedida {
            Tipo::Manual
        } else {
            Tipo::Automatica
        };
        self.copia.fazendo = Some((
            SegundoPlano::iniciar(ctx, "Fazendo a cópia...", move || copiar(&base, tipo)),
            pedida,
        ));
    }

    /// O cartão nas Configurações.
    pub(super) fn copia_ui(&mut self, ui: &mut Ui) {
        let Some(base) = self.base.clone() else {
            return;
        };
        let pasta = copia::pasta_local(&base);
        let (lista, segunda) = self
            .copia
            .lida
            .get_or_insert_with(|| (copia::listar(&pasta), Segunda::ler(&base)));
        let hoje = Local::now().date_naive();
        let ultima = match lista.iter().find(|c| c.tipo != Tipo::AntesDeRestaurar) {
            Some(c) => format!("Última cópia: {}", dia_e_hora(c.quando, hoje)),
            None => "Nenhuma cópia ainda".into(),
        };
        let na_segunda = match (&segunda.pasta, &segunda.erro, segunda.ultima) {
            (None, ..) => {
                "Nenhuma. Uma pasta na rede ou num pendrive protege se este computador quebrar."
                    .into()
            }
            (Some(p), Some(_), _) => format!("A última cópia não chegou em {p}"),
            (Some(p), None, Some(d)) => format!("{p} · {}", dia_e_hora(d, hoje)),
            (Some(p), None, None) => format!("{p} · recebe a partir da próxima cópia"),
        };
        let falhou = segunda.erro.is_some();
        let tem_segunda = segunda.pasta.clone();
        let fazendo = self.copia.fazendo.is_some();
        let mut clique = None;
        secao(
            ui,
            "Cópia de segurança",
            "Cadastro, históricos, fechamento e calibração do robô",
            |_| {},
            |ui| {
                ui.add_enabled_ui(!fazendo, |ui| {
                    let nota = format!(
                        "Uma por dia, sozinha, ao abrir a Central. Ficam as {} mais novas.",
                        copia::GUARDAR
                    );
                    let b = if fazendo {
                        "Fazendo a cópia..."
                    } else {
                        "Fazer cópia agora"
                    };
                    if linha_ui(ui, &ultima, &nota, false, &[b]).is_some() {
                        clique = Some(Clique::Copiar);
                    }
                    let botoes: &[&str] = match (cfg!(windows), tem_segunda.is_some()) {
                        (true, true) => &["Trocar", "Tirar"],
                        (true, false) => &["Escolher"],
                        (false, true) => &["Tirar"],
                        (false, false) => &[],
                    };
                    match linha_ui(ui, "Segunda pasta", &na_segunda, falhou, botoes)
                        .map(|i| botoes[i])
                    {
                        Some("Tirar") => clique = Some(Clique::Segunda(None)),
                        Some(_) => {
                            clique = super::cadastro::procurar_pasta(
                                "Segunda pasta das cópias",
                                tem_segunda.as_deref().unwrap_or(""),
                            )
                            .map(|p| Clique::Segunda(Some(p)));
                        }
                        None => {}
                    }
                    if linha_ui(
                        ui,
                        "Restaurar",
                        "Volta os dados para como estavam numa cópia. A Central pergunta antes.",
                        false,
                        &["Escolher a cópia"],
                    )
                    .is_some()
                    {
                        clique = Some(Clique::Escolher);
                    }
                    if linha_ui(
                        ui,
                        "Pasta das cópias",
                        &pasta.display().to_string(),
                        false,
                        &["Abrir a pasta"],
                    )
                    .is_some()
                    {
                        clique = Some(Clique::Pasta);
                    }
                });
            },
        );
        match clique {
            Some(Clique::Copiar) => self.comecar_copia(ui.ctx(), base, true),
            Some(Clique::Segunda(pasta)) => {
                let nova = Segunda {
                    pasta,
                    ..Default::default()
                };
                if let Err(e) = nova.gravar(&base) {
                    self.avisar(
                        "Cópia de segurança",
                        format!("Não gravei a segunda pasta:\n{e}"),
                        true,
                    );
                }
                self.copia.lida = None;
                // já leva uma cópia para a pasta nova: se ela não servir, aparece agora
                if nova.pasta.is_some() {
                    self.comecar_copia(ui.ctx(), base, true);
                }
            }
            Some(Clique::Escolher) if !self.abertas.is_empty() => self.avisar(
                "Restaurar",
                "Feche antes as automações abertas (o grupo \"Abertas\" do menu). Elas guardam dados na memória e poderiam gravar por cima da cópia.",
                false,
            ),
            Some(Clique::Escolher) => self.copia.escolhendo = true,
            Some(Clique::Pasta) => {
                let _ = std::fs::create_dir_all(&pasta);
                self.abrir_pasta(&pasta.display().to_string());
            }
            None => {}
        }
    }

    pub(crate) fn restaurando(&self) -> bool {
        self.copia.escolhendo || self.copia.confirmar.is_some()
    }

    /// As janelas de restaurar: escolher a cópia e confirmar.
    pub(crate) fn janelas_copia(&mut self, ctx: &egui::Context) {
        if let Some(arq) = self.copia.confirmar.clone() {
            let nome = arq
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let qual = copia::listar(arq.parent().unwrap_or(Path::new("")))
                .into_iter()
                .find(|c| c.arquivo == arq)
                .map_or(nome, |c| c.quando.format("%d/%m/%Y, às %H:%M").to_string());
            match modal(
                ctx,
                "confirmar restaurar",
                "Restaurar esta cópia?",
                &format!(
                    "O cadastro, os históricos e o fechamento voltam para como estavam em {qual}. O que mudou neles depois disso se perde.\n\nAntes, a Central guarda uma cópia de como está agora. O que foi criado depois da cópia não é apagado."
                ),
                &["Restaurar", "Cancelar"],
            ) {
                Some(0) => {
                    self.copia.confirmar = None;
                    self.restaurar(&arq);
                }
                Some(_) => self.copia.confirmar = None,
                None => {}
            }
        } else if self.copia.escolhendo {
            self.escolher_copia(ctx);
        }
    }

    fn escolher_copia(&mut self, ctx: &egui::Context) {
        let lista = self.copia.lida.as_ref().map_or(&[][..], |l| &l.0);
        let hoje = Local::now().date_naive();
        let mut escolhida = None;
        let mut fechar = false;
        egui::Modal::new(Id::unique("escolher cópia"))
            .frame(
                Frame::NONE
                    .fill(tema().elevado)
                    .stroke(Stroke::new(1.0, tema().linha))
                    .corner_radius(16)
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.label(
                    RichText::new("Qual cópia restaurar?")
                        .font(fonte("nav"))
                        .color(tema().tinta),
                );
                ui.add_space(10.0);
                if lista.is_empty() {
                    ui.label(
                        RichText::new("Ainda não há cópias neste computador.")
                            .font(fonte("corpo"))
                            .color(tema().apagado),
                    );
                }
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 220.0).min(420.0))
                    .show(ui, |ui| {
                        for c in lista {
                            let tipo = match c.tipo {
                                Tipo::Automatica => "Automática",
                                Tipo::Manual => "Feita pelo botão",
                                Tipo::AntesDeRestaurar => "Feita antes de restaurar outra",
                            };
                            let nota = format!("{tipo} · {}", tamanho(c.bytes));
                            ui.push_id(&c.arquivo, |ui| {
                                let quando = dia_e_hora(c.quando, hoje);
                                if linha_ui(ui, &quando, &nota, false, &["Restaurar"]).is_some() {
                                    escolhida = Some(c.arquivo.clone());
                                }
                            });
                        }
                    });
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    fechar = ui
                        .add(Botao::new("Cancelar").estilo(Estilo::Contorno))
                        .clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape));
                    if cfg!(windows) && ui.add(Botao::new("De outra pasta")).clicked() {
                        escolhida = procurar_copia();
                    }
                });
            });
        if escolhida.is_some() {
            self.copia.confirmar = escolhida;
            self.copia.escolhendo = false;
        } else if fechar {
            self.copia.escolhendo = false;
        }
    }

    fn restaurar(&mut self, arq: &Path) {
        let Some(base) = self.base.clone() else {
            return;
        };
        let agora = Local::now().naive_local();
        // a ordem importa: a cópia abre inteira e o estado de agora está guardado antes de trocar qualquer arquivo
        let r = copia::abrir(arq).and_then(|itens| {
            let pasta = copia::pasta_local(&base);
            copia::fazer(&base, &pasta, Tipo::AntesDeRestaurar, agora)
                .map_err(|e| format!("Não guardei como está agora, então não restaurei:\n{e}"))?;
            copia::restaurar(&base, &itens)
        });
        self.copia.lida = None;
        match r {
            Ok(n) => {
                self.historia = None;
                self.analise = None;
                self.brinde = None;
                self.carregar();
                let texto = match n {
                    0 => "Os dados já estavam iguais aos da cópia.".to_string(),
                    _ => format!(
                        "Cópia restaurada: {}. Para voltar atrás, restaure a cópia \"Feita antes de restaurar outra\".",
                        plural(n, "arquivo voltou", "arquivos voltaram")
                    ),
                };
                self.avisar("Restaurar", texto, false);
            }
            Err(e) => self.avisar("Restaurar", e, true),
        }
    }
}

#[cfg(windows)]
fn procurar_copia() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Cópia de segurança da Central")
        .add_filter("Cópia da Central", &["zip"])
        .pick_file()
}

#[cfg(not(windows))]
fn procurar_copia() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn textos() {
        let hoje = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let as_dez = |d: NaiveDate| d.and_hms_opt(10, 5, 0).unwrap();
        assert_eq!(dia_e_hora(as_dez(hoje), hoje), "hoje, às 10:05");
        let ontem = hoje.pred_opt().unwrap();
        assert_eq!(dia_e_hora(as_dez(ontem), hoje), "ontem, às 10:05");
        let antes = ontem.pred_opt().unwrap();
        assert_eq!(dia_e_hora(as_dez(antes), hoje), "26/12/2026, às 10:05");
        assert_eq!(tamanho(1500), "2 KB");
        assert_eq!(tamanho(3 * 1_048_576 / 2), "1,5 MB");
    }
}
