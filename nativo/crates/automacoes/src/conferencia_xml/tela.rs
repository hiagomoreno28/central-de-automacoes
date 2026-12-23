//! Tela da conferência XML × escrituração, numa página da Central nativa: empresa (a aberta pela Central),
//! competência, a pasta dos XMLs (a pasta do mês, ou "Escolher pasta...") e os relatórios do Domínio (achados na
//! pasta do mês pelo nome, ou "Escolher..."). A leitura roda em segundo plano (supermercado: milhares de NFC-e).
//! Abas:
//! - Apontamentos: não escriturada, cancelada escriturada, valor diferente, duas vezes, sem XML;
//! - Notas (XML): cada nota dos XMLs com o que a conferência achou;
//! - Domínio: cada nota do relatório com a nota do XML;
//! - Arquivos: como cada relatório foi lido e os XMLs que ficaram de fora;
//! - Registro.
//!
//! Conferir grava o histórico da competência (o "feito" do Mês). "Exportar CSV" grava os apontamentos.

use super::*;
use crate::comum::tela::{
    abas, aviso, cabecalho, campo, campo_rotulado, divisor, entrada, linha_arquivo, modal, nota,
    registro, secao, selo_lendo, selo_tom, tabela, LinhaTabela, SegundoPlano, Tom,
};
use crate::Automacao;
use eframe::egui::{self, Align, Color32, Key, Layout, RichText, Ui};
use std::path::PathBuf;
use visual::{fonte, tema, Botao, Estilo};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aba {
    Apontamentos,
    Notas,
    Dominio,
    Arquivos,
    Registro,
}

pub struct ConferenciaXml {
    arq_hist: PathBuf,
    base: PathBuf,
    pedida: String,
    cfg: Option<Config>,
    comp: String,
    /// pasta dos XMLs escolhida (senão, a pasta do mês)
    pasta_xml: Option<String>,
    /// relatórios escolhidos (senão, os achados na pasta do mês)
    escolhidos: Vec<String>,
    lido: Option<Lido>,
    lendo: Option<SegundoPlano<Lido>>,
    /// ler no primeiro quadro (a leitura precisa do `egui::Context`)
    pendente: bool,
    hist: Value,
    aba: Aba,
    marcada: Option<usize>,
    filtro: String,
    registro: String,
    aviso: Option<String>,
}

fn cor_nivel(n: Nivel) -> Color32 {
    match n {
        Nivel::Erro => tema().vermelho_tinta,
        Nivel::Atencao => tema().ambar_tinta,
    }
}

fn cor_conf(c: Conf) -> Color32 {
    match c {
        Conf::Ok => tema().tinta,
        Conf::CanceladaOk | Conf::ForaDoMes | Conf::SemRelatorio => tema().apagado,
        Conf::CanceladaSoNoDominio => tema().ambar_tinta,
        _ => tema().vermelho_tinta,
    }
}

