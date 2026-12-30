//! Tela da Revisão Fiscal × Balancete, numa aba da Central nativa: empresa (a aberta pela Central), competência e
//! o balancete (o Excel ou o PDF da pasta do mês ou "Escolher balancete..."). "REVISAR" lê as EFDs e o balancete, mostra os
//! apontamentos (só os problemas, ou tudo) e grava o histórico (o "feito" do Mês); "Exportar CSV" salva a tabela.
//! Abas: Apontamentos, Por conta (o que os TXT das EFDs levam a cada conta x o balancete) e Registro.

use super::*;
use crate::balancete::gravar_csv;
use crate::comum::carregar_historico;
use crate::comum::tela::{campo, modal, registro, rotulo, tabela, LinhaTabela};
use crate::Automacao;
use eframe::egui::{Align, Color32, Key, Layout, RichText, Ui};
use visual::{fonte, tema, Botao, Estilo};

fn cor(sev: &str) -> Color32 {
    match sev {
        ERRO => visual::tema().vermelho_tinta,
        ATENCAO => tema().ambar_tinta,
        INFO => tema().info_tinta,
        "ok" => tema().positivo,
        _ => tema().tinta,
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Aba {
    Apontamentos,
    PorConta,
    Registro,
}

pub struct RevisaoFiscal {
    arq_hist: PathBuf,
    hist: Value,
    empresa: Option<(Cadastro, Empresa)>,
    comp: String,
    /// balancete escolhido à mão (vale até trocar a competência)
    escolhido: Option<String>,
    escolhido_para: String,
    res: Option<Revisao>,
    so_problemas: bool,
    aba: Aba,
    log: String,
    aviso: Option<String>,
}

impl RevisaoFiscal {
    /// `base` = pasta da automação (onde fica o histórico); `pedida` = empresa aberta pela Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let arq_hist = base.join(HISTORICO);
        let mut log = String::new();
        let hist = carregar_historico(&arq_hist).unwrap_or_else(|e| {
            log.push_str(&format!("ERRO: {e}\n"));
            json!({})
        });
        let empresa = match pedida.filter(|p| !p.is_empty()) {
            None => {
                log.push_str("Abra pela Central, na empresa (a revisão lê o cadastro dela).\n");
                None
            }
            Some(p) => match empresa_do_cadastro(base, p) {
                Ok(e) => Some(e),
                Err(e) => {
                    log.push_str(&format!("ERRO: {e}\n"));
                    None
                }
            },
        };
        let hoje = chrono::Local::now().date_naive();
        Self {
            arq_hist,
            hist,
            empresa,
            comp: crate::conciliacao::competencia_padrao(hoje),
            escolhido: None,
            escolhido_para: String::new(),
            res: None,
            so_problemas: true,
            aba: Aba::Apontamentos,
            log,
            aviso: None,
        }
    }

    fn escrever(&mut self, t: &str) {
        self.log.push_str(t);
        self.log.push('\n');
    }

    fn nome_hist(&self) -> String {
        self.empresa
            .as_ref()
            .map(|(_, e)| {
                e.dados
                    .get("nomes")
                    .and_then(|n| n.get(AUTOMACAO))
                    .and_then(Value::as_str)
                    .unwrap_or(&e.nome)
                    .to_string()
            })
            .unwrap_or_default()
    }

    fn escolhido_valido(&self) -> Option<String> {
        self.escolhido
            .clone()
            .filter(|_| self.escolhido_para == self.comp.trim())
    }

    fn revisar(&mut self) {
        let Some((cad, emp)) = &self.empresa else {
            self.aviso = Some("Abra pela Central, numa empresa com a revisão ligada.".into());
            return;
        };
        let comp = self.comp.trim().to_string();
        let escolhido = self.escolhido_valido();
        match revisar(
            cad,
            emp,
            &comp,
            escolhido.as_deref(),
            &Leitores::de_verdade(),
        ) {
            Ok(r) => {
                let texto = texto_lido(&r);
                let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
                let nome = self.nome_hist();
                let arq = &self.arq_hist;
                let gravou = crate::comum::com_historico(arq, &mut self.hist, |h| {
                    gravar_historico(h, arq, &nome, &comp, &r, &agora).map_err(|e| e.0)
                });
                if let Err(e) = gravou {
                    self.escrever(&format!("ERRO: {e}"));
                }
                self.escrever(&format!("\n== {comp} ({agora})\n{texto}"));
                self.res = Some(r);
                self.aba = Aba::Apontamentos;
            }
            Err(e) => {
                self.res = None;
                self.escrever(&format!("ERRO: {e}"));
                self.aviso = Some(e.0);
            }
        }
    }

    fn escolher(&mut self) {
        let Some((_, emp)) = &self.empresa else {
            return;
        };
        let pasta = pasta_para_escolher(emp, self.comp.trim());
        if let Some(p) = escolher_pdf(&pasta.display().to_string()) {
            self.escolhido = Some(p);
            self.escolhido_para = self.comp.trim().to_string();
        }
    }

    fn exportar(&mut self) {
        let Some(r) = &self.res else {
            self.aviso = Some("Faça a revisão primeiro (REVISAR).".into());
            return;
        };
        let pasta = Path::new(&r.balancete.caminho)
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let Some(arq) = salvar_como(&pasta, &nome_csv(self.comp.trim())) else {
            return;
        };
        let linhas = linhas_csv(r);
        match gravar_csv(&arq, &linhas) {
            Ok(()) => self.escrever(&format!("CSV salvo: {arq}")),
            Err(e) => self.aviso = Some(e),
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Revisão Fiscal × Balancete")
                    .font(fonte("titulo"))
                    .color(tema().tinta),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if ui.add(Botao::new("Exportar CSV")).clicked() {
                    self.exportar();
                }
                if ui
                    .add(Botao::new("REVISAR").estilo(Estilo::Primario))
                    .clicked()
                {
                    self.revisar();
                }
            });
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            rotulo(ui, "Empresa");
            let nome = self
                .empresa
                .as_ref()
                .map_or("-".to_string(), |(_, e)| e.nome.clone());
            ui.label(
                RichText::new(nome)
                    .font(fonte("corpo_m"))
                    .color(tema().tinta),
            );
            ui.add_space(16.0);
            rotulo(ui, "Competência (MM/AAAA)");
            let r = campo(ui, &mut self.comp, 80.0, false);
            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.revisar();
            }
            ui.add_space(16.0);
            if ui.add(Botao::new("Escolher balancete...")).clicked() {
                self.escolher();
            }
            let txt = match self.escolhido_valido() {
                Some(p) => crate::caminho::nome(&p),
                None => "o \"BALANCETE\" da pasta do mês (Excel ou PDF)".to_string(),
            };
            ui.label(
                RichText::new(txt)
                    .font(fonte("corpo"))
                    .color(tema().apagado),
            );
            if self.escolhido_valido().is_some() && ui.add(Botao::new("×")).clicked() {
                self.escolhido = None;
            }
        });
    }

    fn abas(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (aba, nome) in [
                (Aba::Apontamentos, "Apontamentos"),
                (Aba::PorConta, "Por conta"),
                (Aba::Registro, "Registro"),
            ] {
                let estilo = if self.aba == aba {
                    Estilo::Primario
                } else {
                    Estilo::Contorno
                };
                if ui.add(Botao::new(nome).estilo(estilo)).clicked() {
                    self.aba = aba;
                }
            }
            if self.aba == Aba::Apontamentos {
                ui.add_space(12.0);
                ui.checkbox(&mut self.so_problemas, "Só os problemas");
            }
            if let Some(r) = &self.res {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(resumo(&r.apontamentos))
                            .font(fonte("corpo_m"))
                            .color(tema().tinta),
                    );
                });
            }
        });
        ui.add_space(6.0);
        let altura = (ui.available_height() - 40.0).max(160.0);
        match self.aba {
            Aba::Apontamentos => {
                let Some(r) = &self.res else {
                    rotulo(
                        ui,
                        "REVISAR lê o PDF da EFD ICMS, o recibo da EFD Contribuições e o balancete do mês.",
                    );
                    return;
                };
                let linhas = linhas_apontamentos(&r.apontamentos, self.so_problemas);
                if linhas.is_empty() {
                    ui.label(
                        RichText::new("Nenhum problema: a apuração está no balancete e os impostos do mês anterior foram pagos.")
                            .font(fonte("corpo_m"))
                            .color(tema().positivo),
                    );
                    return;
                }
                let ls: Vec<LinhaTabela> = linhas
                    .iter()
                    .map(|(s, v)| (cor(s), false, &v[..]))
                    .collect();
                tabela(
                    ui,
                    "apontamentos da revisão fiscal",
                    &[
                        ("Gravidade", 75.0, false),
                        ("Grupo", 120.0, false),
                        ("Conta", 240.0, false),
                        ("Valor", 100.0, true),
                        ("Problema", 420.0, false),
                        ("O que conferir", 420.0, false),
                    ],
                    &ls,
                    None,
                    altura,
                );
            }
            Aba::PorConta => {
                let Some(r) = &self.res else {
                    return;
                };
                let linhas = linhas_por_conta(r);
                let ls: Vec<LinhaTabela> = linhas
                    .iter()
                    .map(|(ok, v)| {
                        (
                            if *ok {
                                tema().tinta
                            } else {
                                visual::tema().vermelho_tinta
                            },
                            false,
                            &v[..],
                        )
                    })
                    .collect();
                tabela(
                    ui,
                    "por conta da revisão fiscal",
                    &[
                        ("Conta", 260.0, false),
                        ("De onde", 150.0, false),
                        ("Débito EFD", 110.0, true),
                        ("Débito balancete", 120.0, true),
                        ("Crédito EFD", 110.0, true),
                        ("Crédito balancete", 120.0, true),
                    ],
                    &ls,
                    None,
                    altura,
                );
            }
            Aba::Registro => registro(ui, "registro da revisão fiscal", &self.log, altura),
        }
    }

    fn historico_ui(&self, ui: &mut Ui) {
        let linhas = linhas_historico(&self.hist, &self.nome_hist());
        if linhas.is_empty() {
            return;
        }
        let ultimas: Vec<String> = linhas
            .iter()
            .take(4)
            .map(|l| format!("{}: {} erro(s), {} atenção", l[0], l[1], l[2]))
            .collect();
        rotulo(
            ui,
            &format!("Revisões anteriores  ·  {}", ultimas.join("   ·   ")),
        );
    }
}

