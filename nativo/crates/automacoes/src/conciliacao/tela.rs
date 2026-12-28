//! Tela da Conciliação Bancária, numa aba da Central nativa, como a do `.py`: extrato (OFX ou Excel) e razão do
//! banco (Excel), conta do razão, banco do cadastro com "Abrir extrato do mês"; a tabela dos dias (vermelho =
//! divergência nova, laranja = vem de antes) e, ao clicar num dia, os lançamentos dos dois lados (vermelho = sem
//! par, azul = várias NFs pagas juntas). "Exportar CSV" grava o mesmo CSV da versão Python. O extrato e o razão
//! são lidos em segundo plano (o razão `.xls` grande e a pasta do mês cheia não travam a tela).
//!
//! Empresa com bancos no cadastro abre na aba "Todas as contas" (`em_lote`): a conciliação em lote, só do Rust.

use super::{
    comparar, competencia_padrao, config_da_empresa, conta_do_banco, detalhe_dia, extrato_do_mes,
    gravar_csv, info_extrato, info_razao, ler_extrato, ler_razao, linhas_csv, linhas_dias, resumo,
    Cor, Extrato, Linha, LinhaLado, PorDia, Razao,
};
use crate::comum::comp_valida;
use crate::comum::tela::{
    abas, cabecalho, campo, campo_rotulado, combo, divisor, entrada, modal, nota, rotulo,
    selo_lendo, tabela, LinhaTabela, SegundoPlano,
};
use crate::Automacao;
use eframe::egui::{self, vec2, Align, Color32, Layout, RichText, Ui};
use serde_json::Value;
use std::path::{Path, PathBuf};
use visual::{fonte, tema, Botao, Estilo};

mod conciliar;
mod em_lote;
mod lado_a_lado;

/// "Todas as contas" (a conciliação em lote) ou "Uma conta" (a tela da versão Python).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aba {
    Lote,
    Uma,
}

/// Na aba "Uma conta": o saldo dia a dia (a tela da versão Python) ou a conciliação lançamento a lançamento
/// (a tela da Conciliação Bancária do Domínio, `conciliar`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Vista {
    Dias,
    Conciliar,
}

fn cor(c: Cor) -> Color32 {
    match c {
        Cor::Erro => tema().vermelho_tinta,
        Cor::Arrasta => tema().ambar_tinta,
        Cor::Ok => tema().positivo,
        Cor::Par => tema().inativo,
        Cor::Grupo => tema().info_tinta,
    }
}

/// O que a leitura em segundo plano devolve (o extrato ou o razão, já lido; o erro com o título da mensagem).
enum Lido {
    Extrato {
        ps: Vec<String>,
        /// "Abrir extrato do mês": a pasta do mês (onde costuma estar o razão) e escolher a conta do banco
        pasta_do_mes: Option<String>,
        r: Result<Extrato, (String, String)>,
    },
    Razao {
        p: String,
        r: Result<Razao, String>,
    },
    /// "Conciliar todas" (aba "Todas as contas")
    Lote {
        comp: String,
        bancos: Vec<super::lote::Banco>,
        razao: Option<Razao>,
        usados: Vec<String>,
        notas: Vec<String>,
    },
}

pub struct Conciliacao {
    pasta: String,
    cfg: Value,
    ofx: Option<Extrato>,
    razao: Option<Razao>,
    /// caminhos digitados (fora do Windows não há a janela de escolher arquivo)
    texto_ext: String,
    texto_raz: String,
    rotulo_ext: String,
    rotulo_raz: String,
    info_ext: String,
    info_raz: String,
    nomes_contas: Vec<String>,
    conta: usize,
    banco: usize,
    comp: String,
    so_mudou: bool,
    linhas: Vec<Linha>,
    ext_dia: PorDia,
    raz_dia: PorDia,
    resumo: String,
    dias: Vec<(usize, Cor, [String; 9])>,
    escolhido: Option<usize>,
    detalhe: (String, Vec<LinhaLado>, Vec<LinhaLado>),
    aviso: Option<(String, String)>,
    /// empresa aberta pela Central (o subtítulo)
    empresa: String,
    /// leitura do extrato ou do razão em segundo plano (o razão grande e a pasta do mês não travam a tela)
    lendo: Option<SegundoPlano<Lido>>,
    /// pasta da automação (o histórico da conciliação em lote)
    base: PathBuf,
    aba: Aba,
    lote: em_lote::Lote,
    vista: Vista,
    conc: conciliar::Conciliar,
}