impl ConferenciaXml {
    /// `base` = pasta da automação (onde fica o histórico); `pedida` = empresa aberta pela Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let arq_hist = base.join(HISTORICO);
        let mut aviso = None;
        let hist = crate::comum::carregar_historico(&arq_hist).unwrap_or_else(|e| {
            aviso = Some(e);
            json!({})
        });
        let hoje = chrono::Local::now().date_naive();
        let mut t = Self {
            arq_hist,
            base: base.to_path_buf(),
            pedida: pedida.unwrap_or("").to_string(),
            cfg: None,
            comp: crate::conciliacao::competencia_padrao(hoje),
            pasta_xml: None,
            escolhidos: Vec::new(),
            lido: None,
            lendo: None,
            pendente: true,
            hist,
            aba: Aba::Apontamentos,
            marcada: None,
            filtro: String::new(),
            registro: String::new(),
            aviso,
        };
        t.ler_cadastro();
        t
    }

    fn escrever(&mut self, texto: &str) {
        self.registro.push_str(texto);
        self.registro.push('\n');
    }

    fn ler_cadastro(&mut self) {
        if self.pedida.is_empty() {
            self.cfg = None;
            self.escrever("Abra pela Central, na empresa (a automação lê o cadastro dela).");
            return;
        }
        match empresa_do_cadastro(&self.base, &self.pedida) {
            Ok(c) => self.cfg = Some(c),
            Err(e) => {
                self.cfg = None;
                self.escrever(&format!("ERRO: {e}"));
            }
        }
    }

    fn comp_ok(&self) -> bool {
        crate::comum::comp_valida(self.comp.trim())
    }

    fn pasta_xml_atual(&self) -> Option<String> {
        let cfg = self.cfg.as_ref()?;
        if !self.comp_ok() {
            return None;
        }
        Some(
            self.pasta_xml
                .clone()
                .unwrap_or_else(|| pasta_do_mes(cfg, self.comp.trim())),
        )
    }

    /// Começa a leitura dos XMLs e dos relatórios em segundo plano.
    fn conferir(&mut self, ctx: &egui::Context) {
        self.pendente = false;
        if self.lendo.is_some() {
            return;
        }
        let Some(cfg) = self.cfg.clone() else { return };
        let comp = self.comp.trim().to_string();
        if !self.comp_ok() {
            self.escrever(&format!(
                "ERRO: competência inválida: {comp} (use MM/AAAA)."
            ));
            return;
        }
        let pasta_xml = self.pasta_xml_atual().unwrap_or_default();
        let relatorios = if self.escolhidos.is_empty() {
            achar_relatorios(&cfg, &comp)
        } else {
            self.escolhidos.clone()
        };
        self.escrever(&format!("\n== {} · {comp}", cfg.empresa));
        if relatorios.is_empty() {
            self.escrever(&format!(
                "Relatório do Domínio não encontrado em {} ({}). Use Escolher...",
                pasta_do_mes(&cfg, &comp),
                cfg.relatorio.join(", ")
            ));
        }
        let pedido = Pedido {
            cfg,
            comp,
            pasta_xml,
            relatorios,
        };
        self.lendo = Some(SegundoPlano::iniciar(
            ctx,
            "Lendo os XMLs e o relatório...",
            move || rodar(&pedido),
        ));
    }

    /// A leitura terminou: registro, histórico e as tabelas.
    fn receber(&mut self) {
        let Some(fim) = self.lendo.as_ref().and_then(SegundoPlano::terminou) else {
            return;
        };
        self.lendo = None;
        self.marcada = None;
        let lido = match fim {
            Ok(l) => l,
            Err(e) => {
                self.escrever(&format!("ERRO: {e}"));
                self.aviso = Some(e);
                return;
            }
        };
        self.escrever(&format!(
            "XMLs: {} arquivo(s) em {}",
            lido.arquivos_xml,
            caminho::normal(&lido.pasta_xml)
        ));
        if !lido.ignorados.is_empty() {
            self.escrever(&format!(
                "{} XML(s) de fora (veja a aba Arquivos).",
                lido.ignorados.len()
            ));
        }
        for (r, como, n) in lido.leitura_relatorios.clone() {
            self.escrever(&format!("{}: {n} nota(s); {como}", caminho::nome(&r)));
        }
        match &lido.res {
            Ok(res) => {
                for a in res.avisos.clone() {
                    self.escrever(&format!("Aviso: {a}"));
                }
                self.escrever(&resumo(res));
                let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
                let reg = registro_historico(&lido, res, &agora);
                if let Some(h) = self.hist.as_object_mut() {
                    let e = h.entry(lido.empresa.clone()).or_insert_with(|| json!({}));
                    if !e.is_object() {
                        *e = json!({});
                    }
                    e.as_object_mut().unwrap().insert(lido.comp.clone(), reg);
                }
                if let Err(e) = gravar_historico(&self.arq_hist, &self.hist) {
                    self.escrever(&format!("ERRO ao gravar o histórico: {e}"));
                }
            }
            Err(e) => self.escrever(&format!("ERRO: {e}")),
        }
        self.lido = Some(lido);
    }

    fn res(&self) -> Option<&Resultado> {
        self.lido.as_ref().and_then(|l| l.res.as_ref().ok())
    }

    fn exportar(&mut self) {
        let (Some(cfg), Some(lido)) = (&self.cfg, &self.lido) else {
            return;
        };
        let Ok(res) = &lido.res else { return };
        let nome = format!("Conferencia XML {}.csv", lido.comp.replace('/', "-"));
        let Some(p) = salvar_como(&pasta_do_mes(cfg, &lido.comp), &nome) else {
            return;
        };
        let linhas = linhas_csv(res, &lido.empresa, &lido.comp);
        match crate::conciliacao::gravar_csv(&p, &linhas) {
            Ok(()) => {
                self.escrever(&format!("CSV gravado: {p}"));
                self.aviso = Some(format!("CSV gravado:\n{p}"));
            }
            Err(e) => self.aviso = Some(e.0),
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let nome = self
            .cfg
            .as_ref()
            .map_or_else(|| self.pedida.clone(), |c| c.empresa.clone());
        let sub = if nome.is_empty() {
            "-".to_string()
        } else {
            format!("{nome} · XMLs de NF-e e NFC-e × notas escrituradas no Domínio")
        };
        let lendo = self.lendo.as_ref().map(|t| t.o_que.clone());
        let livre = lendo.is_none();
        let (mut conferir, mut exportar) = (false, false);
        cabecalho(ui, "XML × Escrituração", &sub, |ui| {
            exportar = ui
                .add(
                    Botao::new("Exportar CSV")
                        .estilo(Estilo::Primario)
                        .ativo(livre && self.res().is_some()),
                )
                .clicked();
            conferir = ui
                .add(Botao::new("Conferir").ativo(livre && self.cfg.is_some()))
                .clicked();
            if let Some(t) = &lendo {
                selo_lendo(ui, t);
            }
        });
        if exportar {
            self.exportar();
        }
        if conferir {
            self.ler_cadastro();
            self.conferir(ui.ctx());
        }
    }

    /// Cartão de entrada: competência, a pasta dos XMLs e os relatórios do Domínio.
    fn entrada_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.add_enabled_ui(self.lendo.is_none(), |ui| {
            entrada(ui, |ui| {
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    let r = campo(ui, &mut self.comp, 90.0, false);
                    if r.lost_focus() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        self.pasta_xml = None;
                        self.escolhidos.clear();
                        self.pendente = true;
                    }
                });
                if self.cfg.is_none() {
                    return;
                }
                divisor(ui);
                let pasta = self.pasta_xml_atual().unwrap_or_default();
                let n_xml = self.lido.as_ref().map(|l| l.arquivos_xml);
                let nome_xml = match (&self.pasta_xml, n_xml) {
                    (Some(p), _) => Some(caminho::normal(p)),
                    (None, Some(n)) if n > 0 => Some(format!("{n} arquivo(s) na pasta do mês")),
                    _ => None,
                };
                let mut escolheu_pasta = None;
                linha_arquivo(
                    ui,
                    "XMLs (.xml e .zip)",
                    170.0,
                    nome_xml.as_deref(),
                    "pasta",
                    "nenhum XML na pasta do mês",
                    Tom::Erro,
                    |ui| {
                        if ui.add(Botao::new("Escolher pasta...")).clicked() {
                            escolheu_pasta = escolher_pasta(&pasta);
                        }
                    },
                );
                let rels = self
                    .lido
                    .as_ref()
                    .map(|l| l.relatorios.clone())
                    .unwrap_or_else(|| self.escolhidos.clone());
                let nome_rel = match rels.len() {
                    0 => None,
                    1 => Some(caminho::nome(&rels[0])),
                    n => Some(format!(
                        "{n} arquivos: {}",
                        rels.iter()
                            .map(|r| caminho::nome(r))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                };
                let mut escolheu_rel = None;
                let mes = match (&self.cfg, self.comp_ok()) {
                    (Some(c), true) => pasta_do_mes(c, self.comp.trim()),
                    _ => String::new(),
                };
                linha_arquivo(
                    ui,
                    "Relatório do Domínio",
                    170.0,
                    nome_rel.as_deref(),
                    "encontrado",
                    "não encontrado",
                    Tom::Erro,
                    |ui| {
                        if ui.add(Botao::new("Escolher...")).clicked() {
                            escolheu_rel = escolher_relatorios(&mes);
                        }
                    },
                );
                if let Some(p) = escolheu_pasta {
                    self.pasta_xml = Some(p);
                    self.pendente = true;
                }
                if let Some(v) = escolheu_rel.filter(|v| !v.is_empty()) {
                    self.escolhidos = v;
                    self.pendente = true;
                }
            });
        });
        if self.pendente && self.lendo.is_none() {
            self.conferir(&ctx);
        }
    }

    fn selos(&self) -> Vec<(String, Tom)> {
        let Some(r) = self.res() else {
            return Vec::new();
        };
        let (e, a) = contagem(r);
        if !conferiu(r) {
            return vec![("nada conferido".into(), Tom::Neutro)];
        }
        if e + a == 0 {
            return vec![("tudo certo".into(), Tom::Ok)];
        }
        let mut v = Vec::new();
        if e > 0 {
            v.push((format!("{e} erro(s)"), Tom::Erro));
        }
        if a > 0 {
            v.push((format!("{a} atenção"), Tom::Atencao));
        }
        v
    }

    fn abas_ui(&mut self, ui: &mut Ui) {
        let (n_ap, n_nt, n_dm) = self.res().map_or((0, 0, 0), |r| {
            (r.apontamentos.len(), r.notas.len(), r.lancamentos.len())
        });
        let itens = [
            (Aba::Apontamentos, format!("Apontamentos ({n_ap})")),
            (Aba::Notas, format!("Notas dos XMLs ({n_nt})")),
            (Aba::Dominio, format!("Domínio ({n_dm})")),
            (Aba::Arquivos, "Arquivos".to_string()),
            (Aba::Registro, "Registro".to_string()),
        ];
        ui.horizontal(|ui| {
            if abas(ui, &itens, &mut self.aba) {
                self.marcada = None;
            }
            if matches!(self.aba, Aba::Notas | Aba::Dominio) {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Procurar")
                        .font(fonte("corpo"))
                        .color(tema().apagado),
                );
                if campo(ui, &mut self.filtro, 160.0, false).changed() {
                    self.marcada = None;
                }
            }
            let selos = self.selos();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (t, tom) in selos.iter().rev() {
                    selo_tom(ui, t, *tom);
                }
            });
        });
    }

    fn sem_resultado(&self, ui: &mut Ui) -> bool {
        if self.res().is_none() {
            let t = match self.lido.as_ref().map(|l| &l.res) {
                Some(Err(e)) => e.clone(),
                _ if self.lendo.is_some() => "Lendo...".into(),
                _ => "Sem conferência: veja o Registro.".into(),
            };
            aviso(ui, &t, Tom::Neutro);
            return true;
        }
        false
    }

    fn apontamentos(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().unwrap();
        for a in &res.avisos {
            aviso(ui, a, Tom::Atencao);
        }
        if res.apontamentos.is_empty() && !conferiu(res) {
            aviso(
                ui,
                "Nada conferido: faltam notas nos XMLs ou no relatório (veja a aba Arquivos).",
                Tom::Neutro,
            );
            return;
        }
        if res.apontamentos.is_empty() {
            aviso(
                ui,
                "Nenhum apontamento: as notas dos XMLs batem com o Domínio.",
                Tom::Ok,
            );
            return;
        }
        let linhas: Vec<[String; 8]> = res
            .apontamentos
            .iter()
            .map(|a| linha_apontamento(a, res))
            .collect();
        let tab: Vec<LinhaTabela> = res
            .apontamentos
            .iter()
            .zip(&linhas)
            .map(|(a, l)| (cor_nivel(a.nivel), a.nivel == Nivel::Erro, l.as_slice()))
            .collect();
        let alto = if self.marcada.is_some() {
            altura - 70.0
        } else {
            altura
        } - 22.0 * res.avisos.len() as f32;
        let clicada = tabela(
            ui,
            "apontamentos da conferência xml",
            &[
                ("Nível", 70.0, false),
                ("Tipo", 170.0, false),
                ("Lado", 60.0, false),
                ("Nota", 120.0, false),
                ("Participante", 220.0, false),
                ("Emissão", 85.0, false),
                ("XML", 100.0, true),
                ("Domínio", 100.0, true),
            ],
            &tab,
            self.marcada,
            alto.max(120.0),
        );
        let texto = self
            .marcada
            .and_then(|k| res.apontamentos.get(k))
            .map(|a| a.texto.clone());
        if let Some((k, _)) = clicada {
            self.marcada = Some(k);
        }
        if let Some(t) = texto {
            ui.add_space(6.0);
            ui.label(RichText::new(t).font(fonte("corpo")).color(tema().tinta));
        } else {
            ui.add_space(4.0);
            nota(ui, "Clique num apontamento para ver o detalhe.");
        }
    }

    fn notas(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().unwrap();
        let f = crate::conciliacao::norm(self.filtro.trim());
        let linhas: Vec<(Color32, [String; 9])> = res
            .notas
            .iter()
            .map(|n| (cor_conf(n.conf), linha_nota(n, res)))
            .filter(|(_, l)| {
                f.is_empty() || l.iter().any(|c| crate::conciliacao::norm(c).contains(&f))
            })
            .collect();
        let tab: Vec<LinhaTabela> = linhas
            .iter()
            .map(|(c, l)| (*c, false, l.as_slice()))
            .collect();
        if let Some((k, _)) = tabela(
            ui,
            "notas dos xmls",
            &[
                ("Conferência", 170.0, false),
                ("Lado", 60.0, false),
                ("Nota", 120.0, false),
                ("Emissão", 85.0, false),
                ("Participante", 240.0, false),
                ("XML", 100.0, true),
                ("Domínio", 140.0, true),
                ("Situação", 100.0, false),
                ("Arquivo", 320.0, false),
            ],
            &tab,
            self.marcada,
            altura,
        ) {
            self.marcada = Some(k);
        }
    }

    fn dominio(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().unwrap();
        let f = crate::conciliacao::norm(self.filtro.trim());
        let linhas: Vec<(Color32, [String; 7])> = (0..res.lancamentos.len())
            .map(|k| {
                let c = match res.lanc_nota[k] {
                    Some(i) => cor_conf(res.notas[i].conf),
                    None if res.lancamentos[k].cancelada => tema().apagado,
                    None => tema().ambar_tinta,
                };
                (c, linha_lanc(k, res))
            })
            .filter(|(_, l)| {
                f.is_empty() || l.iter().any(|c| crate::conciliacao::norm(c).contains(&f))
            })
            .collect();
        let tab: Vec<LinhaTabela> = linhas
            .iter()
            .map(|(c, l)| (*c, false, l.as_slice()))
            .collect();
        if let Some((k, _)) = tabela(
            ui,
            "notas do relatório do domínio",
            &[
                ("Conferência", 170.0, false),
                ("Lado", 60.0, false),
                ("Nota", 120.0, false),
                ("Data", 85.0, false),
                ("Participante", 260.0, false),
                ("Valor", 110.0, true),
                ("Onde", 340.0, false),
            ],
            &tab,
            self.marcada,
            altura,
        ) {
            self.marcada = Some(k);
        }
    }

    fn arquivos(&mut self, ui: &mut Ui, altura: f32) {
        let Some(lido) = &self.lido else {
            aviso(ui, "Ainda não li nada.", Tom::Neutro);
            return;
        };
        let mut linhas: Vec<(Color32, [String; 3])> = Vec::new();
        for (r, como, n) in &lido.leitura_relatorios {
            let c = if como.starts_with("ERRO") || *n == 0 {
                tema().vermelho_tinta
            } else {
                tema().positivo
            };
            linhas.push((
                c,
                [
                    caminho::nome(r),
                    format!("relatório do Domínio: {n} nota(s)"),
                    como.clone(),
                ],
            ));
        }
        let fora = self.res().map(|r| r.outro_cnpj.clone()).unwrap_or_default();
        for i in lido.ignorados.iter().chain(&fora) {
            linhas.push((
                tema().apagado,
                [i.arquivo.clone(), "XML de fora".into(), i.motivo.clone()],
            ));
        }
        nota(
            ui,
            &format!(
                "{} arquivo(s) .xml/.zip lidos em {}. Abaixo, os relatórios e os XMLs que ficaram de fora.",
                lido.arquivos_xml,
                caminho::normal(&lido.pasta_xml)
            ),
        );
        ui.add_space(4.0);
        let tab: Vec<LinhaTabela> = linhas
            .iter()
            .map(|(c, l)| (*c, false, l.as_slice()))
            .collect();
        tabela(
            ui,
            "arquivos da conferência xml",
            &[
                ("Arquivo", 380.0, false),
                ("O que é", 200.0, false),
                ("Situação", 500.0, false),
            ],
            &tab,
            None,
            altura - 24.0,
        );
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(texto) = self.aviso.clone() {
            if modal(
                ctx,
                "aviso da conferência xml",
                "XML × Escrituração",
                &texto,
                &["OK"],
            )
            .is_some()
            {
                self.aviso = None;
            }
        }
    }
}

