//! Tela da Conferência de Serviços Tomados, numa aba da Central nativa, como a do `.py`: competência ("Usar
//! pastas do mês" acha a pasta das notas e o PDF da relação pelo cadastro), pasta das notas, relação do
//! Domínio, Conferir (a leitura roda fora da tela, com "Lendo 3/40: arquivo.pdf"), Exportar CSV, "Ver texto da
//! nota", o filtro por situação e a tabela de todos os arquivos (duplo clique abre o arquivo).

use super::{
    cabecalho_texto, conferir, config_da_empresa, exportar_csv, ler_pasta, ler_pdf,
    ler_pdf_relacao, ler_relacao_pdf, linhas_tabela, modelos, nome_csv, pastas_do_mes, sem_relacao,
    sufixo, texto_resumo, Entrada, Item, LinhaTabela, CONFERIDA, DIVERGENTE, DUPLICADA, IGNORADO,
    NAO_CONFERIDA, NAO_LANCADA, ORDEM, SEM_ARQUIVO, TOL,
};
use crate::comum::tela::{
    cabecalho, campo, campo_rotulado, combo, divisor, entrada, modal, nota, rotulo, tabela,
    COR_ATENCAO, COR_ERRO, COR_INFO, COR_OK,
};
use crate::Automacao;
use eframe::egui::{self, vec2, Align, Color32, Layout, ScrollArea, TextEdit, Ui};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use visual::{Botao, Estilo, APAGADO, TINTA};

/// As cores da situação (as do `COR` do `.py`, nos tons de situação do tema).
fn cor(situacao: &str) -> Color32 {
    match situacao {
        CONFERIDA => COR_OK,
        DIVERGENTE => COR_ERRO,
        NAO_LANCADA | SEM_ARQUIVO => COR_ATENCAO,
        NAO_CONFERIDA => COR_INFO,
        DUPLICADA | IGNORADO => APAGADO,
        _ => TINTA,
    }
}

const COLUNAS: [(&str, f32, bool); 10] = [
    ("Arquivo", 210.0, false),
    ("Situação", 105.0, false),
    ("Prestador", 210.0, false),
    ("Nº", 70.0, false),
    ("Emissão", 78.0, false),
    ("Valor", 85.0, true),
    ("ISS ret.", 65.0, true),
    ("Ret. fed.", 70.0, true),
    ("Domínio", 85.0, true),
    ("Observação", 330.0, false),
];

/// O que a leitura (fora da tela) manda de volta.
enum Recado {
    Aviso(String),
    Fim(Vec<Item>, Option<Vec<Entrada>>),
    Erro(String),
}

pub struct Servicos {
    base: PathBuf,
    cfg: Value,
    tomador: String,
    pasta_empresa: String,
    mes: String,
    pasta: String,
    rel: String,
    filtro: String,
    resumo: String,
    itens: Vec<Item>,
    relacao: Vec<Entrada>,
    sobras: Vec<usize>,
    linhas: Vec<LinhaTabela>,
    escolhida: Option<usize>,
    lendo: Option<Receiver<Recado>>,
    /// empresa aberta pela Central (o subtítulo)
    empresa: String,
    aviso: Option<(String, String)>,
    texto: Option<(String, String)>,
}

