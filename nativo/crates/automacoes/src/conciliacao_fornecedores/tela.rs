//! Tela da Conciliação de Fornecedores, numa aba da Central nativa: empresa (a aberta pela Central), competência
//! e o razão de fornecedores do mês (achado na pasta do mês ou "Escolher..."). Abas:
//! - Apontamentos: o que conferir, com a sugestão de lançamento e os lançamentos do fornecedor embaixo;
//! - Contas: cada conta do razão com o papel, os saldos e quantos apontamentos;
//! - Em aberto: notas e adiantamentos sem baixa, do mais antigo;
//! - Contas da empresa: as contas de adiantamento, juros, sem NF e as ignoradas (gravadas no cadastro);
//! - Registro.
//!
//! Ler o razão grava o histórico da competência (o "feito" do Mês). "Exportar CSV" grava os apontamentos e as
//! contas para mandar ou arquivar.

use super::*;
use crate::comum::tela::{
    abas, aviso, cabecalho, campo, campo_rotulado, divisor, entrada, linha_arquivo, modal, nota,
    registro, rotulo, secao, selo_tom, tabela, Tom,
};
use crate::Automacao;
use eframe::egui::{self, vec2, Align, Color32, Key, Layout, RichText, Ui};
use visual::{fonte, tema, Botao, Estilo};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aba {
    Apontamentos,
    Contas,
    EmAberto,
    Cadastro,
    Registro,
}

/// Papéis editáveis na aba "Contas da empresa": (chave no cadastro, rótulo, explicação).
const PAPEIS: [(&str, &str, &str); 4] = [
    (
        "adiantamento",
        "Adiantamento a fornecedores",
        "pagamento antes da NF (depois D fornecedor / C esta conta no mês da NF)",
    ),
    (
        "juros",
        "Juros / diferença paga a mais",
        "pequeno pagamento a mais",
    ),
    (
        "sem_nf",
        "Pagamento sem NF",
        "fundo fixo e a conta de pagamentos sem nota",
    ),
    (
        "ignorar",
        "Fora da conferência",
        "contas do razão que não são de fornecedor",
    ),
];

pub struct ConciliacaoFornecedores {
    arq_hist: PathBuf,
    base: PathBuf,
    pedida: String,
    cfg: Option<Config>,
    comp: String,
    escolhido: Option<String>,
    arquivo: Option<String>,
    res: Option<Resultado>,
    hist: Value,
    aba: Aba,
    com_info: bool,
    marcada: Option<usize>,
    grupo: Option<usize>,
    campos: [String; 4],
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

impl ConciliacaoFornecedores {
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
            escolhido: None,
            arquivo: None,
            res: None,
            hist,
            aba: Aba::Apontamentos,
            com_info: true,
            marcada: None,
            grupo: None,
            campos: Default::default(),
            registro: String::new(),
            aviso,
        };
        t.ler_cadastro();
        t.carregar();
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
                let p = &c.papeis;
                self.campos =
                    [&p.adiantamento, &p.juros, &p.sem_nf, &p.ignorar].map(|l| l.join(", "));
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

    /// Acha (ou usa o escolhido) e lê o razão, confere e grava o histórico da competência.
    fn carregar(&mut self) {
        self.res = None;
        self.arquivo = None;
        self.marcada = None;
        self.grupo = None;
        let Some(cfg) = self.cfg.clone() else { return };
        let comp = self.comp.trim().to_string();
        if !self.comp_ok() {
            self.escrever(&format!(
                "ERRO: competência inválida: {comp} (use MM/AAAA)."
            ));
            return;
        }
        self.escrever(&format!("\n== {} · {comp}", cfg.empresa));
        let Some(arq) = self.escolhido.clone().or_else(|| achar_razao(&cfg, &comp)) else {
            self.escrever(&format!(
                "Razão de fornecedores não encontrado em {} ({}). Use Escolher...",
                pasta_do_mes(&cfg, &comp),
                cfg.arquivo.join(", ")
            ));
            return;
        };
        self.arquivo = Some(arq.clone());
        let razao = match crate::conciliacao::ler_razao(&arq) {
            Ok(r) => r,
            Err(e) => {
                self.escrever(&format!("ERRO: {}: {e}", caminho::nome(&arq)));
                return;
            }
        };
        let (_, info) = crate::conciliacao::info_razao(&razao);
        self.escrever(&format!("{}: {info}", caminho::nome(&arq)));
        match analisar(&razao, &cfg, &comp) {
            Ok(res) => {
                for a in res.avisos.clone() {
                    self.escrever(&format!("Aviso: {a}"));
                }
                self.escrever(&resumo(&res));
                let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
                let reg = registro_historico(&res, &arq, &agora);
                if let Some(h) = self.hist.as_object_mut() {
                    let e = h.entry(cfg.empresa.clone()).or_insert_with(|| json!({}));
                    if !e.is_object() {
                        *e = json!({});
                    }
                    e.as_object_mut().unwrap().insert(comp.clone(), reg);
                }
                if let Err(e) = gravar_historico(&self.arq_hist, &self.hist) {
                    self.escrever(&format!("ERRO ao gravar o histórico: {e}"));
                }
                self.res = Some(res);
            }
            Err(e) => self.escrever(&format!("ERRO: {e}")),
        }
    }

