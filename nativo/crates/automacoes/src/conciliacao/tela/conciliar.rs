//! "Conciliar lançamentos" (aba "Uma conta"), em duas telas: na 1ª, debaixo dos arquivos, o período, os critérios e
//! "Confirmar"; a 2ª, em tela cheia, é a da Conciliação Bancária do Domínio. Período,
//! critérios, os lançamentos do extrato e os contábeis (do razão da conta escolhida) lado a lado com os totais,
//! "Conciliação automática", "Conciliação manual" (marcar um ou mais de cada lado, com a mesma soma), os
//! conciliados com "Desconciliar" e "Gerar lançamentos" (o que sobrou do extrato entra no TXT de importação).
//! A regra está em `conciliacao::pares`; cada mudança fica gravada no `conciliacao_pares.json`.

use super::super::pares::{
    self, acrescentar_txt, chave_gravada, codigo_da_empresa, conferir, linha_txt, nome_txt,
    pasta_txt, tipo, Criterios, Gerar, Pareamento,
};
use super::super::{brl, Mov};
use super::Conciliacao;
use crate::comum::tela::{
    aviso, cabecalho, campo, campo_rotulado, divisor, entrada, nota, rotulo, selo_tom, tabela,
    LinhaTabela, Tom,
};
use crate::importacao_extrato as imp;
use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, vec2, Align, Layout, RichText, ScrollArea, TextEdit, Ui};
use serde_json::Value;
use std::collections::BTreeSet;
use visual::{fonte, tema, Botao, Estilo};

/// O que a vista "Conciliar lançamentos" guarda.
#[derive(Default)]
pub(super) struct Conciliar {
    ini: String,
    fim: String,
    crit: Criterios,
    p: Option<Pareamento>,
    /// chave do período no `conciliacao_pares.json`
    chave: String,
    sel_ext: BTreeSet<usize>,
    sel_raz: BTreeSet<usize>,
    par: Option<usize>,
    /// a janela "Gerar lançamentos" aberta
    gerar: Option<JanelaGerar>,
    /// última mensagem (o que a automática fez, o erro da manual)
    msg: Option<(String, Tom)>,
    /// na tela 2 (depois do "Confirmar")
    conciliando: bool,
}

