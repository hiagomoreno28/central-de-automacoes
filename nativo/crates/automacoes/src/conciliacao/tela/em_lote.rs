//! Aba "Todas as contas" da Conciliação Bancária: competência e razão (achado na pasta do mês ou escolhido), uma
//! linha por banco do cadastro com os saldos do fim do mês, a diferença e a situação; duplo clique (ou "Ver dias
//! da conta") abre o banco na aba "Uma conta", com o extrato e o razão já carregados. Cada "Conciliar todas"
//! grava os saldos no histórico, de onde a Revisão do Balancete os leva para a aba Bancos. A leitura dos razões e dos
//! extratos roda em segundo plano (`SegundoPlano`), como a da aba "Uma conta".

use super::super::lote::{
    conciliar_mes, gravar_historico, linhas_lote, resumo_lote, Banco, ConciliadoMes, HISTORICO,
};
use super::super::{info_extrato, info_razao, Cor, Razao};
use super::{cor, escolher_razoes, Aba, Conciliacao, Lido};
use crate::comum::comp_valida;
use crate::comum::tela::{
    abas, cabecalho, campo, campo_rotulado, entrada, nota, selo_lendo, selo_tom, tabela,
    LinhaTabela, Tom,
};
use eframe::egui::{self, Align, Layout, Ui};
use std::path::Path;
use visual::{Botao, Estilo};

/// O que a aba "Todas as contas" guarda.
#[derive(Default)]
pub struct Lote {
    /// razões digitados ou escolhidos ("; " entre eles); vazio = achar na pasta do mês
    pub texto_razao: String,
    pub razao: Option<Razao>,
    pub razoes: Vec<String>,
    pub bancos: Vec<Banco>,
    pub linhas: Vec<(Cor, [String; 8])>,
    pub resumo: String,
    pub nota: String,
    pub marcada: Option<usize>,
}

impl Conciliacao {
    pub(super) fn tem_lote(&self) -> bool {
        !self.bancos().is_empty()
    }