impl Servicos {
    /// `base` = pasta da automação (acha o cadastro); `pedida` = empresa da Central (CNPJ e pastas do cadastro).
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let mut aviso = None;
        let mut cfg = json!({});
        if let Some(p) = pedida {
            match config_da_empresa(base, p) {
                Ok(Some(c)) => cfg = c,
                Ok(None) => {}
                Err(e) => {
                    aviso = Some(("Cadastro".to_string(), format!("Erro no cadastro/:\n{e}")))
                }
            }
        }
        let tomador = cfg
            .pointer("/cnpjs/0")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let casa = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_default();
        let pasta_empresa = cfg
            .get("pasta")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty() && Path::new(p).is_dir())
            .map_or(casa, str::to_string);
        let mut s = Self {
            base: base.to_path_buf(),
            cfg,
            tomador,
            pasta_empresa,
            mes: crate::conciliacao::competencia_padrao(chrono::Local::now().date_naive()),
            pasta: String::new(),
            rel: String::new(),
            filtro: "Todas".into(),
            resumo: "Escolha a pasta das notas e a relação do Domínio e clique em Conferir.".into(),
            itens: Vec::new(),
            relacao: Vec::new(),
            sobras: Vec::new(),
            linhas: Vec::new(),
            escolhida: None,
            lendo: None,
            aviso,
            texto: None,
            empresa: pedida.unwrap_or_default().to_string(),
        };
        s.sugerir_pastas();
        s
    }

    fn sugerir_pastas(&mut self) {
        if let Some((notas, rel)) = pastas_do_mes(&self.pasta_empresa, &self.cfg, &self.mes) {
            if let Some(n) = notas {
                self.pasta = n.display().to_string();
            }
            if let Some(r) = rel {
                self.rel = r.display().to_string();
            }
        }
    }

    fn avisar(&mut self, titulo: &str, texto: impl Into<String>) {
        self.aviso = Some((titulo.into(), texto.into()));
    }

    fn mostrar(&mut self) {
        self.linhas = linhas_tabela(&self.itens, &self.sobras, &self.relacao, &self.filtro);
        self.escolhida = None;
    }

    fn rodar(&mut self, ctx: &egui::Context) {
        let (pasta, rel) = (self.pasta.trim().to_string(), self.rel.trim().to_string());
        if pasta.is_empty() || !Path::new(&pasta).is_dir() {
            self.avisar("Atenção", "Escolha a pasta das notas.");
            return;
        }
        if !rel.is_empty() && !Path::new(&rel).is_file() {
            self.avisar("Atenção", format!("Não achei a relação:\n{rel}"));
            return;
        }
        let (tx, rx) = channel();
        let (base, tomador, ctx) = (self.base.clone(), self.tomador.clone(), ctx.clone());
        std::thread::spawn(move || {
            let enviar = |r: Recado| {
                let _ = tx.send(r);
                ctx.request_repaint();
            };
            // modelos das notas e da relação: regras gerais do cadastro
            let regras = match modelos::carregar(&base) {
                Ok(r) => r,
                Err(e) => return enviar(Recado::Erro(e)),
            };
            let itens = ler_pasta(
                Path::new(&pasta),
                &tomador,
                &|t| enviar(Recado::Aviso(t)),
                &regras,
                &ler_pdf,
            );
            let mut relacao = None;
            if !rel.is_empty() {
                enviar(Recado::Aviso("Lendo a relação do Domínio...".into()));
                match ler_relacao_pdf(Path::new(&rel), &regras, &ler_pdf_relacao) {
                    Ok(r) => relacao = Some(r),
                    Err(e) => return enviar(Recado::Erro(e)),
                }
            }
            enviar(Recado::Fim(itens, relacao));
        });
        self.lendo = Some(rx);
    }

    fn receber(&mut self) {
        let Some(rx) = &self.lendo else { return };
        let mut fim = None;
        while let Ok(r) = rx.try_recv() {
            match r {
                Recado::Aviso(t) => self.resumo = t,
                r => {
                    fim = Some(r);
                    break;
                }
            }
        }
        match fim {
            Some(Recado::Fim(itens, relacao)) => {
                self.lendo = None;
                self.itens = itens;
                match relacao {
                    Some(mut r) => {
                        let tol = self
                            .cfg
                            .get("tolerancia")
                            .and_then(Value::as_f64)
                            .unwrap_or(TOL);
                        self.sobras =
                            conferir(&mut self.itens, &mut r, tol, self.cfg.get("apelidos"));
                        if r.is_empty() {
                            self.avisar(
                                "Atenção",
                                "Nenhuma nota reconhecida na relação do Domínio. Me mande o PDF dela.",
                            );
                        }
                        self.relacao = r;
                    }
                    None => {
                        self.relacao = Vec::new();
                        self.sobras = sem_relacao(&mut self.itens);
                    }
                }
                self.resumo = texto_resumo(&self.itens, &self.sobras);
                self.mostrar();
            }
            Some(Recado::Erro(e)) => {
                self.lendo = None;
                self.resumo = "Erro na leitura.".into();
                self.avisar("Erro", e);
            }
            _ => {}
        }
    }

    fn item_escolhido(&self) -> Option<&Item> {
        let l = &self.linhas[self.escolhida?];
        self.itens.get(l.item?)
    }

    fn ver_texto(&mut self) {
        let Some(it) = self.item_escolhido().cloned() else {
            self.avisar("Ver texto", "Escolha na lista um arquivo PDF.");
            return;
        };
        if sufixo(&it.nome()).to_lowercase() != ".pdf" {
            self.avisar("Ver texto", "Escolha na lista um arquivo PDF.");
            return;
        }
        match ler_pdf(&it.arquivo) {
            Ok(t) => self.texto = Some((it.nome(), cabecalho_texto(it.nota.as_ref()) + &t)),
            Err(e) => self.avisar("Erro", e),
        }
    }

    fn abrir_arquivo(&mut self) {
        let Some(it) = self.item_escolhido() else {
            return;
        };
        let p = it.arquivo.clone();
        let r = if cfg!(windows) {
            std::process::Command::new("explorer").arg(&p).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(&p).spawn()
        };
        if let Err(e) = r {
            self.avisar("Erro", e.to_string());
        }
    }

    fn exportar(&mut self) {
        if self.itens.is_empty() {
            self.avisar("Exportar", "Faça a conferência antes.");
            return;
        }
        let pasta = if self.pasta.is_empty() {
            self.pasta_empresa.clone()
        } else {
            self.pasta.clone()
        };
        let Some(p) = salvar_como(&pasta, &nome_csv(&self.mes)) else {
            return;
        };
        match exportar_csv(&p, &self.itens, &self.sobras, &self.relacao) {
            Ok(()) => self.avisar("Exportar", format!("Gravado:\n{p}")),
            Err(e) => self.avisar(
                "Erro",
                format!("Não consegui gravar (arquivo aberto no Excel?):\n{e}"),
            ),
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let lendo = self.lendo.is_some();
        let sub = if self.empresa.is_empty() {
            "-".to_string()
        } else {
            self.empresa.clone()
        };
        let (mut conferir, mut exportar, mut ver) = (false, false, false);
        cabecalho(ui, "Serviços Tomados", &sub, |ui| {
            conferir = ui
                .add(
                    Botao::new("Conferir")
                        .estilo(Estilo::Primario)
                        .ativo(!lendo),
                )
                .clicked();
            exportar = ui.add(Botao::new("Exportar CSV").ativo(!lendo)).clicked();
            ver = ui
                .add(Botao::new("Ver texto da nota").ativo(!lendo))
                .clicked();
        });
        if conferir {
            let ctx = ui.ctx().clone();
            self.rodar(&ctx);
        }
        if exportar {
            self.exportar();
        }
        if ver {
            self.ver_texto();
        }
    }

    /// Cartão de entrada: competência com "Usar pastas do mês"; a pasta das notas e a relação do Domínio.
    fn entrada_ui(&mut self, ui: &mut Ui) {
        entrada(ui, |ui| {
            campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let r = campo(ui, &mut self.mes, 90.0, false);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.sugerir_pastas();
                    }
                    if ui.add(Botao::new("Usar pastas do mês")).clicked() {
                        self.sugerir_pastas();
                    }
                });
            });
            divisor(ui);
            let ini = if self.pasta.is_empty() {
                self.pasta_empresa.clone()
            } else {
                self.pasta.clone()
            };
            ui.columns(2, |cols| {
                campo_rotulado(&mut cols[0], "Pasta das notas", |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let w = (ui.available_width() - 110.0).max(160.0);
                        campo(ui, &mut self.pasta, w, false);
                        if cfg!(windows) && ui.add(Botao::new("Escolher...")).clicked() {
                            if let Some(p) = escolher_pasta(&ini) {
                                self.pasta = p;
                            }
                        }
                    });
                });
                campo_rotulado(&mut cols[1], "Relação do Domínio (PDF)", |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let w = (ui.available_width() - 110.0).max(160.0);
                        campo(ui, &mut self.rel, w, false);
                        if cfg!(windows) && ui.add(Botao::new("Escolher...")).clicked() {
                            if let Some(p) = escolher_pdf(&ini) {
                                self.rel = p;
                            }
                        }
                    });
                });
            });
        });
    }

    /// O resumo (ou "Lendo 3/40") e o filtro por situação.
    fn filtro(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            nota(ui, &self.resumo);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let antes = self.filtro.clone();
                combo(ui, "filtro dos serviços tomados", &antes, 160.0, |ui| {
                    for s in std::iter::once("Todas").chain(ORDEM) {
                        ui.selectable_value(&mut self.filtro, s.to_string(), s);
                    }
                });
                rotulo(ui, "Mostrar");
                if self.filtro != antes {
                    self.mostrar();
                }
            });
        });
    }
}