impl Conciliacao {
    /// `base` = pasta da automação; `pedida` = empresa da Central (os bancos dela vêm do cadastro).
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let mut cfg = serde_json::json!({"pasta": "", "bancos": [], "historicos_conhecidos": []});
        let mut aviso = None;
        if let Some(p) = pedida {
            match config_da_empresa(base, p) {
                Ok(Some(c)) => cfg = c,
                Ok(None) => {}
                Err(e) => {
                    aviso = Some((
                        "Cadastro".to_string(),
                        format!("Erro no cadastro/ (escolha os arquivos à mão):\n{e}"),
                    ))
                }
            }
        }
        let pasta = dirs_home();
        let aba = if cfg["bancos"].as_array().is_some_and(|b| !b.is_empty()) {
            Aba::Lote
        } else {
            Aba::Uma
        };
        Self {
            pasta,
            cfg,
            ofx: None,
            razao: None,
            texto_ext: String::new(),
            texto_raz: String::new(),
            rotulo_ext: String::new(),
            rotulo_raz: String::new(),
            info_ext: String::new(),
            info_raz: String::new(),
            nomes_contas: Vec::new(),
            conta: 0,
            banco: 0,
            comp: competencia_padrao(chrono::Local::now().date_naive()),
            so_mudou: false,
            linhas: Vec::new(),
            ext_dia: PorDia::new(),
            raz_dia: PorDia::new(),
            resumo: String::new(),
            dias: Vec::new(),
            escolhido: None,
            detalhe: (
                "Clique num dia para ver os lançamentos (vermelho = sem par do outro lado; azul = várias NFs pagas juntas).".into(),
                Vec::new(),
                Vec::new(),
            ),
            aviso,
            empresa: pedida.unwrap_or_default().to_string(),
            lendo: None,
            base: base.to_path_buf(),
            aba,
            lote: em_lote::Lote::default(),
            vista: Vista::Dias,
            conc: conciliar::Conciliar::default(),
        }
    }

    fn bancos(&self) -> Vec<Value> {
        self.cfg["bancos"].as_array().cloned().unwrap_or_default()
    }

    fn conhecidos(&self) -> Vec<Value> {
        self.cfg["historicos_conhecidos"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn avisar(&mut self, titulo: &str, texto: impl Into<String>) {
        self.aviso = Some((titulo.into(), texto.into()));
    }

    fn abrir_extrato_do_mes(&mut self, ctx: &egui::Context) {
        let bancos = self.bancos();
        let Some(b) = bancos.get(self.banco) else {
            return;
        };
        let comp = self.comp.trim().to_string();
        if !comp_valida(&comp) {
            self.avisar("Competência", "Use MM/AAAA (ex.: 09/2026).");
            return;
        }
        let pasta = nucleo::py::texto_ou_vazio(self.cfg.get("pasta"));
        let padrao = nucleo::py::texto_ou_vazio(b.get("arquivo"));
        // procurar na pasta do mês e ler o extrato, os dois fora da tela
        self.ler(ctx, "Procurando o extrato do mês...", move || {
            match extrato_do_mes(&pasta, &comp, &padrao) {
                Ok(p) => {
                    // o razão costuma estar no mês
                    let mes = crate::caminho::juntar(
                        &pasta,
                        &[&comp[3..], &format!("{}-{}", &comp[..2], &comp[3..])],
                    );
                    let ps = vec![p];
                    let r = ler_extrato(&ps)
                        .map_err(|e| ("Erro".into(), format!("Não consegui ler o extrato:\n{e}")));
                    Lido::Extrato {
                        ps,
                        pasta_do_mes: Some(mes),
                        r,
                    }
                }
                Err(e) => Lido::Extrato {
                    ps: Vec::new(),
                    pasta_do_mes: None,
                    r: Err(("Extrato".into(), e.0)),
                },
            }
        });
    }

    /// Começa uma leitura em segundo plano (uma de cada vez: os botões ficam desligados enquanto isso).
    fn ler(
        &mut self,
        ctx: &egui::Context,
        o_que: &str,
        tarefa: impl FnOnce() -> Lido + Send + 'static,
    ) {
        if self.lendo.is_none() {
            self.lendo = Some(SegundoPlano::iniciar(ctx, o_que, tarefa));
        }
    }

    /// A leitura terminou: mostra o extrato ou o razão e compara.
    fn receber(&mut self) {
        let Some(fim) = self.lendo.as_ref().and_then(SegundoPlano::terminou) else {
            return;
        };
        self.lendo = None;
        match fim {
            Err(e) => self.avisar("Erro", e),
            Ok(Lido::Extrato {
                ps,
                pasta_do_mes,
                r,
            }) => match r {
                Err((titulo, texto)) => self.avisar(&titulo, texto),
                Ok(o) => {
                    let do_mes = pasta_do_mes.is_some();
                    if let Some(p) = pasta_do_mes {
                        self.pasta = p;
                    }
                    self.extrato_lido(ps, o);
                    if do_mes {
                        self.selecionar_conta_do_banco();
                    }
                }
            },
            Ok(Lido::Razao { p, r }) => self.razao_lido(p, r),
            Ok(Lido::Lote {
                comp,
                bancos,
                razao,
                usados,
                notas,
            }) => self.lote_lido(comp, bancos, razao, usados, notas),
        }
    }

    fn selecionar_conta_do_banco(&mut self) {
        let bancos = self.bancos();
        if let (Some(b), Some(r)) = (bancos.get(self.banco), &self.razao) {
            if let Some(i) = conta_do_banco(&r.contas, b) {
                self.conta = i;
            }
        }
    }

    fn carregar_extrato(&mut self, ctx: &egui::Context, ps: Vec<String>) {
        self.ler(ctx, "Lendo o extrato...", move || {
            let r = ler_extrato(&ps)
                .map_err(|e| ("Erro".into(), format!("Não consegui ler o extrato:\n{e}")));
            Lido::Extrato {
                ps,
                pasta_do_mes: None,
                r,
            }
        });
    }

    fn extrato_lido(&mut self, ps: Vec<String>, o: Extrato) {
        let (arquivo, info, aviso) = info_extrato(&o, &ps, &self.pasta);
        self.rotulo_ext = arquivo;
        self.info_ext = info;
        self.texto_ext = ps.join("; ");
        self.ofx = Some(o);
        if let Some(a) = aviso {
            self.avisar("OFX", a);
        }
        self.comparar(false);
    }

    /// O razão do Domínio (o `.xls` grande pode precisar do Excel para abrir: segundos, fora da tela).
    fn carregar_razao(&mut self, ctx: &egui::Context, p: String) {
        self.ler(ctx, "Lendo o razão...", move || {
            let r = ler_razao(&p).map_err(|e| e.to_string());
            Lido::Razao { p, r }
        });
    }

    fn razao_lido(&mut self, p: String, r: Result<Razao, String>) {
        match r {
            Ok(r) if r.contas.is_empty() => {
                self.avisar("Razão", "Nenhum lançamento encontrado no razão.")
            }
            Ok(r) => {
                let (nomes, info) = info_razao(&r);
                self.rotulo_raz = p.clone();
                self.texto_raz = p;
                self.nomes_contas = nomes;
                self.info_raz = info;
                self.conta = 0;
                self.razao = Some(r);
                self.selecionar_conta_do_banco();
                self.comparar(false);
            }
            Err(e) => self.avisar("Erro", format!("Não consegui ler o razão:\n{e}")),
        }
    }

    fn comparar(&mut self, avisar: bool) {
        let (Some(o), Some(r)) = (&self.ofx, &self.razao) else {
            if avisar {
                self.avisar("Comparar", "Escolha o OFX e o razão.");
            }
            return;
        };
        let conta = &r.contas[self.conta.min(r.contas.len() - 1)];
        let (linhas, e, rz) = comparar(o, conta);
        self.resumo = resumo(&linhas);
        self.linhas = linhas;
        self.ext_dia = e;
        self.raz_dia = rz;
        self.mostrar_dias();
        // seleciona sozinha o 1º dia divergente
        self.escolhido = self.linhas.iter().position(|l| l.mudou);
        self.mostrar_dia();
        // a conciliação lançamento a lançamento segue o extrato, o razão e a conta escolhidos
        self.listar(false);
    }

    fn mostrar_dias(&mut self) {
        self.dias = linhas_dias(&self.linhas, self.so_mudou);
    }

    fn mostrar_dia(&mut self) {
        if let Some(i) = self.escolhido.filter(|i| *i < self.linhas.len()) {
            self.detalhe = detalhe_dia(
                &self.linhas[i],
                &self.ext_dia,
                &self.raz_dia,
                &self.conhecidos(),
            );
        } else {
            self.detalhe.1.clear();
            self.detalhe.2.clear();
        }
    }

    fn exportar(&mut self) {
        if self.linhas.is_empty() {
            self.avisar("Exportar", "Compare primeiro.");
            return;
        }
        let (Some(o), Some(r)) = (&self.ofx, &self.razao) else {
            return;
        };
        let Some(p) = salvar_como(&self.pasta, &format!("Conciliacao {}.csv", o.conta)) else {
            return;
        };
        let nome = &r.contas[self.conta.min(r.contas.len() - 1)].nome;
        let linhas = linhas_csv(
            &self.rotulo_ext,
            &self.rotulo_raz,
            nome,
            &self.linhas,
            &self.ext_dia,
            &self.raz_dia,
            &self.conhecidos(),
        );
        match gravar_csv(&p, &linhas) {
            Ok(()) => self.avisar("Exportar", format!("Exportado:\n{p}")),
            Err(e) => self.avisar("Exportar", e.0),
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let sub = if self.empresa.is_empty() {
            "Saldo diário".to_string()
        } else {
            format!("{} · saldo diário", self.empresa)
        };
        let (mut comparar, mut exportar) = (false, false);
        let lendo = self.lendo.as_ref().map(|t| t.o_que.clone());
        let livre = lendo.is_none();
        cabecalho(ui, "Conciliação Bancária", &sub, |ui| {
            comparar = ui
                .add(Botao::new("Comparar").estilo(Estilo::Primario).ativo(livre))
                .clicked();
            exportar = ui.add(Botao::new("Exportar CSV").ativo(livre)).clicked();
            if let Some(t) = &lendo {
                selo_lendo(ui, t);
            }
        });
        if comparar {
            self.comparar(true);
        }
        if exportar {
            self.exportar();
        }
    }

    /// Cartão de entrada: extrato e razão lado a lado; embaixo a conta do razão, o banco do cadastro e a
    /// competência com "Abrir extrato do mês".
    fn arquivos(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // desligado enquanto lê: a tela continua respondendo, mas uma leitura de cada vez
        ui.add_enabled_ui(self.lendo.is_none(), |ui| self.campos(ui, &ctx));
    }

    fn campos(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        entrada(ui, |ui| {
            ui.columns(2, |cols| {
                campo_rotulado(&mut cols[0], "Extrato (OFX ou Excel)", |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let w = (ui.available_width() - 110.0).max(160.0);
                        let r = campo(ui, &mut self.texto_ext, w, false);
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let ps: Vec<String> = self
                                .texto_ext
                                .split(';')
                                .map(|p| p.trim().to_string())
                                .filter(|p| !p.is_empty())
                                .collect();
                            if !ps.is_empty() {
                                self.carregar_extrato(ctx, ps);
                            }
                        }
                        if cfg!(windows) && ui.add(Botao::new("Escolher...")).clicked() {
                            if let Some(ps) = escolher_extrato(&self.pasta) {
                                if let Some(pai) = Path::new(&ps[0]).parent() {
                                    self.pasta = pai.display().to_string();
                                }
                                self.carregar_extrato(ctx, ps);
                            }
                        }
                    });
                    if !self.info_ext.is_empty() {
                        nota(ui, &self.info_ext);
                    }
                });
                campo_rotulado(&mut cols[1], "Razão do banco (Excel)", |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let w = (ui.available_width() - 110.0).max(160.0);
                        let r = campo(ui, &mut self.texto_raz, w, false);
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let p = self.texto_raz.trim().to_string();
                            if !p.is_empty() {
                                self.carregar_razao(ctx, p);
                            }
                        }
                        if cfg!(windows) && ui.add(Botao::new("Escolher...")).clicked() {
                            if let Some(p) = escolher_razao(&self.pasta) {
                                if let Some(pai) = Path::new(&p).parent() {
                                    self.pasta = pai.display().to_string();
                                }
                                self.carregar_razao(ctx, p);
                            }
                        }
                    });
                    if !self.info_raz.is_empty() {
                        nota(ui, &self.info_raz);
                    }
                });
            });
            divisor(ui);
            // a conta divide a linha com o banco e a competência; na janela pequena eles descem
            let larga = ui.available_width() > 960.0;
            let direcao = if larga {
                Layout::left_to_right(Align::Min)
            } else {
                Layout::top_down(Align::Min)
            };
            ui.with_layout(direcao, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(24.0, 12.0);
                campo_rotulado(ui, "Conta do razão", |ui| {
                    let antes = self.conta;
                    let atual = self
                        .nomes_contas
                        .get(self.conta)
                        .cloned()
                        .unwrap_or_default();
                    combo(ui, "conta do razão", &atual, 380.0, |ui| {
                        for (i, n) in self.nomes_contas.iter().enumerate() {
                            ui.selectable_value(&mut self.conta, i, n);
                        }
                    });
                    if self.conta != antes {
                        self.comparar(false);
                    }
                });
                let bancos = self.bancos();
                if !bancos.is_empty() {
                    campo_rotulado(ui, "Banco do cadastro", |ui| {
                        let nome = |b: &Value| {
                            let t = |k: &str| nucleo::py::texto_ou_vazio(b.get(k));
                            let mut n = format!("{} {}", t("banco"), t("conta"));
                            if nucleo::py::verdadeiro(b.get("contabil")) {
                                n += &format!("  (conta {})", t("contabil"));
                            }
                            n
                        };
                        let atual = bancos.get(self.banco).map(nome).unwrap_or_default();
                        combo(ui, "banco do cadastro", &atual, 280.0, |ui| {
                            for (i, b) in bancos.iter().enumerate() {
                                ui.selectable_value(&mut self.banco, i, nome(b));
                            }
                        });
                    });
                    campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let r = campo(ui, &mut self.comp, 90.0, false);
                            let enter =
                                r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.add(Botao::new("Abrir extrato do mês")).clicked() || enter {
                                self.abrir_extrato_do_mes(ctx);
                            }
                        });
                    });
                }
            });
        });
    }

    fn filtro(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui
                .checkbox(
                    &mut self.so_mudou,
                    RichText::new("Só dias em que a diferença mudou").font(fonte("corpo")),
                )
                .changed()
            {
                self.mostrar_dias();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(&self.resumo)
                        .font(fonte("corpo_m"))
                        .color(tema().tinta),
                );
            });
        });
    }
}