    /// As abas em cápsula ("Todas as contas" / "Uma conta"), só para empresa com bancos no cadastro.
    pub(super) fn abas_topo(&mut self, ui: &mut Ui) {
        if !self.tem_lote() {
            return;
        }
        ui.horizontal(|ui| {
            abas(
                ui,
                &[
                    (Aba::Lote, "Todas as contas".to_string()),
                    (Aba::Uma, "Uma conta".to_string()),
                ],
                &mut self.aba,
            );
            if self.aba == Aba::Lote && !self.lote.bancos.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let n = |c: Cor| self.lote.bancos.iter().filter(|b| b.cor() == c).count();
                    for (c, t, tom) in [
                        (Cor::Arrasta, "a ver", Tom::Atencao),
                        (Cor::Erro, "com divergência", Tom::Erro),
                        (Cor::Ok, "batendo", Tom::Ok),
                    ] {
                        if n(c) > 0 {
                            selo_tom(ui, &format!("{} {t}", n(c)), tom);
                        }
                    }
                });
            }
        });
        ui.add_space(12.0);
    }

    /// "Conciliar todas": acha e lê o razão e o extrato de cada banco em segundo plano (são vários arquivos da
    /// pasta do mês); quando termina, [`Self::lote_lido`] grava o histórico e mostra.
    fn conciliar_todas(&mut self, ctx: &egui::Context) {
        let comp = self.comp.trim().to_string();
        if !comp_valida(&comp) {
            self.avisar("Competência", "Use MM/AAAA (ex.: 09/2026).");
            return;
        }
        let texto_razao = self.lote.texto_razao.clone();
        let cfg = self.cfg.clone();
        self.ler(ctx, "Conciliando as contas...", move || {
            let ConciliadoMes {
                bancos,
                razao,
                usados,
                notas,
            } = conciliar_mes(&cfg, &comp, &texto_razao);
            Lido::Lote {
                comp,
                bancos,
                razao,
                usados,
                notas,
            }
        });
    }

    /// A conciliação em lote terminou: grava os saldos no histórico e mostra a tabela.
    pub(super) fn lote_lido(
        &mut self,
        comp: String,
        bancos: Vec<Banco>,
        razao: Option<Razao>,
        usados: Vec<String>,
        mut notas: Vec<String>,
    ) {
        // só grava quando há saldo: um mês sem extrato nenhum não apaga o que já estava guardado
        if !self.empresa.is_empty() && bancos.iter().any(|b| b.saldo_extrato.is_some()) {
            let arq = self.base.join(HISTORICO);
            let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
            let gravou = crate::comum::historico_para_gravar(&arq).and_then(|mut h| {
                gravar_historico(&mut h, &arq, &self.empresa, &comp, &bancos, &agora)
                    .map_err(|e| e.0)
            });
            match gravou {
                Ok(()) => notas.push(format!(
                    "Saldos do extrato guardados para a aba Bancos da Revisão do Balancete de {comp}."
                )),
                Err(e) => self.avisar("Histórico", e),
            }
        }
        self.lote.resumo = resumo_lote(&bancos);
        self.lote.linhas = linhas_lote(&bancos);
        self.lote.bancos = bancos;
        self.lote.razao = razao;
        self.lote.razoes = usados;
        self.lote.nota = notas.join("\n");
        self.lote.marcada = None;
    }

    /// Abre o banco na aba "Uma conta", com o extrato e o razão da conciliação em lote.
    fn ver_dias(&mut self, k: usize) {
        let Some(b) = self.lote.bancos.get(k).cloned() else {
            return;
        };
        self.banco = b.indice;
        let comp = self.comp.trim().to_string();
        let pasta = nucleo::py::texto_ou_vazio(self.cfg.get("pasta"));
        if comp_valida(&comp) {
            self.pasta = crate::caminho::juntar(
                &pasta,
                &[&comp[3..], &format!("{}-{}", &comp[..2], &comp[3..])],
            );
        }
        if let Some(r) = &self.lote.razao {
            let (nomes, info) = info_razao(r);
            self.nomes_contas = nomes;
            self.info_raz = info;
            self.rotulo_raz = self.lote.razoes.join("; ");
            self.texto_raz = self.rotulo_raz.clone();
            self.razao = Some(r.clone());
            self.conta = b.conta_razao.unwrap_or(0);
        }
        if let Some(o) = &b.extrato {
            let (arquivo, info, _) = info_extrato(o, &b.arquivos, &self.pasta);
            self.rotulo_ext = arquivo;
            self.info_ext = info;
            self.texto_ext = b.arquivos.join("; ");
            self.ofx = Some(o.clone());
        }
        self.aba = Aba::Uma;
        if b.extrato.is_some() && b.conta_razao.is_some() {
            self.comparar(false);
        }
    }

    pub(super) fn ui_lote(&mut self, ui: &mut Ui) {
        let sub = format!("{} · todas as contas do cadastro", self.empresa);
        let (mut conciliar, mut ver) = (false, false);
        let lendo = self.lendo.as_ref().map(|t| t.o_que.clone());
        let livre = lendo.is_none();
        cabecalho(ui, "Conciliação Bancária", &sub, |ui| {
            conciliar = ui
                .add(
                    Botao::new("Conciliar todas")
                        .estilo(Estilo::Primario)
                        .ativo(livre),
                )
                .clicked();
            if self.lote.marcada.is_some() {
                ver = ui
                    .add(Botao::new("Ver dias da conta").ativo(livre))
                    .clicked();
            }
            if let Some(t) = &lendo {
                selo_lendo(ui, t);
            }
        });
        ui.add_space(16.0);
        self.abas_topo(ui);
        let ctx = ui.ctx().clone();
        // desligado enquanto concilia: a leitura é da competência e dos razões de quando começou
        ui.add_enabled_ui(livre, |ui| {
            entrada(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                        let r = campo(ui, &mut self.comp, 90.0, false);
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            conciliar = true;
                        }
                    });
                    campo_rotulado(
                        ui,
                        "Razão dos bancos (vazio = achar na pasta do mês pelo nome \"razão\")",
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let w = (ui.available_width() - 110.0).max(200.0);
                                campo(ui, &mut self.lote.texto_razao, w, false);
                                if cfg!(windows) && ui.add(Botao::new("Escolher...")).clicked() {
                                    if let Some(ps) = escolher_razoes(&self.pasta) {
                                        if let Some(pai) = Path::new(&ps[0]).parent() {
                                            self.pasta = pai.display().to_string();
                                        }
                                        self.lote.texto_razao = ps.join("; ");
                                    }
                                }
                            });
                        },
                    );
                });
                if !self.lote.nota.is_empty() {
                    ui.add_space(8.0);
                    nota(ui, &self.lote.nota);
                }
            })
        });
        if conciliar && livre {
            self.conciliar_todas(&ctx);
        }
        ui.add_space(12.0);
        if self.lote.bancos.is_empty() {
            nota(
                ui,
                &format!(
                    "{} banco(s) no cadastro. \"Conciliar todas\" acha o extrato de cada um na pasta do mês e compara com o razão, dia a dia.",
                    self.bancos().len()
                ),
            );
            return;
        }
        nota(
            ui,
            &format!(
                "{}. Duplo clique numa conta abre os dias dela em \"Uma conta\".",
                self.lote.resumo
            ),
        );
        ui.add_space(6.0);
        let linhas: Vec<LinhaTabela> = self
            .lote
            .linhas
            .iter()
            .map(|(c, v)| (cor(*c), *c == Cor::Erro, v.as_slice()))
            .collect();
        let alto = (ui.available_height() - 8.0).max(140.0);
        let clicada = tabela(
            ui,
            "contas da conciliação em lote",
            &[
                ("Banco", 200.0, false),
                ("Conta contábil", 90.0, false),
                ("Extrato", 140.0, false),
                ("Saldo extrato", 100.0, true),
                ("Saldo razão", 100.0, true),
                ("Diferença", 90.0, true),
                ("Dias div.", 60.0, true),
                ("Situação", 390.0, false),
            ],
            &linhas,
            self.lote.marcada,
            alto,
        );
        if let Some((k, duplo)) = clicada {
            self.lote.marcada = Some(k);
            if duplo {
                ver = true;
            }
        }
        if ver && livre {
            if let Some(k) = self.lote.marcada {
                self.ver_dias(k);
            }
        }
    }
}
