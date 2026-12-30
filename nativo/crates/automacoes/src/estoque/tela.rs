//! Tela do Estoque, numa aba da Central nativa: empresa (aberta pela Central, só a dela), competência e, por
//! inventário, estoque inicial (o final do mês anterior no histórico) e final. "Simular" mostra o TXT e os
//! avisos no registro; "Gerar TXT" simula de novo, pergunta e grava o TXT e o histórico. Embaixo, o histórico.

use super::{
    apurar, campos_iniciais, carregar_historico, empresas_do_cadastro, empresas_pedidas, gravar,
    linhas_historico, mes_anterior, pergunta_gerar, texto_simulacao, valor_digitado, Apuracao,
    Digitado, Erro, HISTORICO,
};
use crate::comum::moeda;
use crate::comum::simulacao::{Historico, Resultado, Simulacao};
use crate::comum::tela::{
    aviso, campo, campo_rotulado, divisor, entrada, escolha_empresa, modal, nota, rotulo,
    sub_empresas, Tom,
};
use crate::Automacao;
use eframe::egui::{self, vec2, Key, RichText, Ui};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use visual::{fonte, tema};

/// Um inventário na tela: id e os dois campos.
struct Campo {
    id: String,
    nome: String,
    filial: String,
    inicial: String,
    final_: String,
}

pub struct Estoque {
    arq_hist: PathBuf,
    opcoes: Vec<Value>,
    escolhida: usize,
    comp: String,
    /// (empresa, competência) dos campos na tela: trocar uma delas monta os campos de novo
    dos_campos: Option<(String, String)>,
    campos: Vec<Campo>,
    hist: Value,
    registro: String,
    sim: Simulacao,
    historico: Vec<[String; 5]>,
    aviso: Option<String>,
    /// "Gerar TXT" esperando o Sim: o resultado e a pergunta
    confirmar: Option<(Apuracao, String)>,
}