impl Automacao for Conciliacao {
    fn ui(&mut self, ui: &mut Ui) {
        self.receber();
        if self.aba == Aba::Lote && self.tem_lote() {
            self.ui_lote(ui);
            self.mostrar_aviso(ui);
            return;
        }
        if self.vista == Vista::Conciliar && self.conciliando() {
            self.ui_conciliando(ui);
            self.mostrar_aviso(ui);
            return;
        }
        self.topo(ui);
        ui.add_space(16.0);
        self.abas_topo(ui);
        self.arquivos(ui);
        ui.add_space(12.0);
        abas(
            ui,
            &[
                (Vista::Dias, "Saldo dia a dia".to_string()),
                (Vista::Conciliar, "Conciliar lançamentos".to_string()),
            ],
            &mut self.vista,
        );
        ui.add_space(10.0);
        if self.vista == Vista::Conciliar {
            self.ui_conciliar(ui);
            self.mostrar_aviso(ui);
            return;
        }
        self.filtro(ui);
        ui.add_space(8.0);
        let livre = ui.available_height();
        let alto_dias = ((livre - 130.0) * 0.55).max(120.0);
        let alto_lados = ((livre - 130.0) * 0.45 - 40.0).max(100.0);
        let linhas: Vec<LinhaTabela> = self
            .dias
            .iter()
            .map(|(_, c, v)| (cor(*c), false, v.as_slice()))
            .collect();
        let marcada = self
            .escolhido
            .and_then(|e| self.dias.iter().position(|(i, _, _)| *i == e));
        let clicada = tabela(
            ui,
            "dias da conciliação",
            &[
                ("Data", 90.0, false),
                ("Saldo extrato", 110.0, true),
                ("Saldo razão", 110.0, true),
                ("Diferença (razão - extrato)", 150.0, true),
                ("Mov. extrato", 110.0, true),
                ("Mov. razão", 110.0, true),
                ("Qtd ext/raz", 75.0, true),
                ("Sem par", 60.0, true),
                ("Situação", 330.0, false),
            ],
            &linhas,
            marcada,
            alto_dias,
        );
        if let Some((k, _)) = clicada {
            self.escolhido = Some(self.dias[k].0);
            self.mostrar_dia();
        }
        ui.add_space(10.0);
        nota(ui, &self.detalhe.0);
        ui.add_space(6.0);
        let metade = (ui.available_width() - 12.0) / 2.0;
        let colunas = [
            ("Valor", 90.0, true),
            ("Doc.", 75.0, false),
            ("Histórico", 300.0, false),
            ("Mesmo valor do outro lado em", 140.0, false),
        ];
        ui.horizontal_top(|ui| {
            for (titulo, lado, id) in [
                ("Extrato do banco", &self.detalhe.1, "extrato do dia"),
                ("Razão (Domínio)", &self.detalhe.2, "razão do dia"),
            ] {
                ui.allocate_ui(vec2(metade, alto_lados + 40.0), |ui| {
                    ui.vertical(|ui| {
                        rotulo(ui, titulo);
                        let linhas: Vec<LinhaTabela> = lado
                            .iter()
                            .map(|(c, v)| (cor(*c), false, v.as_slice()))
                            .collect();
                        tabela(ui, id, &colunas, &linhas, None, alto_lados);
                    });
                });
            }
        });
        self.mostrar_aviso(ui);
    }
}

