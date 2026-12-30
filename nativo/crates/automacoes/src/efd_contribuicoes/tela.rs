//! Tela da EFD Contribuições, numa aba da Central nativa: empresa (aberta pela Central, só a dela) e competência.
//! "Simular" lê o recibo do mês e mostra valores, notas, avisos e o TXT no registro; "Gerar TXT" simula de novo
//! (os dois leem em segundo plano: a tela não trava com a pasta cheia),
//! pergunta e grava o TXT e o histórico. Embaixo, o histórico de TXT gerados.

use super::{
    apurar, empresas_do_cadastro, empresas_pedidas, gravar, ler_recibo, linhas_historico,
    mes_anterior, pergunta_gerar, texto_simulacao, Apuracao, Erro, HISTORICO,
};
use crate::caminho;
use crate::comum::simulacao::{Historico, Resultado, Simulacao};
use crate::comum::tela::{
    campo, campo_rotulado, entrada, escolha_empresa, modal, sub_empresas, SegundoPlano,
};
use crate::comum::{carregar_historico, com_historico, moeda};
use crate::Automacao;
use eframe::egui::{self, Key, Ui};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct EfdContribuicoes {
    arq_hist: PathBuf,
    opcoes: Vec<Value>,
    escolhida: usize,
    comp: String,
    hist: Value,
    registro: String,
    sim: Simulacao,
    historico: Vec<[String; 5]>,
    /// empresa da tabela do histórico (trocar no combo monta de novo)
    do_historico: Option<usize>,
    aviso: Option<String>,
    /// "Gerar TXT" esperando o Sim
    confirmar: Option<Confirmar>,
    /// leitura em segundo plano; o `bool` = "Gerar TXT" (perguntar e gravar quando terminar)
    lendo: Option<(SegundoPlano<Lido>, bool)>,
}

/// O que a leitura em segundo plano devolve: a empresa e a competência lidas, e o resultado com o texto do registro.
type Lido = (Value, String, Result<(Apuracao, String), Erro>);

/// "Gerar TXT" esperando o Sim: o resultado, a pergunta e a empresa e a competência que foram lidas.
struct Confirmar {
    r: Apuracao,
    pergunta: String,
    emp: Value,
    comp: String,
}

/// De que dados é a simulação: mudar um deles pede outra.
fn dados(emp: &Value, comp: &str) -> String {
    format!("{} {comp}", nucleo::py::texto_ou_vazio(emp.get("nome")))
}

/// O que a tela mostra da simulação.
fn resultado(r: &Apuracao) -> Resultado {
    let arquivos = vec![(
        "Recibo da EFD".to_string(),
        caminho::nome(&r.arquivo).to_string(),
    )];
    let resumo = vec![
        (
            "PIS a recolher".to_string(),
            moeda(r.recibo.valor("pis_recolher")),
        ),
        (
            "COFINS a recolher".to_string(),
            moeda(r.recibo.valor("cofins_recolher")),
        ),
    ];
    Resultado {
        avisos: r.avisos.clone(),
        arquivos,
        resumo,
        ..Resultado::novo(
            r.linhas
                .iter()
                .map(|l| l.iter().map(String::as_str).collect()),
        )
    }
}

