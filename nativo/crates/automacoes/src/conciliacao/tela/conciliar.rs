//! "Conciliar lançamentos" (aba "Uma conta"), em duas telas: na 1ª, debaixo dos arquivos, o período, os critérios e
//! "Confirmar"; a 2ª, em tela cheia, é a da Conciliação Bancária do Domínio, desenhada em `lado_a_lado`: os totais,
//! os critérios e uma tabela só, com o extrato ao lado do razão. Aqui ficam a 1ª tela e as ações: "Conciliação
//! automática", conciliar os marcados (um ou mais de cada lado, com a mesma soma), "Desconciliar", "Desfazer" e
//! "Gerar lançamentos" (o que sobrou do extrato entra no TXT de importação).
//! A regra está em `conciliacao::pares`; cada mudança fica gravada no `conciliacao_pares.json`.

use super::super::brl;
use super::super::pares::{
    self, acrescentar_txt, chave_gravada, codigo_da_empresa, conferir, linha_txt, nome_txt,
    pasta_txt, tipo, Criterios, Gerar, Pareamento,
};
use super::Conciliacao;
use crate::comum::tela::{campo, campo_rotulado, divisor, entrada, nota, rotulo, Tom};
use crate::importacao_extrato as imp;
use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, vec2, Align, Layout, RichText, ScrollArea, TextEdit, Ui};
use serde_json::Value;
use std::collections::BTreeSet;
use visual::{fonte, tema, Botao, Estilo};

/// O que a vista "Conciliar lançamentos" guarda.
#[derive(Default)]
pub(super) struct Conciliar {
    pub(super) ini: String,
    pub(super) fim: String,
    pub(super) crit: Criterios,
    pub(super) p: Option<Pareamento>,
    /// chave do período no `conciliacao_pares.json`
    chave: String,
    pub(super) sel_ext: BTreeSet<usize>,
    pub(super) sel_raz: BTreeSet<usize>,
    pub(super) par: Option<usize>,
    /// a janela "Gerar lançamentos" aberta
    pub(super) gerar: Option<JanelaGerar>,
    /// última mensagem (o que a automática fez, o erro da manual)
    pub(super) msg: Option<(String, Tom)>,
    /// na tela 2 (depois do "Confirmar")
    pub(super) conciliando: bool,
    /// o que a tabela lado a lado mostra
    pub(super) ver: super::lado_a_lado::Ver,
    /// a última mudança foi um par manual: dá para desfazer
    pub(super) pode_desfazer: bool,
}

pub(super) struct JanelaGerar {
    linhas: Vec<Gerar>,
    conta_banco: String,
    empresa: String,
    banco: String,
    /// pasta da empresa (o TXT vai para `AAAA\MM-AAAA\IMPORTAÇÃO`)
    pasta: String,
    sub: String,
    erros: Vec<String>,
}

fn data_br(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.trim(), "%d/%m/%Y").ok()
}