impl Automacao for ConferenciaXml {
    fn ui(&mut self, ui: &mut Ui) {
        self.receber();
        self.topo(ui);
        ui.add_space(16.0);
        self.entrada_ui(ui);
        ui.add_space(16.0);
        self.abas_ui(ui);
        ui.add_space(10.0);
        let alto = (ui.available_height() - 30.0).max(160.0);
        match self.aba {
            Aba::Apontamentos => self.apontamentos(ui, alto),
            Aba::Notas => self.notas(ui, alto),
            Aba::Dominio => self.dominio(ui, alto),
            Aba::Arquivos => self.arquivos(ui, alto),
            Aba::Registro => secao(
                ui,
                "Registro",
                "",
                |_| {},
                |ui| {
                    registro(
                        ui,
                        "registro da conferência xml",
                        &self.registro,
                        alto - 70.0,
                    )
                },
            ),
        }
        self.janelas(ui.ctx());
    }
}

#[cfg(windows)]
fn escolher_pasta(pasta: &str) -> Option<String> {
    let mut d = rfd::FileDialog::new().set_title("Pasta dos XMLs do mês");
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_folder().map(|p| p.display().to_string())
}

#[cfg(not(windows))]
fn escolher_pasta(_pasta: &str) -> Option<String> {
    None
}

#[cfg(windows)]
fn escolher_relatorios(pasta: &str) -> Option<Vec<String>> {
    let mut d = rfd::FileDialog::new()
        .set_title("Relatório de entradas e saídas do Domínio")
        .add_filter("Excel, CSV ou PDF", &["xls", "xlsx", "csv", "pdf"])
        .add_filter("Todos", &["*"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_files()
        .map(|v| v.into_iter().map(|p| p.display().to_string()).collect())
}

#[cfg(not(windows))]
fn escolher_relatorios(_pasta: &str) -> Option<Vec<String>> {
    None
}

#[cfg(windows)]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    let mut d = rfd::FileDialog::new()
        .set_file_name(nome)
        .add_filter("CSV (Excel)", &["csv"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.save_file().map(|p| p.display().to_string())
}

#[cfg(not(windows))]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    Some(caminho::juntar(pasta, &[nome]))
}