struct JanelaGerar {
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

fn linha_ext(m: &Mov) -> [String; 5] {
    [
        fmt(m.data),
        m.historico.clone(),
        m.doc.clone(),
        brl(m.valor.abs()),
        tipo(m.valor).into(),
    ]
}

fn linha_raz(m: &Mov) -> [String; 5] {
    [
        m.doc.clone(),
        fmt(m.data),
        m.historico.clone(),
        brl(m.valor.abs()),
        tipo(m.valor).into(),
    ]
}

/// Vários lançamentos numa célula: "3 lançamentos: A + B + C".
fn juntar(movs: &[&Mov]) -> (String, String, String, f64) {
    let v: f64 = movs.iter().map(|m| m.valor).sum();
    let data = movs.first().map(|m| fmt(m.data)).unwrap_or_default();
    let doc = movs
        .iter()
        .map(|m| m.doc.as_str())
        .filter(|d| !d.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let hist = if movs.len() == 1 {
        movs[0].historico.clone()
    } else {
        format!(
            "{} lançamentos: {}",
            movs.len(),
            movs.iter()
                .map(|m| m.historico.as_str())
                .collect::<Vec<_>>()
                .join(" + ")
        )
    };
    (data, hist, doc, v)
}

impl Conciliacao {
    fn arquivo_pares(&self) -> std::path::PathBuf {
        self.base.join(pares::ARQUIVO)
    }

    fn nome_conta(&self) -> String {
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
    }

    fn gravar_pares(&mut self) {
        let Some(p) = &self.conc.p else { return };
        if let Err(e) = pares::gravar(&self.arquivo_pares(), &self.conc.chave, p) {
            self.conc.msg = Some((format!("Não consegui gravar os pares: {e}"), Tom::Erro));
        }
    }

    fn automatica(&mut self) {
        let crit = self.conc.crit;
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

    fn manual(&mut self) {
        let Some(p) = &mut self.conc.p else { return };
        let e: Vec<usize> = self.conc.sel_ext.iter().copied().collect();
        let r: Vec<usize> = self.conc.sel_raz.iter().copied().collect();
        match p.manual(&e, &r) {
            Ok(()) => {
                self.conc.msg = Some(("Conciliado.".into(), Tom::Ok));
                self.conc.sel_ext.clear();
                self.conc.sel_raz.clear();
                self.gravar_pares();
            }
            Err(t) => self.conc.msg = Some((t, Tom::Erro)),
        }
    }

    /// "Desconciliar" o par marcado (ou tirar da lista um lançamento gerado no TXT).
    fn desconciliar(&mut self) {
        let Some(k) = self.conc.par.take() else {
            return;
        };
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
    fn abrir_gerar(&mut self) {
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

    /// Tela 2: a conciliação em tela cheia, como a do Domínio. "Voltar" volta para os arquivos.
    pub(super) fn ui_conciliando(&mut self, ui: &mut Ui) {
        let mut sub = self.nome_conta();
        if !self.empresa.is_empty() {
            sub = format!("{} · {sub}", self.empresa);
        }
        sub += &format!(" · {} a {}", self.conc.ini.trim(), self.conc.fim.trim());
        let mut voltar = false;
        cabecalho(ui, "Conciliação Bancária", &sub, |ui| {
            voltar = ui
                .add(Botao::new("Voltar aos arquivos").estilo(Estilo::Contorno))
                .clicked();
        });
        if voltar {
            self.conc.conciliando = false;
            self.conc.gerar = None;
            return;
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            rotulo(ui, "Critérios:");
            criterios(ui, &mut self.conc.crit);
        });
        ui.add_space(8.0);
        // os painéis e os conciliados dividem a altura (com um mínimo; abaixo dele, rola)
        let livre = ui.available_height();
        let tabelas = (livre - 330.0).max(260.0);
        let (alto_p, alto_c) = ((tabelas * 0.58).max(150.0), (tabelas * 0.42).max(110.0));
        ScrollArea::vertical()
            .id_salt("conciliação em tela cheia")
            .auto_shrink([false, false])
            .show(ui, |ui| self.paineis(ui, alto_p, alto_c));
        self.janela_gerar(ui.ctx());
    }

    fn paineis(&mut self, ui: &mut Ui, alto: f32, alto_c: f32) {
        let Some(p) = &self.conc.p else { return };
        let (le, lr) = (p.livres_ext(), p.livres_raz());
        let (te, tr) = (p.soma_ext(&le), p.soma_raz(&lr));
        let se: Vec<usize> = self.conc.sel_ext.iter().copied().collect();
        let sr: Vec<usize> = self.conc.sel_raz.iter().copied().collect();
        let (sse, ssr) = (p.soma_ext(&se), p.soma_raz(&sr));
        let ext_l: Vec<[String; 5]> = le.iter().map(|&i| linha_ext(&p.ext[i])).collect();
        let raz_l: Vec<[String; 5]> = lr.iter().map(|&j| linha_raz(&p.raz[j])).collect();
        let marc = |sel: &BTreeSet<usize>, i: usize| sel.contains(&i);
        let metade = (ui.available_width() - 12.0) / 2.0;
        let mut clicou_e = None;
        let mut clicou_r = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(metade, alto + 70.0), |ui| {
                ui.vertical(|ui| {
                    rotulo(ui, "Lançamentos do extrato bancário");
                    let linhas: Vec<LinhaTabela> = le
                        .iter()
                        .zip(&ext_l)
                        .map(|(&i, v)| {
                            let s = marc(&self.conc.sel_ext, i);
                            (
                                if s { tema().info_tinta } else { tema().tinta },
                                s,
                                v.as_slice(),
                            )
                        })
                        .collect();
                    clicou_e = tabela(
                        ui,
                        "extrato sem par",
                        &[
                            ("Data", 86.0, false),
                            ("Histórico", (metade - 350.0).max(140.0), false),
                            ("Documento", 80.0, false),
                            ("Valor", 90.0, true),
                            ("Tipo", 32.0, false),
                        ],
                        &linhas,
                        None,
                        alto,
                    );
                    totais(ui, le.len(), te, se.len(), sse);
                });
            });
            ui.allocate_ui(vec2(metade, alto + 70.0), |ui| {
                ui.vertical(|ui| {
                    rotulo(ui, "Lançamentos contábeis");
                    let linhas: Vec<LinhaTabela> = lr
                        .iter()
                        .zip(&raz_l)
                        .map(|(&j, v)| {
                            let s = marc(&self.conc.sel_raz, j);
                            (
                                if s { tema().info_tinta } else { tema().tinta },
                                s,
                                v.as_slice(),
                            )
                        })
                        .collect();
                    clicou_r = tabela(
                        ui,
                        "contábeis sem par",
                        &[
                            ("Lote", 60.0, false),
                            ("Data", 86.0, false),
                            ("Histórico", (metade - 330.0).max(140.0), false),
                            ("Valor", 90.0, true),
                            ("Tipo", 32.0, false),
                        ],
                        &linhas,
                        None,
                        alto,
                    );
                    totais(ui, lr.len(), tr, sr.len(), ssr);
                });
            });
        });
        if let Some((k, _)) = clicou_e {
            let i = le[k];
            if !self.conc.sel_ext.remove(&i) {
                self.conc.sel_ext.insert(i);
            }
        }
        if let Some((k, _)) = clicou_r {
            let j = lr[k];
            if !self.conc.sel_raz.remove(&j) {
                self.conc.sel_raz.insert(j);
            }
        }
        // botões e a mensagem
        let (mut auto, mut manual, mut limpar, mut gerar) = (false, false, false, false);
        let tem_sel = !self.conc.sel_ext.is_empty() || !self.conc.sel_raz.is_empty();
        if let Some((t, tom)) = &self.conc.msg {
            aviso(ui, t, *tom);
        } else {
            nota(
                ui,
                "Clique nas linhas para marcar (um ou mais de cada lado, com a mesma soma) e use Conciliação manual.",
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                auto = ui
                    .add(Botao::new("Conciliação automática").estilo(Estilo::Primario))
                    .clicked();
                manual = ui
                    .add(
                        Botao::new("Conciliação manual")
                            .ativo(!self.conc.sel_ext.is_empty() && !self.conc.sel_raz.is_empty()),
                    )
                    .clicked();
                limpar = ui
                    .add(Botao::new("Limpar marcação").ativo(tem_sel))
                    .clicked();
            });
        });
        if auto {
            self.automatica();
        }
        if manual {
            self.manual();
        }
        if limpar {
            self.conc.sel_ext.clear();
            self.conc.sel_raz.clear();
        }
        ui.add_space(12.0);
        // conciliados
        let Some(p) = &self.conc.p else { return };
        let mut linhas_c: Vec<[String; 9]> = Vec::new();
        for par in &p.pares {
            let e: Vec<&Mov> = par.ext.iter().map(|&i| &p.ext[i]).collect();
            let r: Vec<&Mov> = par.raz.iter().map(|&j| &p.raz[j]).collect();
            let (de, he, doc, ve) = juntar(&e);
            let (dr, hr, _, vr) = juntar(&r);
            linhas_c.push([
                de,
                he,
                doc,
                brl(ve.abs()),
                tipo(ve).into(),
                dr,
                hr,
                brl(vr.abs()),
                if par.auto { "automática" } else { "manual" }.into(),
            ]);
        }
        for &i in &p.gerados {
            let m = &p.ext[i];
            let [d, h, doc, v, t] = linha_ext(m);
            linhas_c.push([
                d,
                h,
                doc,
                v,
                t,
                String::new(),
                "gerado no TXT de importação".into(),
                String::new(),
                "gerado".into(),
            ]);
        }
        let n_pares = p.pares.len();
        ui.horizontal(|ui| {
            rotulo(ui, "Lançamentos conciliados");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if !p.gerados.is_empty() {
                    selo_tom(
                        ui,
                        &format!("{} gerado(s) no TXT", p.gerados.len()),
                        Tom::Info,
                    );
                }
                selo_tom(ui, &format!("{n_pares} par(es)"), Tom::Ok);
            });
        });
        let linhas: Vec<LinhaTabela> = linhas_c
            .iter()
            .enumerate()
            .map(|(k, v)| {
                (
                    if k < n_pares {
                        tema().tinta
                    } else {
                        tema().info_tinta
                    },
                    false,
                    v.as_slice(),
                )
            })
            .collect();
        let w = ((ui.available_width() - 660.0) / 2.0).max(140.0);
        if let Some((k, _)) = tabela(
            ui,
            "lançamentos conciliados",
            &[
                ("Data", 86.0, false),
                ("Histórico do extrato", w, false),
                ("Documento", 80.0, false),
                ("Valor", 90.0, true),
                ("Tipo", 32.0, false),
                ("Data", 86.0, false),
                ("Histórico contábil", w, false),
                ("Valor", 90.0, true),
                ("Como", 80.0, false),
            ],
            &linhas,
            self.conc.par,
            alto_c,
        ) {
            self.conc.par = Some(k);
        }
        ui.add_space(6.0);
        let sobra = p.livres_ext().len();
        let (mut descon, mut abrir) = (false, false);
        nota(
            ui,
            "Os pares ficam gravados: ao abrir o mesmo período de novo, a conciliação volta como estava.",
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                abrir = ui
                    .add(
                        Botao::new(&format!("Gerar lançamentos ({sobra})"))
                            .estilo(Estilo::Primario)
                            .ativo(sobra > 0),
                    )
                    .clicked();
                descon = ui
                    .add(Botao::new("Desconciliar").ativo(self.conc.par.is_some()))
                    .clicked();
            });
        });
        if descon {
            self.desconciliar();
        }
        if abrir {
            gerar = true;
        }
        if gerar {
            self.abrir_gerar();
        }
    }

    fn janela_gerar(&mut self, ctx: &egui::Context) {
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
fn criterios(ui: &mut Ui, c: &mut Criterios) {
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

fn totais(ui: &mut Ui, n: usize, total: f64, n_sel: usize, sel: f64) {
    // sem o "-0,00" da soma em ponto flutuante
    let brl = |v: f64| brl(if v.abs() < 0.005 { 0.0 } else { v });
    ui.horizontal(|ui| {
        let mut t = format!("{n} sem par · total {}", brl(total));
        if n_sel > 0 {
            t += &format!(" · marcados {n_sel}: {}", brl(sel));
        }
        ui.label(RichText::new(t).font(fonte("corpo_m")).color(tema().tinta));
    });
}
