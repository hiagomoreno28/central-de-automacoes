//! Tela de Vendas em cartão × banco, numa aba da Central nativa: empresa (a aberta pela Central), competência,
//! o relatório de cartão do mês (achado na pasta do mês pelos padrões do cadastro, ou "Escolher...") e os
//! extratos dos bancos do cadastro. A leitura roda em segundo plano (`SegundoPlano`). Abas:
//! - Apontamentos: dias com diferença, data trocada, crédito sem baixa e as contas de cartão paradas no razão;
//! - Bandeiras: o mês de cada grupo (vendas, bruto, taxa, líquido, banco, diferença);
//! - Dia a dia: cada dia de cada grupo;
//! - Fora da conferência: bandeiras sem grupo e baixas fora dos bancos (PIX, crediário, caixa);
//! - Contas no razão: as contas de cartão a receber do Domínio (só com o razão do mês na pasta);
//! - Registro.
//!
//! Ler grava o histórico da competência (o "feito" do Mês). "Exportar CSV" grava tudo para mandar ou arquivar.

use super::*;
use crate::comum::tela::{
    abas, aviso, cabecalho, campo, campo_rotulado, divisor, entrada, linha_arquivo, modal, nota,
    registro, secao, selo_lendo, selo_tom, tabela, SegundoPlano, Tom,
};
use crate::Automacao;
use eframe::egui::{self, Align, Color32, Key, Layout, RichText, Ui};
use visual::{fonte, tema, Botao, Estilo};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aba {
    Apontamentos,
    Bandeiras,
    Dias,
    Fora,
    Contas,
    Registro,
}

pub struct ConciliacaoCartoes {
    arq_hist: PathBuf,
    base: PathBuf,
    pedida: String,
    cfg: Option<Config>,
    comp: String,
    escolhidos: Vec<String>,
    leitura: Option<Leitura>,
    lendo: Option<SegundoPlano<Leitura>>,
    pendente: bool,
    aba: Aba,
    so_div: bool,
    marcada: Option<usize>,
    registro: String,
    aviso: Option<String>,
}

fn cor(n: Nivel) -> Color32 {
    match n {
        Nivel::Erro => tema().vermelho_tinta,
        Nivel::Atencao => tema().ambar_tinta,
        Nivel::Info => tema().info_tinta,
    }
}