    fn salvar_contas(&mut self) {
        let Some(cfg) = self.cfg.clone() else { return };
        for (k, (papel, _, _)) in PAPEIS.iter().enumerate() {
            if let Err(e) = gravar_papel(&cfg.arq_empresa, papel, &ler_lista(&self.campos[k])) {
                self.aviso = Some(format!("Não consegui gravar o cadastro:\n{e}"));
                return;
            }
        }
        self.escrever(&format!(
            "Contas gravadas em {}.",
            caminho::normal(&cfg.arq_empresa.display().to_string())
        ));
        self.ler_cadastro();
        self.carregar();
    }

    fn exportar(&mut self) {
        let (Some(cfg), Some(res)) = (&self.cfg, &self.res) else {
            return;
        };
        let comp = self.comp.trim();
        let nome = format!("Conciliacao fornecedores {}.csv", comp.replace('/', "-"));
        let Some(p) = salvar_como(&pasta_do_mes(cfg, comp), &nome) else {
            return;
        };
        let linhas = linhas_csv(res, &cfg.empresa, comp);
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
            format!("{nome} · razão das contas de fornecedores e do adiantamento")
        };
        let (mut exportar, mut recarregar) = (false, false);
        cabecalho(ui, "Conciliação de Fornecedores", &sub, |ui| {
            exportar = ui
                .add(
                    Botao::new("Exportar CSV")
                        .estilo(Estilo::Primario)
                        .ativo(self.res.is_some()),
                )
                .clicked();
            recarregar = ui.add(Botao::new("Recarregar")).clicked();
        });
        if exportar {
            self.exportar();
        }
        if recarregar {
            self.ler_cadastro();
            self.carregar();
        }
    }

    /// Cartão de entrada: competência e o razão do mês.
    fn entrada_ui(&mut self, ui: &mut Ui) {
        entrada(ui, |ui| {
            campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                let r = campo(ui, &mut self.comp, 90.0, false);
                if r.lost_focus() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                    self.escolhido = None;
                    self.carregar();
                }
            });
            if self.cfg.is_none() {
                return;
            }
            divisor(ui);
            let a = self.arquivo.as_ref().map(|p| caminho::nome(p));
            let mut escolheu = None;
            let pasta = match (&self.cfg, self.comp_ok()) {
                (Some(c), true) => pasta_do_mes(c, self.comp.trim()),
                _ => String::new(),
            };
            linha_arquivo(
                ui,
                "Razão de fornecedores",
                170.0,
                a.as_deref(),
                "encontrado",
                "não encontrado",
                Tom::Erro,
                |ui| {
                    if ui.add(Botao::new("Escolher...")).clicked() {
                        escolheu = escolher(&pasta);
                    }
                },
            );
            if let Some(p) = escolheu {
                self.escolhido = Some(p);
                self.carregar();
            }
        });
    }

    /// Selos do resumo, à direita das abas.
    fn selos(&self) -> Vec<(String, Tom)> {
        let Some(r) = &self.res else {
            return Vec::new();
        };
        let n = |nv| r.apontamentos.iter().filter(|a| a.nivel == nv).count();
        let (e, a) = (n(Nivel::Erro), n(Nivel::Atencao));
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
        let dev = r
            .grupos
            .iter()
            .filter(|g| g.papel == Papel::Fornecedor && g.saldo() < 0)
            .count();
        if dev > 0 {
            v.push((format!("{dev} com saldo devedor"), Tom::Neutro));
        }
        v
    }

    fn abas_ui(&mut self, ui: &mut Ui) {
        let (n_ap, n_ab) = self.res.as_ref().map_or((0, 0), |r| {
            (
                r.apontamentos
                    .iter()
                    .filter(|a| a.nivel != Nivel::Info)
                    .count(),
                em_aberto(r).len(),
            )
        });
        let itens = [
            (Aba::Apontamentos, format!("Apontamentos ({n_ap})")),
            (Aba::Contas, "Contas".to_string()),
            (Aba::EmAberto, format!("Em aberto ({n_ab})")),
            (Aba::Cadastro, "Contas da empresa".to_string()),
            (Aba::Registro, "Registro".to_string()),
        ];
        ui.horizontal(|ui| {
            if abas(ui, &itens, &mut self.aba) {
                self.marcada = None;
                self.grupo = None;
            }
            if self.aba == Aba::Apontamentos {
                ui.add_space(8.0);
                if ui
                    .checkbox(&mut self.com_info, "Mostrar informações")
                    .changed()
                {
                    self.marcada = None;
                    self.grupo = None;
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
        if self.res.is_none() {
            aviso(ui, "Sem razão lido: veja o Registro.", Tom::Neutro);
            return true;
        }
        false
    }

    fn apontamentos(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res.clone().unwrap();
        let vis: Vec<&Apontamento> = res
            .apontamentos
            .iter()
            .filter(|a| self.com_info || a.nivel != Nivel::Info)
            .collect();
        if vis.is_empty() {
            aviso(ui, "Nenhum apontamento.", Tom::Ok);
            return;
        }
        let linhas: Vec<[String; 7]> = vis.iter().map(|a| linha_apontamento(a)).collect();
        let tab: Vec<(Color32, bool, &[String])> = vis
            .iter()
            .zip(&linhas)
            .map(|(a, l)| (cor(a.nivel), a.nivel == Nivel::Erro, l.as_slice()))
            .collect();
        let alto = if self.grupo.is_some() {
            altura * 0.45
        } else {
            altura
        };
        if let Some((k, _)) = tabela(
            ui,
            "apontamentos dos fornecedores",
            &[
                ("Nível", 70.0, false),
                ("Tipo", 170.0, false),
                ("Fornecedor", 220.0, false),
                ("Conta", 90.0, false),
                ("Data", 85.0, false),
                ("Valor", 100.0, true),
                ("Apontamento", 560.0, false),
            ],
            &tab,
            self.marcada,
            alto,
        ) {
            self.marcada = Some(k);
            self.grupo = Some(vis[k].grupo);
        }
        if let Some(k) = self.marcada.filter(|k| *k < vis.len()) {
            let a = vis[k];
            ui.add_space(6.0);
            ui.label(
                RichText::new(&a.texto)
                    .font(fonte("corpo"))
                    .color(tema().tinta),
            );
            ui.label(
                RichText::new(format!("Sugestão: {}", a.sugestao))
                    .font(fonte("corpo_m"))
                    .color(tema().tinta),
            );
            ui.add_space(6.0);
            self.itens(ui, &res, a.grupo, (altura * 0.55 - 70.0).max(100.0));
        }
    }

    /// Os lançamentos de um fornecedor com o casamento.
    fn itens(&self, ui: &mut Ui, res: &Resultado, gi: usize, altura: f32) {
        let g = &res.grupos[gi];
        rotulo(
            ui,
            &format!("Lançamentos de {} ({})", g.nome, g.contas.join(" / ")),
        );
        let linhas: Vec<[String; 8]> = g.itens.iter().map(|i| linha_item(i, res.fim)).collect();
        let tab: Vec<(Color32, bool, &[String])> = g
            .itens
            .iter()
            .zip(&linhas)
            .map(|(i, l)| {
                let c = if i.aberto == 0 {
                    tema().apagado
                } else if i.divida {
                    tema().tinta
                } else {
                    tema().ambar_tinta
                };
                (c, false, l.as_slice())
            })
            .collect();
        tabela(
            ui,
            "lançamentos do fornecedor",
            &[
                ("Data", 85.0, false),
                ("Conta", 70.0, false),
                ("Tipo", 150.0, false),
                ("NF", 70.0, false),
                ("Histórico", 420.0, false),
                ("Valor", 120.0, true),
                ("Situação", 150.0, false),
                ("Dias", 50.0, true),
            ],
            &tab,
            None,
            altura,
        );
    }

    fn contas(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res.clone().unwrap();
        let linhas: Vec<[String; 8]> = res.contas.iter().map(|r| linha_conta(r, &res)).collect();
        let tab: Vec<(Color32, bool, &[String])> = res
            .contas
            .iter()
            .zip(&linhas)
            .map(|(r, l)| {
                let c = if !l[7].is_empty() {
                    tema().ambar_tinta
                } else if matches!(r.papel, Papel::Ignorada) {
                    tema().apagado
                } else {
                    tema().tinta
                };
                (c, false, l.as_slice())
            })
            .collect();
        let alto = if self.grupo.is_some() {
            altura * 0.45
        } else {
            altura
        };
        if let Some((k, _)) = tabela(
            ui,
            "contas do razão de fornecedores",
            &[
                ("Conta", 80.0, false),
                ("Nome", 300.0, false),
                ("Papel", 100.0, false),
                ("Saldo anterior", 130.0, true),
                ("Débitos", 120.0, true),
                ("Créditos", 120.0, true),
                ("Saldo final", 130.0, true),
                ("Apont.", 60.0, true),
            ],
            &tab,
            self.marcada,
            alto,
        ) {
            self.marcada = Some(k);
            self.grupo = Some(res.contas[k].grupo);
        }
        if let Some(g) = self.grupo {
            ui.add_space(6.0);
            self.itens(ui, &res, g, (altura * 0.55 - 30.0).max(100.0));
        }
    }

    fn em_aberto(&mut self, ui: &mut Ui, altura: f32) {
        if self.sem_resultado(ui) {
            return;
        }
        let res = self.res.clone().unwrap();
        let lista = em_aberto(&res);
        if lista.is_empty() {
            aviso(ui, "Nada em aberto.", Tom::Ok);
            return;
        }
        let linhas: Vec<[String; 8]> = lista
            .iter()
            .map(|&(g, k)| linha_aberto(&res, g, k))
            .collect();
        let tab: Vec<(Color32, bool, &[String])> = lista
            .iter()
            .zip(&linhas)
            .map(|(&(g, k), l)| {
                let i = &res.grupos[g].itens[k];
                let limite = if res.grupos[g].papel == Papel::Adiantamento {
                    self.cfg.as_ref().map_or(60, |c| c.dias_adiantamento)
                } else {
                    self.cfg.as_ref().map_or(90, |c| c.dias_nota_antiga)
                };
                let c = if !i.divida {
                    tema().vermelho_tinta
                } else if (res.fim - i.data).num_days() > limite {
                    tema().ambar_tinta
                } else {
                    tema().tinta
                };
                (c, false, l.as_slice())
            })
            .collect();
        nota(
            ui,
            "Notas e adiantamentos sem baixa (em vermelho, pagamentos que sobraram: saldo devedor).",
        );
        ui.add_space(4.0);
        tabela(
            ui,
            "em aberto dos fornecedores",
            &[
                ("Data", 85.0, false),
                ("Fornecedor", 240.0, false),
                ("Conta", 70.0, false),
                ("Tipo", 150.0, false),
                ("NF", 70.0, false),
                ("Em aberto", 110.0, true),
                ("Dias", 50.0, true),
                ("Histórico", 420.0, false),
            ],
            &tab,
            None,
            altura - 24.0,
        );
    }

    fn cadastro(&mut self, ui: &mut Ui) {
        if self.cfg.is_none() {
            aviso(
                ui,
                "Abra pela Central, numa empresa com a automação ligada.",
                Tom::Neutro,
            );
            return;
        }
        let mut salvar = false;
        secao(
            ui,
            "Contas da empresa",
            "códigos do Domínio, separados por vírgula; ficam no cadastro e valem para os próximos meses",
            |ui| {
                salvar = ui.add(Botao::new("Salvar e conferir de novo")).clicked();
            },
            |ui| {
                ui.add_space(8.0);
                egui::Grid::new("contas da conciliação de fornecedores")
                    .num_columns(3)
                    .spacing(vec2(12.0, 10.0))
                    .show(ui, |ui| {
                        for (k, (_, nome, expl)) in PAPEIS.iter().enumerate() {
                            rotulo(ui, nome);
                            campo(ui, &mut self.campos[k], 180.0, false);
                            ui.label(RichText::new(*expl).font(fonte("legenda")).color(tema().apagado));
                            ui.end_row();
                        }
                    });
            },
        );
        if salvar {
            self.salvar_contas();
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(texto) = self.aviso.clone() {
            if modal(
                ctx,
                "aviso da conciliação de fornecedores",
                "Conciliação de Fornecedores",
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

impl Automacao for ConciliacaoFornecedores {
    fn ui(&mut self, ui: &mut Ui) {
        self.topo(ui);
        ui.add_space(16.0);
        self.entrada_ui(ui);
        ui.add_space(16.0);
        self.abas_ui(ui);
        ui.add_space(10.0);
        let alto = (ui.available_height() - 30.0).max(160.0);
        match self.aba {
            Aba::Apontamentos => self.apontamentos(ui, alto),
            Aba::Contas => self.contas(ui, alto),
            Aba::EmAberto => self.em_aberto(ui, alto),
            Aba::Cadastro => self.cadastro(ui),
            Aba::Registro => secao(
                ui,
                "Registro",
                "",
                |_| {},
                |ui| registro(ui, "registro dos fornecedores", &self.registro, alto - 70.0),
            ),
        }
        self.janelas(ui.ctx());
    }
}

#[cfg(windows)]
fn escolher(pasta: &str) -> Option<String> {
    let mut d = rfd::FileDialog::new()
        .set_title("Razão das contas de fornecedores (Domínio, Excel)")
        .add_filter("Excel", &["xls", "xlsx"])
        .add_filter("Todos", &["*"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_file().map(|p| p.display().to_string())
}

#[cfg(not(windows))]
fn escolher(_pasta: &str) -> Option<String> {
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
