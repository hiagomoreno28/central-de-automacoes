//! Tela da empresa (redesenho, fase 2): as empresas em abas no topo, o cabeçalho com o andamento do mês,
//! "Cada tarefa, mês a mês" (as tarefas da empresa nas últimas seis competências, coloridas pela situação;
//! clicar numa casa abre a tarefa no Mês) e, ao lado, o que está aberto no mês e os dados rápidos.

use super::mes::{cartao, cores_situacao, ddmm, selo, texto, MESES};
use super::{cabecalho, plural};
use crate::{Central, Tela};
use chrono::Local;
use eframe::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    UiBuilder,
};
use nucleo::central;
use nucleo::fechamento::{self, Depto, Situacao, Tarefa, Tipo};
use serde_json::{Map, Value};
use std::path::Path;
use std::time::{Duration, Instant};
use visual::{
    cor_depto, fonte, medir, Botao, APAGADO, AZUL, ELEVADO, ERRO, LINHA, PAINEL, SOBRE, SUTIL,
    TINTA, TRILHO, TRILHO_APAGADO, TRILHO_SUTIL, TRILHO_TINTA,
};

/// competências mostradas na grade (a do Mês e as anteriores)
const MESES_GRADE: i32 = 6;
const RELER: Duration = Duration::from_secs(15);

/// As tarefas da empresa em cada competência da grade, da mais antiga para a do Mês.
pub(crate) struct Historia {
    empresa: String,
    competencia: String,
    lido: Instant,
    meses: Vec<(String, Vec<Tarefa>)>,
}

fn mes_curto(comp: &str) -> String {
    match fechamento::ano_mes(comp) {
        Some((a, m)) => format!(
            "{} {:02}",
            MESES[m as usize - 1][..3].to_lowercase(),
            a % 100
        ),
        None => comp.to_string(),
    }
}

impl Central {
    fn ler_historia(&self, emp: usize) -> Historia {
        let base = self.base.clone().unwrap_or_default();
        let regs = central::registros(&base.join("central_historico.json"));
        let historicos: Map<String, Value> = self
            .cat
            .iter()
            .map(|(k, a)| (k.clone(), Value::Object(central::historico_da(&base, a))))
            .collect();
        let (modelo, _) = fechamento::ler_modelo(&base);
        let empresas = std::slice::from_ref(&self.empresas[emp]);
        let meses = (0..MESES_GRADE)
            .rev()
            .map(|k| {
                let comp = central::mudar_competencia(&self.competencia, -k);
                let marcacoes = fechamento::marcacoes(&base, &comp);
                let tarefas = fechamento::tarefas(&fechamento::Fontes {
                    empresas,
                    cat: &self.cat,
                    modelo: &modelo,
                    comp: &comp,
                    regs: &regs,
                    historicos: &historicos,
                    marcacoes: &marcacoes,
                });
                (comp, tarefas)
            })
            .collect();
        Historia {
            empresa: self.empresas[emp].nome.clone(),
            competencia: self.competencia.clone(),
            lido: Instant::now(),
            meses,
        }
    }

    pub(crate) fn tela_empresa(&mut self, ui: &mut Ui, emp: usize) {
        let sem_janela = self.avisos.is_empty() && self.validacao.is_none() && self.ficha.is_none();
        if sem_janela && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.ir(Tela::Empresas);
            return;
        }
        let nome = self.empresas[emp].nome.clone();
        let velha = self.historia.as_ref().is_none_or(|h| {
            h.empresa != nome || h.competencia != self.competencia || h.lido.elapsed() > RELER
        });
        if velha {
            self.historia = Some(self.ler_historia(emp));
        }
        let hist = self.historia.take().expect("lida acima");
        let mut ir_para: Option<Tela> = None;
        let mut no_mes: Option<(String, String)> = None;
        let mut abrir: Option<String> = None;