impl ConciliacaoCartoes {
    /// `base` = pasta da automação (onde fica o histórico); `pedida` = empresa aberta pela Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let hoje = chrono::Local::now().date_naive();
        let mut t = Self {
            arq_hist: arq_historico(base),
            base: base.to_path_buf(),
            pedida: pedida.unwrap_or("").to_string(),
            cfg: None,
            comp: crate::conciliacao::competencia_padrao(hoje),
            escolhidos: Vec::new(),
            leitura: None,
            lendo: None,
            pendente: true,
            aba: Aba::Apontamentos,
            so_div: true,
            marcada: None,
            registro: String::new(),
            aviso: None,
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
            Ok(c) => {
                if c.bancos.is_empty() {
                    self.escrever(
                        "Aviso: a empresa não tem bancos.json (contas bancárias e arquivo do extrato).",
                    );
                }
                self.cfg = Some(c);
            }
            Err(e) => {
                self.cfg = None;
                self.escrever(&format!("ERRO: {e}"));
            }
        }
    }

    fn comp_ok(&self) -> bool {
        crate::comum::comp_valida(self.comp.trim())
    }

    /// Começa a leitura do mês em segundo plano.
    fn carregar(&mut self, ctx: &egui::Context) {
        self.pendente = false;
        self.marcada = None;
        let Some(cfg) = self.cfg.clone() else { return };
        let comp = self.comp.trim().to_string();
        if !self.comp_ok() {
            self.escrever(&format!(
                "ERRO: competência inválida: {comp} (use MM/AAAA)."
            ));
            return;
        }
        self.leitura = None;
        let escolhidos = self.escolhidos.clone();
        self.lendo = Some(SegundoPlano::iniciar(
            ctx,
            "Lendo o relatório e os extratos...",
            move || ler_mes(&cfg, &comp, &escolhidos),
        ));
    }

    /// A leitura terminou: registro, histórico e o resultado na tela.
    fn lido(&mut self, l: Leitura) {
        self.escrever(&format!("\n== {} · {}", l.empresa, l.comp));
        for p in &l.relatorios {
            self.escrever(&format!("Relatório: {p}"));
        }
        for p in &l.razoes {
            self.escrever(&format!("Razão: {p}"));
        }
        match &l.resultado {
            Err(e) => self.escrever(&format!("ERRO: {e}")),
            Ok(res) => {
                for (arq, modelo, n) in &res.relatorios {
                    self.escrever(&format!("{}: {modelo}, {n} linha(s)", caminho::nome(arq)));
                }
                for (b, s) in &res.bancos {
                    self.escrever(&format!("Extrato {b}: {s}"));
                }
                for a in &res.avisos {
                    self.escrever(&format!("Aviso: {a}"));
                }
                self.escrever(&resumo(res));
                let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
                let reg = registro_historico(&l, res, &agora);
                let mut hist = match crate::comum::carregar_historico(&self.arq_hist) {
                    Ok(h) => h,
                    Err(e) => {
                        self.escrever(&format!("ERRO ao ler o histórico: {e}"));
                        json!({})
                    }
                };
                if let Some(h) = hist.as_object_mut() {
                    let e = h.entry(l.empresa.clone()).or_insert_with(|| json!({}));
                    if !e.is_object() {
                        *e = json!({});
                    }
                    e.as_object_mut().unwrap().insert(l.comp.clone(), reg);
                }
                if let Err(e) = gravar_historico(&self.arq_hist, &hist) {
                    self.escrever(&format!("ERRO ao gravar o histórico: {e}"));
                }
            }
        }
        self.leitura = Some(l);
    }

    fn res(&self) -> Option<&Resultado> {
        self.leitura
            .as_ref()
            .and_then(|l| l.resultado.as_ref().ok())
    }

    fn exportar(&mut self) {
        let (Some(cfg), Some(l)) = (&self.cfg, &self.leitura) else {
            return;
        };
        let Ok(res) = &l.resultado else { return };
        let nome = format!("Vendas em cartao x banco {}.csv", l.comp.replace('/', "-"));
        let Some(p) = salvar_como(&pasta_do_mes(cfg, &l.comp), &nome) else {
            return;
        };
        let linhas = linhas_csv(res, cfg, &l.empresa, &l.comp);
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
            format!("{nome} · relatório de cartão × créditos no extrato")
        };
        let lendo = self.lendo.as_ref().map(|t| t.o_que.clone());
        let livre = lendo.is_none();
        let (mut exportar, mut recarregar) = (false, false);
        cabecalho(ui, "Vendas em cartão × banco", &sub, |ui| {
            exportar = ui
                .add(
                    Botao::new("Exportar CSV")
                        .estilo(Estilo::Primario)
                        .ativo(livre && self.res().is_some()),
                )
                .clicked();
            recarregar = ui.add(Botao::new("Recarregar").ativo(livre)).clicked();
            if let Some(t) = &lendo {
                selo_lendo(ui, t);
            }
        });
        if exportar {
            self.exportar();
        }
        if recarregar {
            self.ler_cadastro();
            self.carregar(ui.ctx());
        }
    }

    /// Cartão de entrada: competência, relatório e extratos.
    fn entrada_ui(&mut self, ui: &mut Ui) {
        let livre = self.lendo.is_none();
        let ctx = ui.ctx().clone();
        ui.add_enabled_ui(livre, |ui| {
            entrada(ui, |ui| {
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    let r = campo(ui, &mut self.comp, 90.0, false);
                    if r.lost_focus() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        let mudou = self
                            .leitura
                            .as_ref()
                            .is_none_or(|l| l.comp != self.comp.trim());
                        if mudou {
                            self.escolhidos.clear();
                            self.carregar(&ctx);
                        }
                    }
                });
                if self.cfg.is_none() {
                    return;
                }
                divisor(ui);
                let rel = self.leitura.as_ref().and_then(|l| {
                    (!l.relatorios.is_empty()).then(|| {
                        l.relatorios
                            .iter()
                            .map(|p| caminho::nome(p))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                });
                let pasta = match (&self.cfg, self.comp_ok()) {
                    (Some(c), true) => pasta_do_mes(c, self.comp.trim()),
                    _ => String::new(),
                };
                let mut escolheu = None;
                linha_arquivo(
                    ui,
                    "Relatório de cartão",
                    170.0,
                    rel.as_deref(),
                    if self.escolhidos.is_empty() {
                        "encontrado"
                    } else {
                        "escolhido"
                    },
                    if livre {
                        "não encontrado"
                    } else {
                        "procurando..."
                    },
                    if livre { Tom::Erro } else { Tom::Neutro },
                    |ui| {
                        if ui.add(Botao::new("Escolher...")).clicked() {
                            escolheu = escolher(&pasta);
                        }
                    },
                );
                if let Some(ps) = escolheu {
                    self.escolhidos = ps;
                    self.carregar(&ctx);
                }
                if let Some(res) = self.res() {
                    let bancos: Vec<(String, bool)> = res
                        .bancos
                        .iter()
                        .map(|(b, s)| (format!("{b}: {s}"), s.ends_with("lançamento(s)")))
                        .collect();
                    for (t, ok) in bancos {
                        ui.horizontal(|ui| {
                            ui.add_space(180.0);
                            selo_tom(
                                ui,
                                if ok { "extrato" } else { "sem extrato" },
                                if ok { Tom::Ok } else { Tom::Atencao },
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(t)
                                        .font(fonte("legenda"))
                                        .color(tema().apagado),
                                )
                                .truncate(),
                            );
                        });
                    }
                }
            });
        });
    }

    fn selos(&self) -> Vec<(String, Tom)> {
        let Some(r) = self.res() else {
            return Vec::new();
        };
        let (e, a) = (r.conta(Nivel::Erro), r.conta(Nivel::Atencao));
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
        let (n_ap, n_fora, n_contas) = self.res().map_or((0, 0, 0), |r| {
            (
                r.apontamentos
                    .iter()
                    .filter(|a| a.nivel != Nivel::Info)
                    .count(),
                r.fora.len(),
                r.contas.len(),
            )
        });
        let itens = [
            (Aba::Apontamentos, format!("Apontamentos ({n_ap})")),
            (Aba::Bandeiras, "Bandeiras".to_string()),
            (Aba::Dias, "Dia a dia".to_string()),
            (Aba::Fora, format!("Fora da conferência ({n_fora})")),
            (Aba::Contas, format!("Contas no razão ({n_contas})")),
            (Aba::Registro, "Registro".to_string()),
        ];
        ui.horizontal(|ui| {
            if abas(ui, &itens, &mut self.aba) {
                self.marcada = None;
            }
            if self.aba == Aba::Dias {
                ui.add_space(8.0);
                ui.checkbox(&mut self.so_div, "Só os dias com diferença");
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
        if self.lendo.is_some() {
            aviso(ui, "Lendo...", Tom::Neutro);
            return true;
        }
        if self.res().is_none() {
            aviso(ui, "Nada conferido ainda: veja o Registro.", Tom::Neutro);
            return true;
        }
        false
    }

    fn apontamentos(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().cloned().unwrap();
        if res.apontamentos.is_empty() {
            aviso(
                ui,
                "Tudo batendo: o líquido do relatório caiu no banco em todos os dias.",
                Tom::Ok,
            );
            return;
        }
        let linhas: Vec<[String; 6]> = res.apontamentos.iter().map(linha_apontamento).collect();
        let tab: Vec<(Color32, bool, &[String])> = res
            .apontamentos
            .iter()
            .zip(&linhas)
            .map(|(a, l)| (cor(a.nivel), a.nivel == Nivel::Erro, l.as_slice()))
            .collect();
        if let Some((k, _)) = tabela(
            ui,
            "apontamentos dos cartões",
            &[
                ("Nível", 70.0, false),
                ("Tipo", 150.0, false),
                ("Onde", 200.0, false),
                ("Data", 85.0, false),
                ("Diferença", 100.0, true),
                ("Apontamento", 640.0, false),
            ],
            &tab,
            self.marcada,
            altura * 0.75,
        ) {
            self.marcada = Some(k);
        }
        if let Some(a) = self.marcada.and_then(|k| res.apontamentos.get(k)) {
            ui.add_space(6.0);
            ui.label(
                RichText::new(&a.texto)
                    .font(fonte("corpo"))
                    .color(tema().tinta),
            );
        }
    }

    fn bandeiras(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().cloned().unwrap();
        if res.grupos.is_empty() {
            aviso(
                ui,
                "Nenhuma venda de bandeira conferida: veja a aba Fora da conferência.",
                Tom::Atencao,
            );
            return;
        }
        let linhas: Vec<[String; 9]> = res.grupos.iter().map(linha_grupo).collect();
        let tab: Vec<(Color32, bool, &[String])> = res
            .grupos
            .iter()
            .zip(&linhas)
            .map(|(g, l)| {
                (
                    if g.dias_div == 0 {
                        tema().positivo
                    } else {
                        tema().vermelho_tinta
                    },
                    false,
                    l.as_slice(),
                )
            })
            .collect();
        nota(
            ui,
            "Líquido = o que o relatório diz que caiu no banco; Banco = os créditos do extrato com o histórico da bandeira.",
        );
        ui.add_space(4.0);
        tabela(
            ui,
            "bandeiras dos cartões",
            &[
                ("Bandeira", 210.0, false),
                ("Vendas", 60.0, true),
                ("Bruto", 110.0, true),
                ("Taxa", 95.0, true),
                ("% taxa", 65.0, true),
                ("Líquido", 110.0, true),
                ("Banco", 110.0, true),
                ("Diferença", 95.0, true),
                ("Situação", 200.0, false),
            ],
            &tab,
            None,
            altura - 24.0,
        );
    }

    fn dias(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().cloned().unwrap();
        let grupos = self
            .cfg
            .as_ref()
            .map(|c| c.grupos.clone())
            .unwrap_or_default();
        let vis: Vec<&Dia> = res
            .dias
            .iter()
            .filter(|d| !self.so_div || d.situacao != Situacao::Bate)
            .collect();
        if vis.is_empty() {
            aviso(ui, "Nenhum dia com diferença.", Tom::Ok);
            return;
        }
        let linhas: Vec<[String; 6]> = vis.iter().map(|d| linha_dia(d, &grupos)).collect();
        let tab: Vec<(Color32, bool, &[String])> = vis
            .iter()
            .zip(&linhas)
            .map(|(d, l)| {
                let c = match d.situacao {
                    Situacao::Bate => tema().tinta,
                    Situacao::DataTrocada(_) | Situacao::SoBanco => tema().ambar_tinta,
                    _ => tema().vermelho_tinta,
                };
                (c, false, l.as_slice())
            })
            .collect();
        tabela(
            ui,
            "dias dos cartões",
            &[
                ("Data", 90.0, false),
                ("Bandeira", 220.0, false),
                ("Relatório", 120.0, true),
                ("Banco", 120.0, true),
                ("Diferença", 110.0, true),
                ("Situação", 300.0, false),
            ],
            &tab,
            None,
            altura,
        );
    }

    fn fora(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().cloned().unwrap();
        if res.fora.is_empty() {
            aviso(
                ui,
                "Todas as linhas do relatório entraram na conferência.",
                Tom::Ok,
            );
            return;
        }
        let linhas: Vec<[String; 5]> = res.fora.iter().map(linha_fora).collect();
        let tab: Vec<(Color32, bool, &[String])> = linhas
            .iter()
            .map(|l| (tema().tinta, false, l.as_slice()))
            .collect();
        nota(
            ui,
            "PIX, vales, crediário e baixas no caixa não são conferidos aqui. Bandeira de cartão que caiu aqui por engano: acrescentar o nome dela num grupo do cadastro (cadastro/geral/conciliacao_cartoes.json).",
        );
        ui.add_space(4.0);
        tabela(
            ui,
            "fora da conferência dos cartões",
            &[
                ("Bandeira / conta do relatório", 300.0, false),
                ("Motivo", 360.0, false),
                ("Linhas", 70.0, true),
                ("Bruto", 120.0, true),
                ("Líquido", 120.0, true),
            ],
            &tab,
            None,
            altura - 40.0,
        );
    }

    fn contas(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res().cloned().unwrap();
        if res.contas.is_empty() {
            let t = if self.leitura.as_ref().is_some_and(|l| l.razoes.is_empty()) {
                "Sem razão na pasta do mês: exporte do Domínio o razão das contas de cartão a receber (com \"razão\" no nome do arquivo) para ver os saldos parados."
            } else {
                "Nenhuma conta de cartão no razão (pelo código do cadastro ou pelo nome)."
            };
            aviso(ui, t, Tom::Neutro);
            return;
        }
        let linhas: Vec<[String; 7]> = res.contas.iter().map(linha_conta).collect();
        let tab: Vec<(Color32, bool, &[String])> = res
            .contas
            .iter()
            .zip(&linhas)
            .map(|(c, l)| (c.nivel.map_or(tema().apagado, cor), false, l.as_slice()))
            .collect();
        tabela(
            ui,
            "contas de cartão no razão",
            &[
                ("Conta", 80.0, false),
                ("Nome", 300.0, false),
                ("Saldo anterior", 125.0, true),
                ("Débitos", 120.0, true),
                ("Créditos", 120.0, true),
                ("Saldo final", 125.0, true),
                ("Situação", 160.0, false),
            ],
            &tab,
            None,
            altura,
        );
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(texto) = self.aviso.clone() {
            if modal(
                ctx,
                "aviso dos cartões",
                "Vendas em cartão × banco",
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

impl Automacao for ConciliacaoCartoes {
    fn ui(&mut self, ui: &mut Ui) {
        if self.pendente {
            self.carregar(ui.ctx());
        }
        if let Some(r) = self.lendo.as_ref().and_then(|t| t.terminou()) {
            self.lendo = None;
            match r {
                Ok(l) => self.lido(l),
                Err(e) => self.escrever(&format!("ERRO: {e}")),
            }
        }
        self.topo(ui);
        ui.add_space(16.0);
        self.entrada_ui(ui);
        ui.add_space(16.0);
        self.abas_ui(ui);
        ui.add_space(10.0);
        let alto = (ui.available_height() - 30.0).max(160.0);
        match self.aba {
            Aba::Apontamentos => self.apontamentos(ui, alto),
            Aba::Bandeiras => self.bandeiras(ui, alto),
            Aba::Dias => self.dias(ui, alto),
            Aba::Fora => self.fora(ui, alto),
            Aba::Contas => self.contas(ui, alto),
            Aba::Registro => secao(
                ui,
                "Registro",
                "",
                |_| {},
                |ui| registro(ui, "registro dos cartões", &self.registro, alto - 70.0),
            ),
        }
        self.janelas(ui.ctx());
    }
}

#[cfg(windows)]
fn escolher(pasta: &str) -> Option<Vec<String>> {
    let mut d = rfd::FileDialog::new()
        .set_title("Relatório de vendas / recebimentos em cartão (Excel ou CSV)")
        .add_filter("Excel ou CSV", &["xls", "xlsx", "csv"])
        .add_filter("Todos", &["*"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_files()
        .map(|ps| ps.iter().map(|p| p.display().to_string()).collect())
}

#[cfg(not(windows))]
fn escolher(_pasta: &str) -> Option<Vec<String>> {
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