impl EfdContribuicoes {
    /// `base` = pasta da automação (onde fica o `efd_historico.json`); `pedida` = empresa da Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let (mut opcoes, mut aviso) = empresas_do_cadastro(base);
        if let (Some(p), false) = (pedida, opcoes.is_empty()) {
            let nomes: Vec<String> = opcoes
                .iter()
                .map(|e| nucleo::py::texto_ou_vazio(e.get("nome")))
                .collect();
            let da_empresa = empresas_pedidas(&nomes, p);
            if da_empresa.is_empty() {
                aviso = Some(format!(
                    "A empresa \"{p}\" não está cadastrada nesta automação."
                ));
            } else {
                opcoes = da_empresa.into_iter().map(|i| opcoes[i].clone()).collect();
            }
        }
        let arq_hist = base.join(HISTORICO);
        let hist = carregar_historico(&arq_hist).unwrap_or_else(|e| {
            aviso = Some(e);
            json!({})
        });
        let hoje = chrono::Local::now().date_naive();
        let comp = mes_anterior(&format!(
            "{:02}/{}",
            chrono::Datelike::month(&hoje),
            chrono::Datelike::year(&hoje)
        ));
        Self {
            arq_hist,
            opcoes,
            escolhida: 0,
            comp,
            hist,
            registro: String::new(),
            sim: Simulacao::default(),
            historico: Vec::new(),
            do_historico: None,
            aviso,
            confirmar: None,
            lendo: None,
        }
    }

    fn empresa(&self) -> Option<&Value> {
        self.opcoes.get(self.escolhida)
    }

    fn escrever(&mut self, texto: &str) {
        self.registro.push_str(texto);
        self.registro.push('\n');
    }

    /// O erro no registro e na situação da tela.
    fn falhou(&mut self, erro: &str) {
        self.escrever(&format!("ERRO: {erro}"));
        self.sim.falhou(erro);
    }

    fn mostrar_historico(&mut self) {
        self.historico = self
            .empresa()
            .map(|e| linhas_historico(e, &self.hist))
            .unwrap_or_default();
        self.do_historico = Some(self.escolhida);
    }

    /// "Simular" (e "Gerar TXT", que simula de novo: os arquivos podem ter mudado na pasta desde a última
    /// simulação): lê em segundo plano, para a tela não travar com a pasta do mês cheia. `gerar` = quando
    /// terminar, perguntar e gravar.
    fn simular(&mut self, ctx: &egui::Context, gerar: bool) {
        if self.lendo.is_some() {
            return;
        }
        self.registro.clear();
        let Some(emp) = self.empresa().cloned() else {
            self.falhou("nenhuma empresa com a EFD Contribuições ligada no cadastro.");
            return;
        };
        let comp = self.comp.trim().to_string();
        let tarefa = SegundoPlano::iniciar(ctx, "Lendo o recibo do mês...", move || {
            let r = apurar(&emp, &comp, &ler_recibo).and_then(|r| {
                let t = texto_simulacao(&emp, &comp, &r)?;
                Ok((r, t))
            });
            (emp, comp, r)
        });
        self.lendo = Some((tarefa, gerar));
    }

    /// A leitura terminou: o texto no registro e, no "Gerar TXT", a pergunta.
    fn receber(&mut self) {
        let Some((tarefa, gerar)) = &self.lendo else {
            return;
        };
        let Some(fim) = tarefa.terminou() else {
            return;
        };
        let gerar = *gerar;
        self.lendo = None;
        match fim {
            Ok((emp, comp, Ok((r, t)))) => {
                self.escrever(&t);
                self.sim.pronta(resultado(&r), dados(&emp, &comp));
                if gerar {
                    match pergunta_gerar(&emp, &comp, &r) {
                        Ok(pergunta) => {
                            self.confirmar = Some(Confirmar {
                                r,
                                pergunta,
                                emp,
                                comp,
                            })
                        }
                        Err(e) => self.aviso = Some(e.0),
                    }
                }
            }
            Ok((_, _, Err(e))) => self.falhou(&e.0),
            Err(e) => self.falhou(&e),
        }
    }

    fn gravar(&mut self, c: &Confirmar) {
        let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
        let arq = &self.arq_hist;
        let gravou = com_historico(arq, &mut self.hist, |h| {
            gravar(&c.emp, &c.comp, &c.r, h, arq, &agora).map_err(|e| e.0)
        });
        match gravou {
            Ok(saida) => {
                self.mostrar_historico();
                self.escrever(&format!("\nTXT GERADO: {saida}"));
                self.sim.gerou(&saida);
            }
            Err(e) => self.aviso = Some(e),
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let nomes: Vec<String> = self
            .opcoes
            .iter()
            .map(|e| nucleo::py::texto_ou_vazio(e.get("nome")))
            .collect();
        let ctx = ui.ctx().clone();
        let lendo = self.lendo.as_ref().map(|(t, _)| t.o_que.clone());
        let (gerar, simular) = self.sim.topo(
            ui,
            "EFD Contribuições",
            &sub_empresas(&nomes, "a EFD Contribuições"),
            lendo.as_deref(),
        );
        if gerar || simular {
            self.simular(&ctx, gerar);
        }
        ui.add_space(16.0);
        // campos desligados enquanto lê: a leitura é da empresa e da competência de quando começou
        ui.add_enabled_ui(self.lendo.is_none(), |ui| {
            entrada(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    escolha_empresa(
                        ui,
                        "empresa da efd contribuições",
                        &nomes,
                        &mut self.escolhida,
                    );
                    campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                        let r = campo(ui, &mut self.comp, 90.0, false);
                        if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            self.simular(&ctx, false);
                        }
                    });
                });
            })
        });
        if self.lendo.is_none() {
            let agora = self
                .empresa()
                .map(|e| dados(e, self.comp.trim()))
                .unwrap_or_default();
            self.sim.conferir_dados(&agora);
        }
        if self.do_historico != Some(self.escolhida) {
            self.mostrar_historico();
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(texto) = self.aviso.clone() {
            if modal(
                ctx,
                "aviso da efd contribuições",
                "EFD Contribuições",
                &texto,
                &["OK"],
            )
            .is_some()
            {
                self.aviso = None;
            }
        }
        if let Some(c) = self.confirmar.take() {
            match modal(
                ctx,
                "gerar a efd contribuições",
                "EFD Contribuições",
                &c.pergunta,
                &["Sim", "Não"],
            ) {
                Some(0) => self.gravar(&c),
                Some(_) => {}
                None => self.confirmar = Some(c),
            }
        }
    }
}

impl Automacao for EfdContribuicoes {
    fn ui(&mut self, ui: &mut Ui) {
        self.receber();
        self.topo(ui);
        ui.add_space(16.0);
        self.sim.corpo(
            ui,
            "da efd contribuições",
            &self.registro,
            &Historico {
                nota: "TXT já gerados para a empresa",
                colunas: &[
                    "Mês",
                    "PIS a recolher",
                    "COFINS a recolher",
                    "Recibo",
                    "Gerado em",
                ],
                direita: |i| (1..=2).contains(&i),
                linhas: &self.historico,
            },
        );
        self.janelas(ui.ctx());
    }
}