        egui_scroll(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            if self.voltar_ui(ui) {
                ir_para = Some(Tela::Empresas);
            }
            ui.add_space(12.0);
            if let Some(i) = self.abas_empresas(ui, emp) {
                ir_para = Some(Tela::Empresa(i));
            }
            ui.add_space(16.0);
            self.cabecalho_empresa(ui, emp, &hist);
            ui.add_space(18.0);
            let largura = ui.available_width();
            let lado = (largura * 0.32).clamp(260.0, 340.0);
            let estreita = largura < 820.0;
            let principal_w = if estreita {
                largura
            } else {
                largura - lado - 18.0
            };
            let topo = ui.cursor().top();
            let x0 = ui.max_rect().left();
            let r_grade = Rect::from_min_size(pos2(x0, topo), vec2(principal_w, 0.0));
            let mut sub = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(r_grade.min, vec2(principal_w, 4000.0))),
            );
            let h_grade = self.grade_meses(&mut sub, &hist, &mut no_mes, &mut abrir);
            let (r_lado, h_lado) = if estreita {
                let r = Rect::from_min_size(pos2(x0, topo + h_grade + 18.0), vec2(largura, 4000.0));
                (r, 0.0)
            } else {
                (
                    Rect::from_min_size(pos2(x0 + principal_w + 18.0, topo), vec2(lado, 4000.0)),
                    0.0,
                )
            };
            let mut sub = ui.new_child(UiBuilder::new().max_rect(r_lado));
            let h = h_lado + self.lado_empresa(&mut sub, emp, &hist, &mut no_mes);
            let fim = if estreita {
                topo + h_grade + 18.0 + h
            } else {
                topo + h_grade.max(h)
            };
            ui.allocate_exact_size(vec2(largura, fim - topo + 8.0), Sense::hover());
        });

        self.historia = Some(hist);
        if let Some(a) = abrir {
            self.executar(&a, emp);
        } else if let Some((comp, chave)) = no_mes {
            self.abrir_no_mes(&comp, &nome, &chave);
        } else if let Some(t) = ir_para {
            self.ir(t);
        }
    }

    /// As empresas como abas (nome · feitas/total do mês); devolve a clicada.
    fn abas_empresas(&self, ui: &mut Ui, atual: usize) -> Option<usize> {
        let mut clicada = None;
        let tarefas = self.mes.as_ref().map(|d| d.tarefas()).unwrap_or(&[]);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (i, e) in self.empresas.iter().enumerate() {
                let doas: Vec<&Tarefa> = tarefas.iter().filter(|t| t.empresa == e.nome).collect();
                let feitas = doas
                    .iter()
                    .filter(|t| t.situacao == Situacao::Feita)
                    .count();
                let erro = doas.iter().any(|t| t.situacao == Situacao::Erro);
                let txt = if doas.is_empty() {
                    e.nome.clone()
                } else {
                    format!("{} · {feitas}/{}", e.nome, doas.len())
                };
                let f = fonte("legenda_m");
                let w = medir(ui, &txt, f.clone(), f32::INFINITY).x
                    + 28.0
                    + if erro { 12.0 } else { 0.0 };
                let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                let p = ui.painter();
                let on = i == atual;
                if on {
                    p.rect_filled(r, 16.0, TRILHO);
                } else {
                    p.rect_filled(r, 16.0, if resp.hovered() { SOBRE } else { ELEVADO });
                }
                p.text(
                    pos2(r.left() + 14.0, r.center().y),
                    Align2::LEFT_CENTER,
                    &txt,
                    f,
                    if on { TRILHO_TINTA } else { TINTA },
                );
                if erro {
                    p.circle_filled(pos2(r.right() - 14.0, r.center().y), 4.0, visual::VERMELHO);
                }
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !on {
                    clicada = Some(i);
                }
            }
        });
        clicada
    }

    fn cabecalho_empresa(&mut self, ui: &mut Ui, emp: usize, hist: &Historia) {
        let e = self.empresas[emp].clone();
        let (feitas, total) = hist
            .meses
            .last()
            .map(|(_, t)| fechamento::contagem(t, None))
            .unwrap_or((0, 0));
        let mes = hist
            .meses
            .last()
            .map(|(c, _)| c.clone())
            .unwrap_or_default();
        let sub = format!(
            "{} por mês · {feitas} de {total} feitas em {}",
            plural(total, "tarefa", "tarefas"),
            super::mes::nome_mes(&mes).to_lowercase()
        );
        let (mut pasta, mut validar, mut ficha) = (false, false, false);
        cabecalho(ui, &e.nome, &sub, |ui| {
            if !e.pasta.is_empty() {
                pasta = ui.add(Botao::new("Pasta da empresa")).clicked();
            }
            if e.cadastro.is_some() {
                validar = ui.add(Botao::new("Validar")).clicked();
                ficha = ui.add(Botao::new("Cadastro")).clicked();
            }
        });
        if pasta {
            self.abrir_pasta(&e.pasta);
        }
        if validar {
            self.validar(Some(emp));
        }
        if ficha {
            self.abrir_ficha(Some(emp));
        }
        let aviso = |ui: &mut Ui, t: &str, cor: Color32| {
            ui.add_space(10.0);
            ui.label(RichText::new(t).font(fonte("corpo")).color(cor));
        };
        if !e.pasta.is_empty() && !Path::new(&e.pasta).is_dir() {
            aviso(
                ui,
                "Pasta da empresa não encontrada: as automações abrem sem ela.",
                ERRO,
            );
        }
        let faltam: Vec<&str> = e
            .automacoes
            .iter()
            .filter(|a| !self.cat.contains_key(*a))
            .map(String::as_str)
            .collect();
        if !faltam.is_empty() {
            aviso(
                ui,
                &format!("Não estão no catálogo: {}", faltam.join(", ")),
                ERRO,
            );
        }
        if !e.automacoes.iter().any(|a| self.cat.contains_key(a)) {
            aviso(
                ui,
                "Nenhuma automação ligada para esta empresa (\"automacoes\" no empresa.json do cadastro).",
                APAGADO,
            );
        }
    }

    /// "Cada tarefa, mês a mês"; devolve a altura usada.
    fn grade_meses(
        &self,
        ui: &mut Ui,
        hist: &Historia,
        no_mes: &mut Option<(String, String)>,
        abrir: &mut Option<String>,
    ) -> f32 {
        let Some((_, atuais)) = hist.meses.last() else {
            return 0.0;
        };
        let w = ui.available_width();
        let linhas: Vec<(Option<Depto>, Option<&Tarefa>)> = {
            let mut l = Vec::new();
            for d in Depto::TODOS {
                let doas: Vec<&Tarefa> = atuais.iter().filter(|t| t.depto == d).collect();
                if doas.is_empty() {
                    continue;
                }
                l.push((Some(d), None));
                l.extend(doas.into_iter().map(|t| (None, Some(t))));
            }
            l
        };
        let alt_linha = 34.0;
        let alt_depto = 28.0;
        let corpo: f32 = linhas
            .iter()
            .map(|(d, _)| if d.is_some() { alt_depto } else { alt_linha })
            .sum();
        let alto = 18.0 + 24.0 + 16.0 + 26.0 + corpo + 30.0 + 18.0;
        let (r, _) = ui.allocate_exact_size(vec2(w, alto), Sense::hover());
        let d = cartao(ui, r);
        let p = ui.painter().clone();
        p.text(
            d.min,
            Align2::LEFT_TOP,
            "Cada tarefa, mês a mês",
            fonte("nav"),
            TINTA,
        );
        let col_nome = (d.width() * 0.34).clamp(170.0, 260.0);
        let col_abrir = 84.0;
        let x_meses = d.left() + col_nome;
        let w_mes = (d.width() - col_nome - col_abrir) / MESES_GRADE as f32;
        let mut y = d.top() + 24.0 + 16.0;
        for (i, (comp, _)) in hist.meses.iter().enumerate() {
            let atual = i + 1 == hist.meses.len();
            p.text(
                pos2(x_meses + (i as f32 + 0.5) * w_mes, y + 10.0),
                Align2::CENTER_CENTER,
                mes_curto(comp),
                if atual {
                    fonte("legenda_m")
                } else {
                    fonte("legenda")
                },
                if atual { TINTA } else { SUTIL },
            );
        }
        y += 26.0;
        for (dep, tarefa) in &linhas {
            if let Some(dep) = dep {
                let (forte, _, _) = cor_depto(dep.nome());
                p.text(
                    pos2(d.left(), y + alt_depto / 2.0 + 2.0),
                    Align2::LEFT_CENTER,
                    dep.nome(),
                    fonte("legenda_m"),
                    forte,
                );
                p.line_segment(
                    [
                        pos2(
                            d.left()
                                + medir(ui, dep.nome(), fonte("legenda_m"), f32::INFINITY).x
                                + 10.0,
                            y + alt_depto / 2.0 + 2.0,
                        ),
                        pos2(d.right(), y + alt_depto / 2.0 + 2.0),
                    ],
                    Stroke::new(1.0, LINHA),
                );
                y += alt_depto;
                continue;
            }
            let t = tarefa.expect("linha de tarefa");
            texto(
                ui,
                pos2(d.left(), y + 8.0),
                &t.nome,
                fonte("corpo"),
                TINTA,
                col_nome - 12.0,
                1,
            );
            for (i, (comp, tarefas)) in hist.meses.iter().enumerate() {
                let cel = Rect::from_min_size(
                    pos2(x_meses + i as f32 * w_mes + 3.0, y + 4.0),
                    vec2(w_mes - 6.0, alt_linha - 8.0),
                );
                let Some(tm) = tarefas.iter().find(|x| x.chave == t.chave) else {
                    p.rect_stroke(cel, 7.0, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                    continue;
                };
                let (fundo, tinta, forte) = cores_situacao(tm.situacao);
                let resp = ui
                    .interact(
                        cel,
                        ui.scope_id().with(("cel", &t.chave, i)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("{} · {}", mes_curto(comp), tm.situacao.nome()));
                let cor = match tm.situacao {
                    Situacao::AFazer => PAINEL,
                    Situacao::Feita => forte,
                    _ => fundo,
                };
                p.rect_filled(cel, 7.0, cor);
                if resp.hovered() {
                    p.rect_stroke(cel, 7.0, Stroke::new(2.0, AZUL), StrokeKind::Inside);
                }
                let marca = match tm.situacao {
                    Situacao::Feita => String::new(),
                    Situacao::Erro => "!".to_string(),
                    Situacao::Aguardando => "...".to_string(),
                    Situacao::Andamento if tm.tipo == Tipo::Checklist => {
                        let n = tm.itens.iter().filter(|(_, m)| *m).count();
                        format!("{n}/{}", tm.itens.len())
                    }
                    Situacao::Andamento => "•".to_string(),
                    Situacao::AFazer => String::new(),
                };
                if !marca.is_empty() {
                    p.text(
                        cel.center(),
                        Align2::CENTER_CENTER,
                        marca,
                        fonte("legenda_m"),
                        if tm.situacao == Situacao::Feita {
                            TRILHO_TINTA
                        } else {
                            tinta
                        },
                    );
                }
                if tm.situacao == Situacao::Feita {
                    visual::icone(
                        &p,
                        "check",
                        cel.center() - vec2(8.0, 8.0),
                        16.0,
                        TRILHO_TINTA,
                    );
                }
                if resp.clicked() {
                    *no_mes = Some((comp.clone(), t.chave.clone()));
                }
            }
            if let Tipo::Automacao(aut) = &t.tipo {
                let chave = (aut.clone(), t.empresa.clone());
                let aberta = self.abertas.iter().any(|a| a.chave == chave);
                let txt = if aberta { "Ir para" } else { "Abrir" };
                let b = Rect::from_min_size(
                    pos2(d.right() - col_abrir + 12.0, y + 4.0),
                    vec2(col_abrir - 12.0, alt_linha - 8.0),
                );
                let resp = ui
                    .interact(b, ui.scope_id().with(("abrir", &t.chave)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if resp.hovered() {
                    p.rect_filled(b, 8.0, SOBRE);
                }
                p.rect_stroke(b, 8.0, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                p.text(
                    b.center(),
                    Align2::CENTER_CENTER,
                    format!("{txt} ↗"),
                    fonte("legenda_m"),
                    TINTA,
                );
                if resp.clicked() {
                    *abrir = Some(aut.clone());
                }
            }
            y += alt_linha;
        }
        // legenda
        let mut x = d.left();
        let ly = y + 16.0;
        for s in Situacao::TODAS {
            let (fundo, _, forte) = cores_situacao(s);
            let c = match s {
                Situacao::AFazer => PAINEL,
                Situacao::Feita => forte,
                _ => fundo,
            };
            p.rect_filled(
                Rect::from_min_size(pos2(x, ly - 6.0), vec2(12.0, 12.0)),
                3.0,
                c,
            );
            x += 16.0;
            let wt = medir(ui, s.nome(), fonte("contagem"), f32::INFINITY).x;
            p.text(
                pos2(x, ly),
                Align2::LEFT_CENTER,
                s.nome().to_lowercase(),
                fonte("contagem"),
                APAGADO,
            );
            x += wt + 14.0;
        }
        p.text(
            pos2(d.right(), ly),
            Align2::RIGHT_CENTER,
            "clique numa casa para abrir a tarefa no Mês",
            fonte("contagem"),
            SUTIL,
        );
        alto
    }

    /// Coluna da direita: o que está aberto no mês e os dados rápidos; devolve a altura usada.
    fn lado_empresa(
        &self,
        ui: &mut Ui,
        emp: usize,
        hist: &Historia,
        no_mes: &mut Option<(String, String)>,
    ) -> f32 {
        let e = &self.empresas[emp];
        let w = ui.available_width();
        let Some((comp, tarefas)) = hist.meses.last() else {
            return 0.0;
        };
        let hoje = Local::now().date_naive();
        let abertas: Vec<&Tarefa> = tarefas
            .iter()
            .filter(|t| t.situacao != Situacao::Feita)
            .collect();
        let mostrar = abertas.len().min(8);
        let alto1 = 18.0
            + 22.0
            + 10.0
            + mostrar as f32 * 50.0
            + if abertas.len() > mostrar { 22.0 } else { 0.0 }
            + 18.0
            + if abertas.is_empty() { 24.0 } else { 0.0 };
        let (r, _) = ui.allocate_exact_size(vec2(w, alto1), Sense::hover());
        let d = cartao(ui, r);
        let p = ui.painter().clone();
        p.text(
            d.min,
            Align2::LEFT_TOP,
            "Em aberto neste mês",
            fonte("nav"),
            TINTA,
        );
        p.text(
            pos2(d.right(), d.top() + 2.0),
            Align2::RIGHT_TOP,
            abertas.len().to_string(),
            fonte("legenda_m"),
            SUTIL,
        );
        let mut y = d.top() + 32.0;
        if abertas.is_empty() {
            p.text(
                pos2(d.left(), y + 8.0),
                Align2::LEFT_CENTER,
                "Tudo feito.",
                fonte("corpo"),
                visual::POSITIVO,
            );
        }
        for t in abertas.iter().take(mostrar) {
            let linha = Rect::from_min_size(pos2(d.left() - 8.0, y), vec2(d.width() + 16.0, 46.0));
            let resp = ui
                .interact(
                    linha,
                    ui.scope_id().with(("aberta", &t.chave)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.hovered() {
                p.rect_filled(linha, 10.0, SOBRE);
            }
            let (fundo, tinta, _) = cores_situacao(t.situacao);
            let ws = selo(
                ui,
                pos2(
                    d.right()
                        - medir(ui, t.situacao.nome(), fonte("contagem"), f32::INFINITY).x
                        - 12.0,
                    y + 4.0,
                ),
                t.situacao.nome(),
                fundo,
                tinta,
            );
            texto(
                ui,
                pos2(d.left(), y + 4.0),
                &t.nome,
                fonte("corpo_m"),
                TINTA,
                d.width() - ws - 8.0,
                1,
            );
            let detalhe = if !t.motivo.is_empty() {
                t.motivo.clone()
            } else if t.automatica && !t.visto.is_empty() {
                t.visto.clone()
            } else {
                match fechamento::prazo(t.depto, comp).limite {
                    Some(l) if l < hoje => format!("{} · venceu {}", t.depto.nome(), ddmm(l)),
                    Some(l) => format!("{} · até {}", t.depto.nome(), ddmm(l)),
                    None => format!("{} · depende da apuração", t.depto.nome()),
                }
            };
            texto(
                ui,
                pos2(d.left(), y + 24.0),
                &detalhe,
                fonte("legenda"),
                APAGADO,
                d.width(),
                1,
            );
            if resp.clicked() {
                *no_mes = Some((comp.clone(), t.chave.clone()));
            }
            y += 50.0;
        }
        if abertas.len() > mostrar {
            p.text(
                pos2(d.left(), y + 8.0),
                Align2::LEFT_CENTER,
                format!("+ {} no Mês", abertas.len() - mostrar),
                fonte("legenda"),
                APAGADO,
            );
        }

        // dados rápidos, no cartão escuro
        ui.add_space(18.0);
        let pasta = if e.pasta.is_empty() {
            "[sem pasta no cadastro]".to_string()
        } else {
            e.pasta.clone()
        };
        let ligadas = e
            .automacoes
            .iter()
            .filter(|a| self.cat.contains_key(*a))
            .count();
        let checklists = tarefas.iter().filter(|t| t.tipo == Tipo::Checklist).count();
        let itens = [
            ("Pasta", pasta),
            ("Automações", plural(ligadas, "ligada", "ligadas")),
            ("Checklists", plural(checklists, "por mês", "por mês")),
            (
                "Cadastro",
                if e.cadastro.is_some() {
                    "no cadastro/".to_string()
                } else {
                    "só no central.json".to_string()
                },
            ),
        ];
        let alturas: Vec<f32> = itens
            .iter()
            .map(|(_, v)| medir(ui, v, fonte("legenda"), w - 36.0).y)
            .collect();
        let alto2 = 18.0 + 22.0 + 6.0 + alturas.iter().map(|h| h + 26.0).sum::<f32>() + 14.0;
        let (r2, _) = ui.allocate_exact_size(vec2(w, alto2), Sense::hover());
        p.rect_filled(r2, 18.0, TRILHO);
        let d2 = r2.shrink(18.0);
        p.text(
            d2.min,
            Align2::LEFT_TOP,
            "Dados rápidos",
            fonte("nav"),
            TRILHO_TINTA,
        );
        let mut y = d2.top() + 30.0;
        for ((k, v), h) in itens.iter().zip(alturas) {
            p.text(
                pos2(d2.left(), y),
                Align2::LEFT_TOP,
                *k,
                fonte("contagem"),
                TRILHO_SUTIL,
            );
            texto(
                ui,
                pos2(d2.left(), y + 16.0),
                v,
                fonte("legenda"),
                TRILHO_APAGADO,
                d2.width(),
                4,
            );
            y += h + 26.0;
        }
        alto1 + 18.0 + alto2
    }
}

fn egui_scroll(ui: &mut Ui, conteudo: impl FnOnce(&mut Ui)) {
    eframe::egui::ScrollArea::vertical()
        .id_salt("empresa")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 14.0);
            conteudo(ui);
        });
}
