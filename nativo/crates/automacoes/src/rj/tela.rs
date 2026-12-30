//! Tela da RJ, numa aba da Central nativa: empresa (aberta pela Central, só a dela) e competência. "Simular"
//! lê a planilha PRJ do mês e mostra totais, avisos e o TXT no registro; "Gerar TXT" simula de novo, pergunta e
//! grava o TXT, as parcelas nos CSVs do cadastro e o histórico. Embaixo, o histórico de TXT gerados.

use super::{
    apurar, empresas_do_cadastro, empresas_pedidas, gravar, linhas_historico, mes_anterior,
    pergunta_gerar, texto_simulacao, Apuracao, HISTORICO,
};
use crate::comum::simulacao::{colunas_do_txt, Historico, Resultado, Simulacao};
use crate::comum::tela::{campo, campo_rotulado, entrada, escolha_empresa, modal, sub_empresas};
use crate::comum::{carregar_historico, com_historico, moeda};
use crate::{caminho, Automacao};
use eframe::egui::{self, Key, Ui};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct Rj {
    /// pasta `empresas` da automação (CSVs das empresas fora do cadastro; as do cadastro têm caminho completo)
    empresas: String,
    arq_hist: PathBuf,
    opcoes: Vec<Value>,
    escolhida: usize,
    comp: String,
    hist: Value,
    registro: String,
    sim: Simulacao,
    historico: Vec<[String; 6]>,
    /// empresa da tabela do histórico (trocar no combo monta de novo)
    do_historico: Option<usize>,
    aviso: Option<String>,
    /// "Gerar TXT" esperando o Sim: o resultado e a pergunta
    confirmar: Option<(Apuracao, String)>,
}

/// De que dados é a simulação: mudar um deles pede outra.
fn dados(emp: &Value, comp: &str) -> String {
    format!("{} {comp}", nucleo::py::texto_ou_vazio(emp.get("nome")))
}

/// O que a tela mostra da simulação.
fn resultado(r: &Apuracao) -> Resultado {
    let arquivos = vec![(
        "Planilha PRJ".to_string(),
        caminho::nome(&r.arquivo).to_string(),
    )];
    let resumo = [
        ("Pagamentos", r.tot_pgto),
        ("Juros", r.tot_juros),
        ("Deságio", r.tot_desagio),
    ]
    .into_iter()
    .map(|(n, v)| (n.to_string(), moeda(v)))
    .collect();
    Resultado {
        avisos: r.avisos.clone(),
        arquivos,
        resumo,
        ..Resultado::novo(
            r.pgtos
                .iter()
                .chain(&r.juros)
                .chain(&r.desagio)
                .map(|l| colunas_do_txt(l)),
        )
    }
}

impl Rj {
    /// `base` = pasta da automação (onde fica o `rj_historico.json`); `pedida` = empresa da Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let empresas = caminho::juntar(&base.display().to_string(), &["empresas"]);
        let (mut opcoes, mut aviso) = empresas_do_cadastro(base, &empresas);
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
            empresas,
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

    fn simular(&mut self) -> Option<Apuracao> {
        self.registro.clear();
        let Some(emp) = self.empresa().cloned() else {
            self.falhou("nenhuma empresa com a RJ ligada no cadastro.");
            return None;
        };
        let comp = self.comp.trim().to_string();
        match apurar(&emp, &comp, &self.empresas) {
            Ok(r) => {
                let t = texto_simulacao(&emp, &comp, &r);
                self.escrever(&t);
                self.sim.pronta(resultado(&r), dados(&emp, &comp));
                Some(r)
            }
            Err(e) => {
                self.falhou(&e.0);
                None
            }
        }
    }

    fn gerar(&mut self) {
        // simula de novo: a planilha ou as parcelas do cadastro podem ter mudado desde a última simulação
        if let (Some(r), Some(emp)) = (self.simular(), self.empresa()) {
            let pergunta = pergunta_gerar(emp, self.comp.trim(), &r);
            self.confirmar = Some((r, pergunta));
        }
    }

    fn gravar(&mut self, r: &Apuracao) {
        let Some(emp) = self.empresa().cloned() else {
            return;
        };
        let comp = self.comp.trim().to_string();
        let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
        let (arq, empresas) = (&self.arq_hist, &self.empresas);
        let gravou = com_historico(arq, &mut self.hist, |h| {
            gravar(&emp, &comp, r, empresas, h, arq, &agora).map_err(|e| e.0)
        });
        match gravou {
            Ok(saida) => {
                self.mostrar_historico();
                self.escrever(&format!(
                    "\nTXT GERADO: {saida}\nParcelas de {comp} gravadas no cadastro."
                ));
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
        let (gerar, simular) = self.sim.topo(
            ui,
            "Recuperação Judicial",
            &sub_empresas(&nomes, "a RJ"),
            None,
        );
        if gerar {
            self.gerar();
        }
        if simular {
            self.simular();
        }
        ui.add_space(16.0);
        entrada(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                escolha_empresa(ui, "empresa da rj", &nomes, &mut self.escolhida);
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    let r = campo(ui, &mut self.comp, 90.0, false);
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.simular();
                    }
                });
            });
        });
        let agora = self
            .empresa()
            .map(|e| dados(e, self.comp.trim()))
            .unwrap_or_default();
        self.sim.conferir_dados(&agora);
        if self.do_historico != Some(self.escolhida) {
            self.mostrar_historico();
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(texto) = self.aviso.clone() {
            if modal(ctx, "aviso da rj", "RJ", &texto, &["OK"]).is_some() {
                self.aviso = None;
            }
        }
        if let Some((r, pergunta)) = self.confirmar.take() {
            match modal(ctx, "gerar a rj", "RJ", &pergunta, &["Sim", "Não"]) {
                Some(0) => self.gravar(&r),
                Some(_) => {}
                None => self.confirmar = Some((r, pergunta)),
            }
        }
    }
}

impl Automacao for Rj {
    fn ui(&mut self, ui: &mut Ui) {
        self.topo(ui);
        ui.add_space(16.0);
        self.sim.corpo(
            ui,
            "da rj",
            &self.registro,
            &Historico {
                nota: "a parcela sobe +1 a cada mês gerado",
                colunas: &[
                    "Mês",
                    "Pagamentos",
                    "Juros",
                    "Deságio",
                    "Planilha",
                    "Gerado em",
                ],
                direita: |i| (1..=3).contains(&i),
                linhas: &self.historico,
            },
        );
        self.janelas(ui.ctx());
    }
}