impl Conciliacao {
    fn mostrar_aviso(&mut self, ui: &mut Ui) {
        if let Some((titulo, texto)) = self.aviso.clone() {
            if modal(ui.ctx(), "aviso da conciliação", &titulo, &texto, &["OK"]).is_some() {
                self.aviso = None;
            }
        }
    }
}

fn dirs_home() -> String {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default()
}

#[cfg(windows)]
fn escolher_extrato(pasta: &str) -> Option<Vec<String>> {
    let mut d = rfd::FileDialog::new()
        .set_title("Extrato: um ou mais OFX (ex.: um por dia) ou o Excel do Sicoob (traz o saldo de cada dia)")
        .add_filter("Extrato", &["ofx", "xls", "xlsx"])
        .add_filter("OFX", &["ofx"])
        .add_filter("Excel", &["xls", "xlsx"])
        .add_filter("Todos", &["*"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_files()
        .map(|ps| ps.into_iter().map(|p| p.display().to_string()).collect())
}

#[cfg(windows)]
fn escolher_razao(pasta: &str) -> Option<String> {
    let mut d = rfd::FileDialog::new()
        .set_title("Razão do banco exportado do Domínio em Excel")
        .add_filter("Excel", &["xls", "xlsx"])
        .add_filter("Todos", &["*"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_file().map(|p| p.display().to_string())
}

/// Um ou mais razões (a conciliação em lote junta as contas de todos).
#[cfg(windows)]
fn escolher_razoes(pasta: &str) -> Option<Vec<String>> {
    let mut d = rfd::FileDialog::new()
        .set_title("Razão dos bancos exportado do Domínio em Excel (um ou mais)")
        .add_filter("Excel", &["xls", "xlsx"])
        .add_filter("Todos", &["*"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_files()
        .map(|ps| ps.into_iter().map(|p| p.display().to_string()).collect())
}

#[cfg(not(windows))]
fn escolher_razoes(_pasta: &str) -> Option<Vec<String>> {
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
fn escolher_extrato(_pasta: &str) -> Option<Vec<String>> {
    None
}

#[cfg(not(windows))]
fn escolher_razao(_pasta: &str) -> Option<String> {
    None
}

/// Fora do Windows (testes no container): grava na pasta atual de trabalho.
#[cfg(not(windows))]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    Some(crate::caminho::juntar(pasta, &[nome]))
}