fn fmt(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Último dia do mês de `d`.
fn fim_do_mes(d: NaiveDate) -> NaiveDate {
    let (a, m) = if d.month() == 12 {
        (d.year() + 1, 1)
    } else {
        (d.year(), d.month() + 1)
    };
    NaiveDate::from_ymd_opt(a, m, 1)
        .and_then(|x| x.pred_opt())
        .unwrap_or(d)
}

impl Conciliacao {
    fn arquivo_pares(&self) -> std::path::PathBuf {
        self.base.join(pares::ARQUIVO)
    }

    pub(super) fn nome_conta(&self) -> String {
        self.razao
            .as_ref()
            .and_then(|r| {
                r.contas
                    .get(self.conta.min(r.contas.len().saturating_sub(1)))
            })
            .map(|c| c.nome.clone())
            .unwrap_or_default()
    }

    /// "Confirmar": os dois lados no período, com os pares gravados.
    pub(super) fn listar(&mut self, avisar: bool) {
        let (Some(o), Some(r)) = (&self.ofx, &self.razao) else {
            if avisar {
                self.avisar("Conciliar", "Escolha o extrato e o razão do banco.");
            }
            return;
        };
        if r.contas.is_empty() {
            return;
        }
        let conta = &r.contas[self.conta.min(r.contas.len() - 1)];
        // período padrão: o mês do primeiro lançamento do extrato
        if data_br(&self.conc.ini).is_none() || data_br(&self.conc.fim).is_none() {
            if let Some(d) = o.movs.iter().map(|m| m.data).min() {
                let ini = d.with_day(1).unwrap_or(d);
                self.conc.ini = fmt(ini);
                self.conc.fim = fmt(fim_do_mes(ini));
            }
        }
        let (Some(ini), Some(fim)) = (data_br(&self.conc.ini), data_br(&self.conc.fim)) else {
            if avisar {
                self.avisar(
                    "Período",
                    "Use dd/mm/aaaa nas duas datas (ex.: 01/09/2026).",
                );
            }
            return;
        };
        if ini > fim {
            self.avisar("Período", "A data inicial é depois da final.");
            return;
        }
        let mut p = Pareamento::novo(&o.movs, &conta.movs, ini, fim);
        self.conc.chave = chave_gravada(&self.empresa, &conta.nome, ini, fim);
        let gravados = pares::ler_gravados(&self.arquivo_pares());
        let voltaram = gravados
            .get(&self.conc.chave)
            .map(|v| p.restaurar(v))
            .unwrap_or(0);
        self.conc.msg = (voltaram > 0).then(|| {
            (
                format!("{voltaram} par(es) gravado(s) voltaram."),
                Tom::Info,
            )
        });
        self.conc.p = Some(p);
        self.conc.sel_ext.clear();
        self.conc.sel_raz.clear();
        self.conc.par = None;
        self.conc.pode_desfazer = false;
    }

    fn gravar_pares(&mut self) {
        let Some(p) = &self.conc.p else { return };
        if let Err(e) = pares::gravar(&self.arquivo_pares(), &self.conc.chave, p) {
            self.conc.msg = Some((format!("Não consegui gravar os pares: {e}"), Tom::Erro));
        }
    }

    pub(super) fn automatica(&mut self) {
        let crit = self.conc.crit;
        self.conc.pode_desfazer = false;
        let Some(p) = &mut self.conc.p else { return };
        if !crit.algum() {
            self.conc.msg = Some(("Marque pelo menos um critério.".into(), Tom::Atencao));
            return;
        }
        let n = p.automatica(&crit);
        let (le, lr) = (p.livres_ext().len(), p.livres_raz().len());
        self.conc.msg = Some((
            format!(
                "Conciliação automática: {n} par(es). Sem par: {le} do extrato e {lr} contábeis."
            ),
            if n > 0 { Tom::Ok } else { Tom::Neutro },
        ));
        self.conc.sel_ext.clear();
        self.conc.sel_raz.clear();
        self.gravar_pares();
    }

    pub(super) fn manual(&mut self) {
        let Some(p) = &mut self.conc.p else { return };
        let e: Vec<usize> = self.conc.sel_ext.iter().copied().collect();
        let r: Vec<usize> = self.conc.sel_raz.iter().copied().collect();
        match p.manual(&e, &r) {
            Ok(()) => {
                self.conc.msg = Some(("Conciliado.".into(), Tom::Ok));
                self.conc.pode_desfazer = true;
                self.conc.sel_ext.clear();
                self.conc.sel_raz.clear();
                self.gravar_pares();
            }
            Err(t) => self.conc.msg = Some((t, Tom::Erro)),
        }
    }

    /// Desfaz o último par manual, com os lançamentos dele marcados de novo.
    pub(super) fn desfazer_manual(&mut self) {
        self.conc.pode_desfazer = false;
        let Some(par) = self.conc.p.as_mut().and_then(|p| p.pares.pop()) else {
            return;
        };
        self.conc.sel_ext = par.ext.into_iter().collect();
        self.conc.sel_raz = par.raz.into_iter().collect();
        self.conc.msg = None;
        self.gravar_pares();
    }

    /// "Desconciliar" o par marcado (ou tirar da lista um lançamento gerado no TXT).
    pub(super) fn desconciliar(&mut self) {
        let Some(k) = self.conc.par.take() else {
            return;
        };
        self.conc.pode_desfazer = false;
        let Some(p) = &mut self.conc.p else { return };
        if k < p.pares.len() {
            p.desconciliar(k);
            self.conc.msg = Some(("Desconciliado.".into(), Tom::Neutro));
        } else if let Some(&i) = p.gerados.get(k - p.pares.len()) {
            p.desfazer_gerado(i);
            self.conc.msg = Some((
                "Voltou para o extrato sem par. A linha continua no TXT: apague lá se precisar."
                    .into(),
                Tom::Atencao,
            ));
        }
        self.gravar_pares();
    }

    /// Abre a janela "Gerar lançamentos" com o que sobrou do extrato: a conta sugerida pelas regras da
    /// Importação de Extrato (se a empresa tiver), senão em branco para digitar.
    pub(super) fn abrir_gerar(&mut self) {
        let Some(p) = &self.conc.p else { return };
        let livres = p.livres_ext();
        if livres.is_empty() {
            self.conc.msg = Some(("Nada sobrou do extrato no período.".into(), Tom::Ok));
            return;
        }
        let banco_cfg: Value = self
            .bancos()
            .get(self.banco)
            .cloned()
            .unwrap_or(Value::Null);
        let t = |k: &str| nucleo::py::texto_ou_vazio(banco_cfg.get(k));
        let mut conta_banco = t("contabil");
        let nome_banco = if t("nome_txt").is_empty() {
            t("banco")
        } else {
            t("nome_txt")
        };
        let mut empresa = codigo_da_empresa(&self.base, &self.empresa);
        let mut pasta = nucleo::py::texto_ou_vazio(self.cfg.get("pasta"));
        let mut sub = "IMPORTAÇÃO".to_string();
        // regras da Importação de Extrato (contas por texto do extrato), se a empresa tiver
        let conta_ext = self
            .ofx
            .as_ref()
            .map(|o| o.conta.clone())
            .unwrap_or_default();
        let imp_cfg = imp::empresa_do_cadastro(&self.base, &self.empresa).ok();
        let imp_banco = imp_cfg.as_ref().and_then(|c| {
            c.bancos
                .iter()
                .find(|b| {
                    (!conta_banco.is_empty()
                        && b.contabil.trim_start_matches('0')
                            == conta_banco.trim_start_matches('0'))
                        || (!conta_ext.is_empty() && imp::mesma_conta(&b.conta_ofx, &conta_ext))
                })
                .cloned()
        });
        if let (Some(c), Some(b)) = (&imp_cfg, &imp_banco) {
            if conta_banco.is_empty() {
                conta_banco = b.contabil.clone();
            }
            if empresa.is_empty() {
                empresa = c.codigo_dominio.clone();
            }
            if pasta.is_empty() {
                pasta = c.pasta.clone();
            }
            if !c.pasta_txt.is_empty() {
                sub = c.pasta_txt.clone();
            }
        }
        let linhas = livres
            .iter()
            .map(|&i| {
                let m = &p.ext[i];
                let mut g = Gerar {
                    ext: i,
                    data: m.data,
                    valor: m.valor,
                    conta: String::new(),
                    historico: m.historico.clone(),
                    origem: String::new(),
                };
                if let (Some(c), Some(b)) = (&imp_cfg, &imp_banco) {
                    let l = imp::sugerir_do_extrato(c, b, m.data, m.valor, &m.historico);
                    if !l.conta.is_empty() {
                        g.conta = l.conta.clone();
                        g.origem = format!("regra: {}", l.regra);
                        g.historico = l.texto.clone();
                    }
                }
                g
            })
            .collect();
        let banco = if nome_banco.is_empty() {
            imp_banco.map(|b| b.nome_txt).unwrap_or_default()
        } else {
            nome_banco
        };
        self.conc.gerar = Some(JanelaGerar {
            linhas,
            conta_banco,
            empresa,
            banco,
            pasta: if pasta.is_empty() {
                self.pasta.clone()
            } else {
                pasta
            },
            sub,
            erros: Vec::new(),
        });
    }

    /// "Gravar no TXT": acrescenta as linhas no TXT de cada mês e marca os lançamentos como gerados.
    fn gravar_txt(&mut self) {
        let Some(j) = &mut self.conc.gerar else {
            return;
        };
        j.erros = conferir(&j.linhas, j.conta_banco.trim(), j.empresa.trim());
        if j.banco.trim().is_empty() {
            j.erros
                .push("Falta o nome do banco (vai no nome do TXT).".into());
        }
        if !j.erros.is_empty() {
            return;
        }
        let mut por_arquivo: Vec<(String, Vec<String>)> = Vec::new();
        for g in &j.linhas {
            let arq = crate::caminho::juntar(
                &pasta_txt(&j.pasta, g.data, &j.sub),
                &[&nome_txt(j.empresa.trim(), &j.banco, g.data)],
            );
            let l = linha_txt(g, j.conta_banco.trim(), j.empresa.trim());
            match por_arquivo.iter_mut().find(|(a, _)| *a == arq) {
                Some((_, v)) => v.push(l),
                None => por_arquivo.push((arq, vec![l])),
            }
        }
        let mut feitos = Vec::new();
        for (arq, linhas) in &por_arquivo {
            match acrescentar_txt(arq, linhas) {
                Ok((n, rep)) => {
                    let mut t = format!("{arq}\n  {n} linha(s) nova(s)");
                    if rep > 0 {
                        t += &format!(", {rep} já estava(m) no arquivo");
                    }
                    feitos.push(t);
                }
                Err(e) => {
                    j.erros.push(format!("Não consegui gravar: {e}"));
                    return;
                }
            }
        }
        let gerados: Vec<usize> = j.linhas.iter().map(|g| g.ext).collect();
        self.conc.gerar = None;
        if let Some(p) = &mut self.conc.p {
            p.gerados.extend(gerados);
        }
        self.gravar_pares();
        self.avisar(
            "Gerar lançamentos",
            format!("Gravado:\n{}", feitos.join("\n")),
        );
    }

    /// Tela 1 (debaixo do cartão dos arquivos): período e critérios; "Confirmar" abre a tela da conciliação.
    pub(super) fn ui_conciliar(&mut self, ui: &mut Ui) {
        let pronto = self.lendo.is_none() && self.ofx.is_some() && self.razao.is_some();
        let mut confirmar = false;
        entrada(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                campo_rotulado(ui, "Período inicial", |ui| {
                    campo(ui, &mut self.conc.ini, 110.0, false);
                });
                campo_rotulado(ui, "Final", |ui| {
                    campo(ui, &mut self.conc.fim, 110.0, false);
                });
                campo_rotulado(ui, "Conta contábil", |ui| {
                    let n = self.nome_conta();
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(if n.is_empty() { "—".into() } else { n })
                            .font(fonte("corpo_m"))
                            .color(tema().tinta),
                    );
                });
            });
            divisor(ui);
            rotulo(ui, "Critérios para conciliar os lançamentos");
            criterios(ui, &mut self.conc.crit);
            divisor(ui);
            ui.horizontal(|ui| {
                if pronto {
                    nota(
                        ui,
                        "Confira o extrato, o razão, a conta e o período e clique em Confirmar para abrir a conciliação.",
                    );
                } else {
                    nota(
                        ui,
                        "Escolha o extrato (OFX ou Excel) e o razão do banco em cima; a conta vem do banco do cadastro.",
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    confirmar = ui
                        .add(Botao::new("Confirmar").estilo(Estilo::Primario).ativo(pronto))
                        .clicked();
                });
            });
        });
        if confirmar {
            self.listar(true);
            if self.conc.p.is_some() {
                self.conc.conciliando = true;
            }
        }
        self.janela_gerar(ui.ctx());
    }

    /// Está na tela 2 (a conciliação em tela cheia)?
    pub(super) fn conciliando(&self) -> bool {
        self.conc.conciliando && self.conc.p.is_some()
    }

    pub(super) fn janela_gerar(&mut self, ctx: &egui::Context) {
        if self.conc.gerar.is_none() {
            return;
        }
        let (mut gravar, mut fechar) = (false, false);
        let j = self.conc.gerar.as_mut().expect("aberta");
        egui::Modal::new(egui::Id::unique("gerar lançamentos da conciliação")).show(ctx, |ui| {
            ui.set_width(980.0_f32.min(ctx.content_rect().width() - 80.0));
            ui.label(
                RichText::new("Gerar lançamentos")
                    .font(fonte("nav"))
                    .color(tema().tinta),
            );
            nota(
                ui,
                "O que sobrou do extrato sem par vira lançamento no TXT de importação do Domínio (o mesmo arquivo da \
                 Importação de Extrato; linha que já está lá não entra de novo). Confira a contrapartida de cada um.",
            );
            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                campo_rotulado(ui, "Conta do banco", |ui| {
                    campo(ui, &mut j.conta_banco, 80.0, false);
                });
                campo_rotulado(ui, "Empresa no Domínio", |ui| {
                    campo(ui, &mut j.empresa, 80.0, false);
                });
                campo_rotulado(ui, "Banco (nome do TXT)", |ui| {
                    campo(ui, &mut j.banco, 140.0, false);
                });
                campo_rotulado(ui, "Pasta da empresa", |ui| {
                    campo(ui, &mut j.pasta, ui.available_width().max(200.0), false);
                });
            });
            if let Some(g) = j.linhas.first() {
                nota(
                    ui,
                    &format!(
                        "Vai para: {}",
                        crate::caminho::juntar(
                            &pasta_txt(&j.pasta, g.data, &j.sub),
                            &[&nome_txt(j.empresa.trim(), &j.banco, g.data)]
                        )
                    ),
                );
            }
            ui.add_space(6.0);
            ScrollArea::vertical()
                .id_salt("linhas a gerar")
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("grade gerar")
                        .striped(true)
                        .spacing(vec2(10.0, 4.0))
                        .show(ui, |ui| {
                            for t in ["Data", "Valor", "Tipo", "Contrapartida", "Histórico", "De onde"] {
                                ui.label(RichText::new(t).font(fonte("legenda_m")).color(tema().apagado));
                            }
                            ui.end_row();
                            for g in &mut j.linhas {
                                ui.label(RichText::new(fmt(g.data)).font(fonte("corpo")));
                                ui.label(RichText::new(brl(g.valor.abs())).font(fonte("corpo")));
                                ui.label(RichText::new(tipo(g.valor)).font(fonte("corpo")));
                                ui.add_sized([90.0, 24.0], TextEdit::singleline(&mut g.conta));
                                ui.add_sized([440.0, 24.0], TextEdit::singleline(&mut g.historico));
                                ui.label(
                                    RichText::new(if g.origem.is_empty() {
                                        "digitar"
                                    } else {
                                        &g.origem
                                    })
                                    .font(fonte("legenda"))
                                    .color(tema().apagado),
                                );
                                ui.end_row();
                            }
                        });
                });
            for e in &j.erros {
                ui.label(RichText::new(e).font(fonte("corpo")).color(tema().vermelho_tinta));
            }
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                gravar = ui
                    .add(Botao::new("Gravar no TXT").estilo(Estilo::Primario))
                    .clicked();
                fechar = ui.add(Botao::new("Cancelar").estilo(Estilo::Contorno)).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        if fechar {
            self.conc.gerar = None;
        } else if gravar {
            self.gravar_txt();
        }
    }
}

/// Os cinco critérios do Domínio, marcáveis.
pub(super) fn criterios(ui: &mut Ui, c: &mut Criterios) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (v, t) in [
            (&mut c.data, "Data"),
            (&mut c.valor, "Valor"),
            (&mut c.historico, "Histórico"),
            (&mut c.tipo, "Tipo (Soma/Subtrai)"),
            (
                &mut c.documento,
                "Número do documento do extrato no histórico contábil",
            ),
        ] {
            ui.checkbox(v, RichText::new(t).font(fonte("corpo")));
        }
    });
}