/// Linhas da aba "Por conta": (confere?, valores).
pub fn linhas_por_conta(r: &Revisao) -> Vec<(bool, [String; 6])> {
    let tol = 0.01;
    r.esperados
        .iter()
        .map(|e| {
            let c = r.balancete.contas.iter().find(|c| c.codigo == e.conta);
            let (d, cr) = c.map_or((0.0, 0.0), |c| (c.debito, c.credito));
            let nome = c.map_or(e.conta.clone(), |c| format!("{} {}", c.codigo, c.descricao));
            // o lado "a mais" do pagamento não conta como diferença aqui: só o que falta ou o dobro
            let ok = (e.debito <= tol || d + tol >= e.debito)
                && (e.credito <= tol || cr + tol >= e.credito);
            (
                ok,
                [
                    nome,
                    e.origens.join(", "),
                    brl(Some(e.debito)),
                    brl(Some(d)),
                    brl(Some(e.credito)),
                    brl(Some(cr)),
                ],
            )
        })
        .collect()
}

impl Automacao for RevisaoFiscal {
    fn ui(&mut self, ui: &mut Ui) {
        self.topo(ui);
        ui.add_space(6.0);
        self.historico_ui(ui);
        ui.add_space(10.0);
        self.abas(ui);
        if let Some(t) = self.aviso.clone() {
            if modal(
                ui.ctx(),
                "aviso da revisão fiscal",
                "Revisão Fiscal × Balancete",
                &t,
                &["OK"],
            )
            .is_some()
            {
                self.aviso = None;
            }
        }
    }
}

#[cfg(windows)]
fn escolher_pdf(pasta: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Balancete do mês (Excel ou PDF do Domínio)")
        .add_filter("PDF ou Excel", &["pdf", "xls", "xlsx"])
        .add_filter("Todos", &["*"])
        .set_directory(pasta)
        .pick_file()
        .map(|p| p.display().to_string())
}

#[cfg(windows)]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("CSV (Excel)", &["csv"])
        .set_directory(pasta)
        .set_file_name(nome)
        .save_file()
        .map(|p| p.display().to_string())
}

#[cfg(not(windows))]
fn escolher_pdf(_pasta: &str) -> Option<String> {
    None
}

/// Fora do Windows não há a janela de salvar: grava na pasta do balancete.
#[cfg(not(windows))]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    Some(crate::caminho::juntar(pasta, &[nome]))
}