impl Automacao for Servicos {
    fn ui(&mut self, ui: &mut Ui) {
        self.receber();
        self.topo(ui);
        ui.add_space(16.0);
        self.entrada_ui(ui);
        ui.add_space(12.0);
        self.filtro(ui);
        ui.add_space(8.0);
        let linhas: Vec<(Color32, bool, &[String])> = self
            .linhas
            .iter()
            .map(|l| (cor(l.situacao), false, &l.valores[..]))
            .collect();
        let altura = (ui.available_height() - 40.0).max(120.0);
        if let Some((k, duplo)) = tabela(
            ui,
            "tabela dos serviços tomados",
            &COLUNAS,
            &linhas,
            self.escolhida,
            altura,
        ) {
            self.escolhida = Some(k);
            if duplo {
                self.abrir_arquivo();
            }
        }
        let ctx = ui.ctx().clone();
        if let Some((titulo, texto)) = self.texto.clone() {
            let mut aberta = true;
            egui::Window::new(&titulo)
                .open(&mut aberta)
                .default_size(vec2(900.0, 650.0))
                .show(&ctx, |ui| {
                    ScrollArea::both().show(ui, |ui| {
                        let mut t = texto.as_str();
                        ui.add(
                            TextEdit::multiline(&mut t)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });
                });
            if !aberta {
                self.texto = None;
            }
        }
        if let Some((t, x)) = self.aviso.clone() {
            if modal(&ctx, "aviso dos serviços tomados", &t, &x, &["OK"]).is_some() {
                self.aviso = None;
            }
        }
    }
}

#[cfg(windows)]
fn escolher_pasta(pasta: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Pasta das notas de serviço")
        .set_directory(pasta)
        .pick_folder()
        .map(|p| p.display().to_string())
}

#[cfg(windows)]
fn escolher_pdf(pasta: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Relação de serviços tomados (Domínio)")
        .add_filter("PDF", &["pdf"])
        .add_filter("Todos", &["*"])
        .set_directory(pasta)
        .pick_file()
        .map(|p| p.display().to_string())
}

#[cfg(windows)]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("CSV", &["csv"])
        .set_directory(pasta)
        .set_file_name(nome)
        .save_file()
        .map(|p| p.display().to_string())
}

#[cfg(not(windows))]
fn escolher_pasta(_pasta: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
fn escolher_pdf(_pasta: &str) -> Option<String> {
    None
}

/// Fora do Windows não há a janela de salvar: grava na pasta das notas.
#[cfg(not(windows))]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    Some(crate::caminho::juntar(pasta, &[nome]))
}