/// O que a tela mostra da simulação.
fn resultado(r: &Apuracao) -> Resultado {
    let arquivos = Vec::new();
    let resumo = r
        .inventarios
        .iter()
        .map(|(inv, ini, fim)| {
            (
                nucleo::py::texto_ou_vazio(inv.get("nome")),
                format!(
                    "inicial {}, final {}",
                    ini.map_or_else(|| "-".into(), moeda),
                    moeda(*fim)
                ),
            )
        })
        .collect();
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

impl Estoque {
    /// `base` = pasta da automação (onde fica o `estoque_historico.json`); `pedida` = empresa da Central.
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
                    "A empresa \"{p}\" não está cadastrada nesta automação (ligue o Estoque no cadastro dela)."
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
        let mut t = Self {
            arq_hist,
            opcoes,
            escolhida: 0,
            comp,
            dos_campos: None,
            campos: Vec::new(),
            hist,
            registro: String::new(),
            sim: Simulacao::default(),
            historico: Vec::new(),
            aviso,
            confirmar: None,
        };
        t.montar_valores();
        t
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

    /// De que dados é a simulação: mudar um deles pede outra.
    fn dados(&self) -> String {
        let mut t = format!("{} {}", self.escolhida, self.comp.trim());
        for c in &self.campos {
            t += &format!("|{}|{}", c.inicial.trim(), c.final_.trim());
        }
        t
    }

    /// Uma linha por inventário com os campos de estoque inicial e final (só se a empresa ou a competência mudou).
    fn montar_valores(&mut self) {
        let comp = self.comp.trim().to_string();
        let nome = self
            .empresa()
            .map(|e| nucleo::py::texto_ou_vazio(e.get("nome")))
            .unwrap_or_default();
        if self.dos_campos.as_ref() == Some(&(nome.clone(), comp.clone())) {
            return;
        }
        self.dos_campos = Some((nome, comp.clone()));
        let Some(emp) = self.empresa().cloned() else {
            self.campos.clear();
            self.historico.clear();
            return;
        };
        self.historico = linhas_historico(&emp, &self.hist);
        self.campos = emp["inventarios"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|inv| {
                let (inicial, final_) = campos_iniciais(&self.hist, inv, &comp);
                let filial = nucleo::py::texto_ou_vazio(inv.get("filial"));
                Campo {
                    id: nucleo::py::texto_ou_vazio(inv.get("id")),
                    nome: nucleo::py::texto_ou_vazio(inv.get("nome")),
                    filial: if filial.is_empty() {
                        "-".into()
                    } else {
                        filial
                    },
                    inicial,
                    final_,
                }
            })
            .collect();
    }

    fn digitados(&self) -> Result<HashMap<String, Digitado>, Erro> {
        self.campos
            .iter()
            .map(|c| {
                Ok((
                    c.id.clone(),
                    Digitado {
                        inicial: valor_digitado(&c.inicial)?,
                        final_: valor_digitado(&c.final_)?,
                    },
                ))
            })
            .collect()
    }

    fn simular(&mut self) -> Option<Apuracao> {
        self.registro.clear();
        let Some(emp) = self.empresa().cloned() else {
            self.falhou("nenhuma empresa com o Estoque ligado no cadastro.");
            return None;
        };
        self.montar_valores();
        let comp = self.comp.trim().to_string();
        let r = self
            .digitados()
            .and_then(|d| apurar(&emp, &self.hist, &comp, &d));
        match r {
            Ok(r) => {
                let t = texto_simulacao(&emp, &comp, &r);
                self.escrever(&t);
                self.sim.pronta(resultado(&r), self.dados());
                Some(r)
            }
            Err(e) => {
                self.falhou(&e.0);
                None
            }
        }
    }

    fn gerar(&mut self) {
        // sempre simula de novo: os valores podem ter mudado nos campos depois da última simulação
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
        let arq = &self.arq_hist;
        let gravou = crate::comum::com_historico(arq, &mut self.hist, |h| {
            gravar(&emp, &comp, r, h, arq, &agora).map_err(|e| e.to_string())
        });
        match gravou {
            Ok(saida) => {
                self.historico = linhas_historico(&emp, &self.hist);
                self.escrever(&format!(
                    "\nTXT GERADO: {saida}\nEstoque de {comp} gravado no histórico."
                ));
                self.sim.gerou(&saida);
            }
            Err(e) => self.aviso = Some(format!("Não consegui gravar:\n{e}")),
        }
    }

    fn topo(&mut self, ui: &mut Ui) {
        let nomes: Vec<String> = self
            .opcoes
            .iter()
            .map(|e| nucleo::py::texto_ou_vazio(e.get("nome")))
            .collect();
        let (gerar, simular) =
            self.sim
                .topo(ui, "Estoque", &sub_empresas(&nomes, "o Estoque"), None);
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
                escolha_empresa(ui, "empresa do estoque", &nomes, &mut self.escolhida);
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    let r = campo(ui, &mut self.comp, 90.0, false);
                    if r.lost_focus() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        self.montar_valores();
                    }
                });
            });
            divisor(ui);
            self.valores(ui);
        });
        // trocar de empresa no combo também monta os campos
        self.montar_valores_se_trocou_empresa();
        let agora = self.dados();
        self.sim.conferir_dados(&agora);
    }

    fn montar_valores_se_trocou_empresa(&mut self) {
        let nome = self
            .empresa()
            .map(|e| nucleo::py::texto_ou_vazio(e.get("nome")))
            .unwrap_or_default();
        if self.dos_campos.as_ref().map(|(n, _)| n) != Some(&nome) {
            self.montar_valores();
        }
    }

    fn valores(&mut self, ui: &mut Ui) {
        rotulo(ui, "Valores do mês");
        nota(ui, "O inicial vem do final do mês anterior; pode corrigir.");
        ui.add_space(8.0);
        if self.campos.is_empty() {
            let t = if self.empresa().is_some() {
                "Nenhum inventário no cadastro."
            } else {
                "Nenhuma empresa com o Estoque ligado no cadastro."
            };
            aviso(ui, t, Tom::Neutro);
            return;
        }
        egui::Grid::new("valores do estoque")
            .num_columns(4)
            .spacing(vec2(16.0, 6.0))
            .show(ui, |ui| {
                for t in ["Inventário", "Filial", "Estoque inicial", "Estoque final"] {
                    rotulo(ui, t);
                }
                ui.end_row();
                for c in &mut self.campos {
                    ui.label(
                        RichText::new(&c.nome)
                            .font(fonte("corpo"))
                            .color(tema().tinta),
                    );
                    ui.label(
                        RichText::new(&c.filial)
                            .font(fonte("corpo"))
                            .color(tema().tinta),
                    );
                    campo(ui, &mut c.inicial, 150.0, true);
                    campo(ui, &mut c.final_, 150.0, true);
                    ui.end_row();
                }
            });
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(texto) = self.aviso.clone() {
            let fechar = modal(ctx, "aviso do estoque", "Estoque", &texto, &["OK"]);
            if fechar.is_some() {
                self.aviso = None;
            }
        }
        if let Some((r, pergunta)) = self.confirmar.take() {
            match modal(
                ctx,
                "gerar o estoque",
                "Estoque",
                &pergunta,
                &["Sim", "Não"],
            ) {
                Some(0) => self.gravar(&r),
                Some(_) => {}
                None => self.confirmar = Some((r, pergunta)),
            }
        }
    }
}

impl Automacao for Estoque {
    fn ui(&mut self, ui: &mut Ui) {
        self.topo(ui);
        ui.add_space(16.0);
        self.sim.corpo(
            ui,
            "do estoque",
            &self.registro,
            &Historico {
                nota: "o final de um mês é o inicial do seguinte",
                colunas: &["Mês", "Inventário", "Inicial", "Final", "Gerado em"],
                direita: |i| i == 2 || i == 3,
                linhas: &self.historico,
            },
        );
        self.janelas(ui.ctx());
    }
}
