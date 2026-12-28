//! Análise (redesenho, fase 4): Prazos (previsão do fechamento pelo ritmo do mês), Gargalos (onde o tempo das
//! tarefas vai: trabalho, espera, erro; quem você espera agora; o que se repete) e Comparar (as empresas lado a
//! lado). Tudo sai das marcações do `fechamento/MM-AAAA.json` (`eventos`); sem marcações, as telas dizem que
//! ainda não há histórico em vez de inventar números.

use super::mes::{atrasada, cartao, cores_situacao, ddmm, nome_mes, selo, texto};
use crate::{Central, Tela};
use chrono::{Datelike, Duration as Dias, Local, NaiveDate, NaiveDateTime};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};
use nucleo::central;
use nucleo::fechamento::{self, Depto, Previsao, Rumo, Situacao, Tarefa, Tipo};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use visual::{cor_depto, fonte, medir, tema};

const MESES_ANALISE: i32 = 6;
const RELER: Duration = Duration::from_secs(15);

/// As tarefas de todas as empresas nas últimas competências (da mais antiga para a do Mês).
pub(crate) struct Meses {
    competencia: String,
    lido: Instant,
    meses: Vec<(String, Vec<Tarefa>)>,
}

impl Meses {
    pub(super) fn meses(&self) -> &[(String, Vec<Tarefa>)] {
        &self.meses
    }
}

/// Qual das três telas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Qual {
    Gargalos,
    Prazos,
    Comparar,
}

pub(super) enum Ir {
    Tela(Qual),
    Tarefa(String, String, String),
    Empresa(String),
}

fn um_decimal(x: f64) -> String {
    format!("{x:.1}").replace('.', ",")
}

impl Central {
    fn ler_meses(&self) -> Meses {
        let base = self.base.clone().unwrap_or_default();
        let regs = central::registros(&base.join("central_historico.json"));
        let historicos: Map<String, Value> = self
            .cat
            .iter()
            .map(|(k, a)| (k.clone(), Value::Object(central::historico_da(&base, a))))
            .collect();
        let (modelo, _) = fechamento::ler_modelo(&base);
        let meses = (0..MESES_ANALISE)
            .rev()
            .map(|k| {
                let comp = central::mudar_competencia(&self.competencia, -k);
                let marcacoes = fechamento::marcacoes(&base, &comp);
                let tarefas = fechamento::tarefas(&fechamento::Fontes {
                    empresas: &self.empresas,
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
        Meses {
            competencia: self.competencia.clone(),
            lido: Instant::now(),
            meses,
        }
    }

    pub(crate) fn tela_analise(&mut self, ui: &mut Ui, qual: Qual) {
        let velho = self
            .analise
            .as_ref()
            .is_none_or(|m| m.competencia != self.competencia || m.lido.elapsed() > RELER);
        if velho {
            self.analise = Some(self.ler_meses());
        }
        let m = self.analise.take().expect("lido acima");
        let agora = Local::now().naive_local();
        let mut ir = None;
        egui::ScrollArea::vertical()
            .id_salt(("analise", qual as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                match qual {
                    Qual::Prazos => prazos(ui, &m, agora, &mut ir),
                    Qual::Gargalos => super::gargalos::gargalos(ui, &m, agora, &mut ir),
                    Qual::Comparar => comparar(ui, &m, agora, &mut ir),
                }
                ui.add_space(12.0);
            });
        self.analise = Some(m);
        match ir {
            Some(Ir::Tela(q)) => self.ir(Tela::Analise(q)),
            Some(Ir::Tarefa(comp, emp, chave)) => self.abrir_no_mes(&comp, &emp, &chave),
            Some(Ir::Empresa(nome)) => {
                if let Some(i) = self.empresas.iter().position(|e| e.nome == nome) {
                    self.ir(Tela::Empresa(i));
                }
            }
            None => {}
        }
    }
}

// ---------------------------------------------------------------- peças

/// Cartão do topo: abas das três telas, legenda, título e os números à direita.
fn heroi(
    ui: &mut Ui,
    qual: Qual,
    legenda: &str,
    titulo: &str,
    numeros: &[(String, String, Color32)],
    ir: &mut Option<Ir>,
) {
    let w = ui.available_width();
    let col_num = if numeros.is_empty() {
        0.0
    } else {
        (w * 0.36).clamp(260.0, 420.0)
    };
    let w_titulo = w - col_num - 56.0;
    let f_titulo = egui::FontId::new(28.0, egui::FontFamily::Name(visual::MEDIO.into()));
    let h_titulo = medir(ui, titulo, f_titulo.clone(), w_titulo).y;
    let alto = 24.0 + 32.0 + 18.0 + 20.0 + h_titulo + 26.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, alto), Sense::hover());
    let p = ui.painter().clone();
    cartao(ui, r);
    // abas
    let mut x = r.left() + 24.0;
    let y = r.top() + 24.0;
    let caixa_w: f32 = ["Gargalos", "Prazos", "Comparar"]
        .iter()
        .map(|t| medir(ui, t, fonte("legenda_m"), f32::INFINITY).x + 24.0 + 4.0)
        .sum::<f32>()
        + 4.0;
    p.rect_filled(
        Rect::from_min_size(pos2(x, y), vec2(caixa_w, 32.0)),
        11.0,
        tema().painel,
    );
    x += 4.0;
    for (q, t) in [
        (Qual::Gargalos, "Gargalos"),
        (Qual::Prazos, "Prazos"),
        (Qual::Comparar, "Comparar"),
    ] {
        let tw = medir(ui, t, fonte("legenda_m"), f32::INFINITY).x + 24.0;
        let b = Rect::from_min_size(pos2(x, y + 4.0), vec2(tw, 24.0));
        let resp = ui
            .interact(b, ui.scope_id().with(("aba_analise", t)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if q == qual {
            p.rect_filled(b, 8.0, tema().marcado);
        }
        p.text(
            b.center(),
            Align2::CENTER_CENTER,
            t,
            fonte("legenda_m"),
            if q == qual || resp.hovered() {
                tema().tinta
            } else {
                tema().apagado
            },
        );
        if resp.clicked() && q != qual {
            *ir = Some(Ir::Tela(q));
        }
        x += tw + 4.0;
    }
    let yl = y + 32.0 + 18.0;
    p.text(
        pos2(r.left() + 28.0, yl),
        Align2::LEFT_TOP,
        legenda,
        fonte("corpo"),
        tema().sutil,
    );
    texto(
        ui,
        pos2(r.left() + 28.0, yl + 22.0),
        titulo,
        f_titulo,
        tema().tinta,
        w_titulo,
        4,
    );
    // números
    if !numeros.is_empty() {
        let n = numeros.len() as f32;
        let cw = (col_num - 28.0) / n;
        for (i, (v, rot, cor)) in numeros.iter().enumerate() {
            let x = r.right() - col_num + i as f32 * cw;
            let base = r.bottom() - 26.0;
            p.text(
                pos2(x, base - 20.0),
                Align2::LEFT_BOTTOM,
                v,
                egui::FontId::new(34.0, egui::FontFamily::Name(visual::MEDIO.into())),
                *cor,
            );
            texto(
                ui,
                pos2(x, base - 16.0),
                rot,
                fonte("legenda"),
                tema().sutil,
                cw - 8.0,
                2,
            );
        }
    }
}

/// Cartão com título (e legenda à direita do título); devolve a área de dentro abaixo do título.
fn cartao_titulo(ui: &mut Ui, w: f32, alto: f32, titulo: &str, legenda: &str) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(w, alto), Sense::hover());
    let d = cartao(ui, r);
    let p = ui.painter();
    p.text(d.min, Align2::LEFT_TOP, titulo, fonte("nav"), tema().tinta);
    if !legenda.is_empty() {
        let tw = medir(ui, titulo, fonte("nav"), f32::INFINITY).x;
        p.text(
            pos2(d.left() + tw + 12.0, d.top() + 3.0),
            Align2::LEFT_TOP,
            legenda,
            fonte("legenda"),
            tema().sutil,
        );
    }
    Rect::from_min_max(pos2(d.left(), d.top() + 30.0), d.max)
}

fn vazio(ui: &mut Ui, w: f32, titulo: &str, texto_: &str) {
    let alto = 18.0 + 30.0 + medir(ui, texto_, fonte("corpo"), w - 36.0).y + 18.0;
    let d = cartao_titulo(ui, w, alto, titulo, "");
    texto(
        ui,
        d.min,
        texto_,
        fonte("corpo"),
        tema().apagado,
        d.width(),
        6,
    );
}

/// Linha clicável (hover em `SOBRE`); devolve se foi clicada.
fn linha_clicavel(ui: &Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> bool {
    let resp = ui
        .interact(r, ui.scope_id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(r, 10.0, tema().sobre);
    }
    resp.clicked()
}

/// Barra empilhada trabalho (jade) / espera (âmbar) / erro (vermelho), escala `max` dias.
fn barra_tempo(ui: &Ui, r: Rect, v: [f64; 3], max: f64) {
    let p = ui.painter();
    let mut x = r.left();
    for (val, cor) in v.iter().zip([tema().acento, tema().ambar, tema().vermelho]) {
        if *val <= 0.0 {
            continue;
        }
        let w = (r.width() * (*val / max) as f32).max(3.0);
        p.rect_filled(
            Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height())),
            4.0,
            cor,
        );
        x += w + 2.0;
    }
}

fn legenda_tempo(ui: &Ui, pos: egui::Pos2) {
    let mut x = pos.x;
    for (t, c) in [
        ("trabalho", tema().acento),
        ("espera", tema().ambar),
        ("erro", tema().vermelho),
    ] {
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(x, pos.y - 5.0), vec2(10.0, 10.0)),
            2.0,
            c,
        );
        x += 14.0;
        ui.painter().text(
            pos2(x, pos.y),
            Align2::LEFT_CENTER,
            t,
            fonte("contagem"),
            tema().apagado,
        );
        x += medir(ui, t, fonte("contagem"), f32::INFINITY).x + 12.0;
    }
}

/// Média de dias por tarefa em andamento, aguardando e com erro, das tarefas com alguma marcação.
fn tempo_medio<'a>(
    tarefas: impl Iterator<Item = &'a Tarefa>,
    agora: NaiveDateTime,
) -> Option<[f64; 3]> {
    let mut soma = [0.0; 3];
    let mut n = 0usize;
    for t in tarefas.filter(|t| !t.eventos.is_empty()) {
        n += 1;
        for (s, d) in fechamento::tempo_por_situacao(t, agora) {
            match s {
                Situacao::Andamento | Situacao::AFazer => soma[0] += d,
                Situacao::Aguardando => soma[1] += d,
                Situacao::Erro => soma[2] += d,
                Situacao::Feita => {}
            }
        }
    }
    (n > 0).then(|| soma.map(|s| s / n as f64))
}

// ---------------------------------------------------------------- Prazos

fn com_artigo(d: Depto) -> String {
    let artigo = match d {
        Depto::Folha => "a",
        Depto::Impostos => "os",
        Depto::Balancete | Depto::Fiscal => "o",
    };
    format!("{artigo} {}", d.nome())
}

/// A previsão do mês em uma frase: o departamento que passa do prazo, o que passa da meta ou tudo certo.
pub(super) fn titulo_previsao(
    prev: &[Previsao],
    comp: &str,
    feitas: usize,
    total: usize,
) -> String {
    let atrasa = prev.iter().find(|p| matches!(p.rumo, Rumo::Atrasa(_)));
    let depois = prev.iter().find(|p| p.rumo == Rumo::DepoisDaMeta);
    let sem_ritmo = prev.iter().any(|p| p.rumo == Rumo::SemRitmo);
    match (atrasa, depois) {
        (Some(p), _) => {
            let Rumo::Atrasa(n) = p.rumo else {
                unreachable!()
            };
            format!(
                "No ritmo atual, {} fecha em {}, {} depois do prazo",
                com_artigo(p.depto),
                p.data.map(ddmm).unwrap_or_default(),
                if n == 1 {
                    "um dia útil".to_string()
                } else {
                    format!("{n} dias úteis")
                }
            )
        }
        _ if sem_ritmo => format!(
            "Ainda sem ritmo para prever: nenhuma tarefa de {} foi marcada como feita neste mês",
            nome_mes(comp).to_lowercase()
        ),
        (None, Some(p)) => format!(
            "No ritmo atual, tudo fecha no limite; {} passa da meta e fecha em {}",
            com_artigo(p.depto),
            p.data.map(ddmm).unwrap_or_default()
        ),
        (None, None) if feitas == total => "Tudo feito nesta competência".to_string(),
        (None, None) => "No ritmo atual, tudo fecha dentro da meta".to_string(),
    }
}

fn prazos(ui: &mut Ui, m: &Meses, agora: NaiveDateTime, ir: &mut Option<Ir>) {
    let hoje = agora.date();
    let Some((comp, tarefas)) = m.meses.last() else {
        return;
    };
    let (ritmo, prev) = fechamento::previsao(tarefas, comp, hoje);
    let (feitas, total) = fechamento::contagem(tarefas, None);
    let titulo = titulo_previsao(&prev, comp, feitas, total);
    let fim = prev.iter().filter_map(|p| p.data).max();
    let risco = prev
        .iter()
        .filter(|p| matches!(p.rumo, Rumo::Atrasa(_)))
        .count();
    let numeros = vec![
        (
            (total - feitas).to_string(),
            format!("tarefas abertas de {total}"),
            tema().tinta,
        ),
        (
            fim.map(ddmm).unwrap_or_else(|| "—".into()),
            "fim previsto".to_string(),
            tema().acento,
        ),
        (
            risco.to_string(),
            if risco == 1 {
                "prazo em risco".into()
            } else {
                "prazos em risco".into()
            },
            if risco > 0 {
                tema().vermelho_tinta
            } else {
                tema().tinta
            },
        ),
    ];
    heroi(
        ui,
        Qual::Prazos,
        &format!(
            "Previsão do fechamento · competência {comp} · ritmo de {} tarefas por dia útil",
            um_decimal(ritmo)
        ),
        &titulo,
        &numeros,
        ir,
    );
    ui.add_space(18.0);
    let w = ui.available_width();
    queima_ui(ui, w, tarefas, comp, hoje, ritmo, &prev);
    ui.add_space(18.0);
    linha_do_tempo(ui, w, &prev, tarefas, comp, hoje);
    ui.add_space(18.0);
    // o que está segurando: abertas dos departamentos em risco (ou de todos, sem risco)
    let foco: Vec<Depto> = prev
        .iter()
        .filter(|p| {
            matches!(
                p.rumo,
                Rumo::Atrasa(_) | Rumo::DepoisDaMeta | Rumo::SemRitmo
            )
        })
        .map(|p| p.depto)
        .collect();
    let abertas: Vec<&Tarefa> = tarefas
        .iter()
        .filter(|t| t.situacao != Situacao::Feita)
        .filter(|t| foco.is_empty() || foco.contains(&t.depto))
        .collect();
    lista_tarefas(
        ui,
        w,
        "O que está segurando",
        "abertas dos departamentos fora da meta · clique para abrir no Mês",
        "Nada aberto aqui.",
        &abertas,
        comp,
        agora,
        ir,
    );
    ui.add_space(10.0);
    ui.label(
        egui::RichText::new(
            "A previsão usa as tarefas feitas neste mês: a data da marcação ou, sem ela, a do TXT, da revisão ou do PDF que a Central viu.",
        )
        .font(fonte("legenda"))
        .color(tema().sutil),
    );
}

fn queima_ui(
    ui: &mut Ui,
    w: f32,
    tarefas: &[Tarefa],
    comp: &str,
    hoje: NaiveDate,
    ritmo: f64,
    prev: &[Previsao],
) {
    let Some((ano, mes)) = fechamento::mes_do_fechamento(comp) else {
        return;
    };
    let d = cartao_titulo(
        ui,
        w,
        18.0 + 30.0 + 230.0 + 18.0,
        "Tarefas que faltam, dia a dia",
        "linha cheia = feito · tracejada = previsão",
    );
    let p = ui.painter().clone();
    let inicio = NaiveDate::from_ymd_opt(ano, mes, 1).expect("1º do mês");
    let ultimo_lim = prev
        .iter()
        .filter_map(|p| p.prazo.limite)
        .max()
        .unwrap_or(inicio + Dias::days(24));
    let fim_prev = prev.iter().filter_map(|p| p.data).max().unwrap_or(hoje);
    let ate = ultimo_lim
        .max(fim_prev)
        .max(hoje)
        .min(inicio + Dias::days(45));
    let dias = (ate - inicio).num_days() as f32 + 1.0;
    let total = tarefas.len().max(1) as f32;
    let area = Rect::from_min_max(
        pos2(d.left() + 30.0, d.top() + 8.0),
        pos2(d.right(), d.bottom() - 24.0),
    );
    let x = |dia: NaiveDate| {
        area.left() + ((dia - inicio).num_days() as f32 + 0.5) / dias * area.width()
    };
    let y = |n: f32| area.bottom() - n / total * area.height();
    // fins de semana e feriados
    let mut dd = inicio;
    while dd <= ate {
        let cx = x(dd);
        let lw = area.width() / dias;
        if !fechamento::dia_util(dd) {
            p.rect_filled(
                Rect::from_min_max(
                    pos2(cx - lw / 2.0, area.top()),
                    pos2(cx + lw / 2.0, area.bottom()),
                ),
                0.0,
                tema().painel,
            );
        }
        // a data do mês seguinte ("05/01") é mais larga que o dia
        let mostra = if dd.month() == mes {
            dias <= 31.0 || dd.day() % 2 == 1
        } else {
            dd.day().is_multiple_of(5)
        };
        if mostra {
            p.text(
                pos2(cx, area.bottom() + 12.0),
                Align2::CENTER_CENTER,
                if dd.month() == mes {
                    dd.day().to_string()
                } else {
                    ddmm(dd)
                },
                fonte("contagem"),
                if dd == hoje {
                    tema().tinta
                } else {
                    tema().sutil
                },
            );
        }
        dd += Dias::days(1);
    }
    // grade horizontal
    for k in 0..=4 {
        let n = total * k as f32 / 4.0;
        let yy = y(n);
        p.line_segment(
            [pos2(area.left(), yy), pos2(area.right(), yy)],
            Stroke::new(1.0, tema().linha),
        );
        p.text(
            pos2(area.left() - 8.0, yy),
            Align2::RIGHT_CENTER,
            format!("{}", n.round() as i64),
            fonte("contagem"),
            tema().sutil,
        );
    }
    // limites dos departamentos
    for (i, pv) in prev.iter().enumerate() {
        if let Some(l) = pv.prazo.limite.filter(|l| *l <= ate) {
            let (forte, _, _) = cor_depto(pv.depto.nome());
            let xx = x(l);
            p.line_segment(
                [pos2(xx, area.top()), pos2(xx, area.bottom())],
                Stroke::new(1.5, forte.gamma_multiply(0.6)),
            );
            let perto_do_fim = xx > area.right() - 70.0;
            p.text(
                pos2(
                    if perto_do_fim { xx - 4.0 } else { xx + 4.0 },
                    area.top() + 2.0 + i as f32 * 14.0, // um embaixo do outro: os limites ficam perto
                ),
                if perto_do_fim {
                    Align2::RIGHT_TOP
                } else {
                    Align2::LEFT_TOP
                },
                format!("{} {:02}", pv.depto.nome(), l.day()),
                fonte("contagem"),
                forte,
            );
        }
    }
    // feito
    let q = fechamento::queima(tarefas, comp, hoje.min(ate));
    let pts: Vec<egui::Pos2> = q
        .iter()
        .map(|(dia, n)| pos2(x(*dia), y(*n as f32)))
        .collect();
    if pts.len() > 1 {
        p.add(Shape::line(pts.clone(), Stroke::new(3.0, tema().tinta)));
    }
    // previsão: do hoje ao fim, no ritmo, só em dia útil
    if let Some((_, abertas)) = q.last() {
        let abertas_sem_impostos = tarefas
            .iter()
            .filter(|t| t.situacao != Situacao::Feita && t.depto != Depto::Impostos)
            .count() as f64;
        if ritmo > 0.0 && abertas_sem_impostos > 0.0 {
            let mut n = *abertas as f64;
            let alvo = n - abertas_sem_impostos;
            let mut dia = hoje;
            let mut prev_pts = vec![pos2(x(dia), y(n as f32))];
            while n > alvo && dia < ate {
                dia += Dias::days(1);
                if fechamento::dia_util(dia) {
                    n = (n - ritmo).max(alvo);
                }
                prev_pts.push(pos2(x(dia), y(n as f32)));
            }
            p.add(Shape::dashed_line(
                &prev_pts,
                Stroke::new(2.5, tema().acento),
                6.0,
                5.0,
            ));
        }
        if let Some(pt) = pts.last() {
            p.circle_filled(*pt, 5.0, tema().acento);
            p.circle_stroke(*pt, 5.0, Stroke::new(2.0, tema().tinta));
            let embaixo = pt.y < area.top() + 30.0;
            p.text(
                *pt + if embaixo {
                    vec2(10.0, 10.0)
                } else {
                    vec2(10.0, -12.0)
                },
                if embaixo {
                    Align2::LEFT_TOP
                } else {
                    Align2::LEFT_BOTTOM
                },
                format!("hoje · {abertas}"),
                fonte("legenda_m"),
                tema().tinta,
            );
        }
    }
}

/// O que uma faixa da linha do tempo mostra.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Faixa {
    /// alguma tarefa em andamento ou feita no dia
    Trabalho,
    /// alguma tarefa aguardando alguém ou com erro
    Parada,
}

/// Os dias do mês do fechamento em que o departamento teve tarefa em `faixa`, até `hoje`, juntando os seguidos:
/// (primeiro dia, último dia, tarefas).
fn dias_da_faixa<'a>(
    tarefas: &[&'a Tarefa],
    inicio: NaiveDate,
    hoje: NaiveDate,
    faixa: Faixa,
) -> Vec<(u32, u32, Vec<&'a Tarefa>)> {
    let vale = |s: Situacao| match faixa {
        Faixa::Trabalho => matches!(s, Situacao::Andamento | Situacao::Feita),
        Faixa::Parada => matches!(s, Situacao::Aguardando | Situacao::Erro),
    };
    let no_dia = |t: &Tarefa, dia: NaiveDate| {
        if t.eventos.is_empty() {
            // feita pelos arquivos: só se sabe o dia
            return faixa == Faixa::Trabalho && fechamento::feita_em(t) == Some(dia);
        }
        t.eventos.iter().enumerate().any(|(i, (q, s))| {
            let de = q.date();
            // a feita conta só no dia em que ficou feita; a situação atual vai até hoje
            let ate = match t.eventos.get(i + 1) {
                _ if *s == Situacao::Feita => de,
                Some((fim, _)) => fim.date(),
                None => hoje,
            };
            vale(*s) && de <= dia && dia <= ate
        })
    };
    let mut v: Vec<(u32, u32, Vec<&Tarefa>)> = Vec::new();
    let mut dia = inicio;
    while dia <= hoje && (dia.year(), dia.month()) == (inicio.year(), inicio.month()) {
        let doas: Vec<&Tarefa> = tarefas.iter().copied().filter(|t| no_dia(t, dia)).collect();
        if !doas.is_empty() {
            match v.last_mut() {
                Some((_, ate, lista)) if *ate + 1 == dia.day() => {
                    *ate = dia.day();
                    for t in doas {
                        if !lista.iter().any(|x| x.chave == t.chave) {
                            lista.push(t);
                        }
                    }
                }
                _ => v.push((dia.day(), dia.day(), doas)),
            }
        }
        dia += Dias::days(1);
    }
    v
}

/// "3 a 9/12, parada: Estoque (Gabardine), ... e mais 4", na dica da faixa.
fn dica_da_faixa(faixa: Faixa, de: u32, ate: u32, mes: u32, tarefas: &[&Tarefa]) -> String {
    let dias = if de == ate {
        format!("{de:02}/{mes:02}")
    } else {
        format!("{de:02} a {ate:02}/{mes:02}")
    };
    let nome = match faixa {
        Faixa::Trabalho => "trabalho",
        Faixa::Parada => "espera ou erro",
    };
    let mut txt = format!("{dias}, {nome}");
    for t in tarefas.iter().take(6) {
        txt.push_str(&format!("\n{}, {}", t.nome, t.empresa));
    }
    if tarefas.len() > 6 {
        txt.push_str(&format!("\ne mais {}", tarefas.len() - 6));
    }
    txt
}

/// Faixa de trabalho (cheia) ou de espera (riscada, para se distinguir sem a cor).
fn desenhar_faixa(p: &egui::Painter, r: Rect, faixa: Faixa) {
    match faixa {
        Faixa::Trabalho => {
            p.rect_filled(r, 4.0, tema().verde);
        }
        Faixa::Parada => {
            let cor = tema().ambar;
            p.rect_filled(r, 4.0, tema().ambar_fundo);
            let dentro = p.with_clip_rect(r.shrink(1.0).intersect(p.clip_rect()));
            let mut x = r.left() - r.height();
            while x < r.right() {
                dentro.line_segment(
                    [pos2(x, r.bottom()), pos2(x + r.height(), r.top())],
                    Stroke::new(1.5, cor),
                );
                x += 6.0;
            }
            p.rect_stroke(r, 4.0, Stroke::new(1.0, cor), StrokeKind::Inside);
        }
    }
}

fn losango(p: &egui::Painter, c: egui::Pos2) {
    p.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, -6.0),
            c + vec2(6.0, 0.0),
            c + vec2(0.0, 6.0),
            c + vec2(-6.0, 0.0),
        ],
        tema().elevado,
        Stroke::new(1.5, tema().tinta),
    ));
}

fn marca_previsao(p: &egui::Painter, c: egui::Pos2) {
    p.circle_filled(c, 7.0, tema().elevado);
    p.circle_filled(c, 5.0, tema().tinta);
}

/// A linha do tempo: em cada departamento, os dias de trabalho e os de espera, a meta, o limite e a previsão.
fn linha_do_tempo(
    ui: &mut Ui,
    w: f32,
    prev: &[Previsao],
    tarefas: &[Tarefa],
    comp: &str,
    hoje: NaiveDate,
) {
    // na janela estreita, o prazo e a previsão vão para baixo das faixas
    let estreita = w < 796.0;
    const FAIXAS: f32 = 58.0;
    let linha = FAIXAS + if estreita { 26.0 } else { 0.0 };
    let Some((ano, mes)) = fechamento::mes_do_fechamento(comp) else {
        return;
    };
    let alto = 18.0 + 30.0 + 24.0 + prev.len() as f32 * linha + 30.0 + 12.0;
    let d = cartao_titulo(ui, w, alto, "Linha do tempo por departamento", "");
    let p = ui.painter().clone();
    let inicio = NaiveDate::from_ymd_opt(ano, mes, 1).expect("1º do mês");
    let w_nome = if estreita { 110.0 } else { 150.0 };
    let w_tag = if estreita { 0.0 } else { 250.0 };
    let x0 = d.left() + w_nome;
    let w_dias = d.width() - w_nome - w_tag - if estreita { 0.0 } else { 16.0 };
    let ultimo = (inicio + Dias::days(31)).with_day(1).expect("dia 1") - Dias::days(1);
    let n = ultimo.day() as f32;
    let lw = w_dias / n;
    // o meio do dia; depois do fim do mês, fica na borda
    let xd = |dia: NaiveDate| {
        x0 + (((dia - inicio).num_days() as f32 + 0.5) * lw).clamp(0.0, w_dias - 2.0)
    };
    let topo = d.top() + 24.0;
    let base = topo + prev.len() as f32 * linha;
    for k in 0..ultimo.day() {
        let dia = inicio + Dias::days(k.into());
        let cx = x0 + (k as f32 + 0.5) * lw;
        if !fechamento::dia_util(dia) {
            p.rect_filled(
                Rect::from_min_max(pos2(cx - lw / 2.0, topo), pos2(cx + lw / 2.0, base)),
                0.0,
                tema().painel,
            );
        }
        if lw > 17.0 || dia.day() % 2 == 1 {
            p.text(
                pos2(cx, topo - 12.0),
                Align2::CENTER_CENTER,
                dia.day().to_string(),
                fonte(if dia == hoje { "legenda_m" } else { "contagem" }),
                if dia == hoje {
                    tema().tinta
                } else {
                    tema().sutil
                },
            );
        }
    }
    let mes_aberto = (hoje.year(), hoje.month()) == (ano, mes);
    for (i, pv) in prev.iter().enumerate() {
        let y = topo + i as f32 * linha;
        let meio = y + FAIXAS / 2.0;
        p.hline(d.x_range(), y, Stroke::new(1.0, tema().linha));
        let doas: Vec<&Tarefa> = tarefas.iter().filter(|t| t.depto == pv.depto).collect();
        let atrasadas = doas.iter().filter(|t| atrasada(t, comp, hoje)).count();
        p.text(
            pos2(d.left(), meio - 10.0),
            Align2::LEFT_CENTER,
            pv.depto.nome(),
            fonte("corpo_m"),
            tema().tinta,
        );
        let feitas = p.text(
            pos2(d.left(), meio + 9.0),
            Align2::LEFT_CENTER,
            format!("{} de {}", pv.feitas, pv.total),
            fonte("legenda"),
            tema().apagado,
        );
        if atrasadas > 0 && !estreita {
            p.text(
                pos2(feitas.right() + 8.0, meio + 9.0),
                Align2::LEFT_CENTER,
                super::plural(atrasadas, "atrasada", "atrasadas"),
                fonte("legenda"),
                tema().vermelho_tinta,
            );
        }
        for (faixa, yf) in [(Faixa::Trabalho, meio - 15.0), (Faixa::Parada, meio + 2.0)] {
            for (de, ate, lista) in dias_da_faixa(&doas, inicio, hoje, faixa) {
                let r = Rect::from_min_max(
                    pos2(x0 + (de - 1) as f32 * lw + 1.0, yf),
                    pos2(x0 + ate as f32 * lw - 1.0, yf + 13.0),
                );
                desenhar_faixa(&p, r, faixa);
                let id =
                    ui.scope_id()
                        .with(("faixa", pv.depto.nome(), faixa == Faixa::Trabalho, de));
                ui.interact(r, id, Sense::hover())
                    .on_hover_text(dica_da_faixa(faixa, de, ate, mes, &lista));
            }
        }
        if let Some(l) = pv.prazo.limite {
            let x = xd(l) + lw / 2.0;
            let cor = if l < hoje && pv.feitas < pv.total {
                tema().vermelho
            } else {
                tema().tinta
            };
            p.vline(x, (y + 8.0)..=(y + FAIXAS - 8.0), Stroke::new(2.0, cor));
        }
        if let Some(m) = pv.prazo.meta.filter(|m| Some(*m) != pv.prazo.limite) {
            losango(&p, pos2(xd(m), meio));
        }
        if let Some(q) = pv.data.filter(|_| pv.rumo != Rumo::Feito) {
            marca_previsao(&p, pos2(xd(q), meio));
        }
        let (tag, fundo, cor) = situacao_do_prazo(pv);
        let prazo = match (pv.prazo.meta, pv.prazo.limite) {
            (Some(m), Some(l)) if m != l => format!("meta {}, limite {}", ddmm(m), ddmm(l)),
            (_, Some(l)) => format!("limite {}", ddmm(l)),
            _ => "sem data fixa".into(),
        };
        let (px, py, sx, sy) = if estreita {
            let wp = medir(ui, &prazo, fonte("legenda"), f32::INFINITY).x;
            let y = y + FAIXAS - 4.0;
            (x0, y, x0 + wp + 10.0, y)
        } else {
            let x = d.right() - w_tag;
            (x, meio - 19.0, x, meio + 1.0)
        };
        let cinza = tema().apagado;
        texto(
            ui,
            pos2(px, py),
            &prazo,
            fonte("legenda"),
            cinza,
            w_dias.max(w_tag),
            1,
        );
        selo(ui, pos2(sx, sy), &tag, fundo, cor);
    }
    if mes_aberto {
        p.vline(xd(hoje), topo..=base, Stroke::new(1.0, tema().tinta));
    }
    // legenda
    let y = base + 20.0;
    let mut x = d.left();
    for (i, t) in ["trabalho", "espera ou erro", "meta", "limite", "previsão"]
        .into_iter()
        .enumerate()
    {
        let r = Rect::from_min_size(pos2(x, y - 5.0), vec2(20.0, 10.0));
        match i {
            0 => desenhar_faixa(&p, r, Faixa::Trabalho),
            1 => desenhar_faixa(&p, r, Faixa::Parada),
            2 => losango(&p, r.center()),
            3 => {
                p.vline(
                    r.center().x,
                    (y - 7.0)..=(y + 7.0),
                    Stroke::new(2.0, tema().tinta),
                );
            }
            _ => marca_previsao(&p, r.center()),
        }
        x = p
            .text(
                pos2(x + 26.0, y),
                Align2::LEFT_CENTER,
                t,
                fonte("legenda"),
                tema().apagado,
            )
            .right()
            + 18.0;
    }
}

/// Como o departamento fica pela previsão: texto, fundo e tinta do selo.
fn situacao_do_prazo(pv: &Previsao) -> (String, Color32, Color32) {
    let dia = pv.data.map(ddmm).unwrap_or_default();
    match pv.rumo {
        Rumo::Feito if dia.is_empty() => ("Feito".into(), tema().positivo_fundo, tema().positivo),
        Rumo::Feito => (
            format!("Feito em {dia}"),
            tema().positivo_fundo,
            tema().positivo,
        ),
        Rumo::NaMeta => (
            format!("Previsão {dia}, na meta"),
            tema().positivo_fundo,
            tema().positivo,
        ),
        Rumo::DepoisDaMeta => (
            format!("Previsão {dia}, depois da meta"),
            tema().ambar_fundo,
            tema().ambar_tinta,
        ),
        Rumo::Atrasa(n) => (
            format!(
                "Previsão {dia}, {} de atraso",
                super::plural(n as usize, "dia útil", "dias úteis")
            ),
            tema().vermelho_fundo,
            tema().vermelho_tinta,
        ),
        Rumo::SemRitmo => ("Sem ritmo ainda".into(), tema().painel, tema().apagado),
        Rumo::SemData => ("Depende da apuração".into(), tema().painel, tema().apagado),
    }
}

#[allow(clippy::too_many_arguments)]
fn lista_tarefas(
    ui: &mut Ui,
    w: f32,
    titulo: &str,
    legenda: &str,
    sem_nada: &str,
    lista: &[&Tarefa],
    comp: &str,
    agora: NaiveDateTime,
    ir: &mut Option<Ir>,
) {
    let mostrar = lista.len().min(8);
    let alto = 18.0
        + 30.0
        + (mostrar.max(1)) as f32 * 48.0
        + if lista.len() > mostrar { 24.0 } else { 0.0 }
        + 12.0;
    let d = cartao_titulo(ui, w, alto, titulo, legenda);
    if lista.is_empty() {
        texto(
            ui,
            d.min + vec2(0.0, 6.0),
            sem_nada,
            fonte("corpo"),
            tema().positivo,
            d.width(),
            1,
        );
        return;
    }
    let mut y = d.top();
    for t in lista.iter().take(mostrar) {
        let r = Rect::from_min_size(pos2(d.left() - 8.0, y), vec2(d.width() + 16.0, 44.0));
        if linha_clicavel(ui, r, ("lista", titulo, &t.chave)) {
            *ir = Some(Ir::Tarefa(
                comp.to_string(),
                t.empresa.clone(),
                t.chave.clone(),
            ));
        }
        let (_, fundo, cor) = cor_depto(t.depto.nome());
        let mut x = d.left();
        x += selo(ui, pos2(x, y + 4.0), t.depto.nome(), fundo, cor) + 8.0;
        texto(
            ui,
            pos2(x, y + 3.0),
            &t.nome,
            fonte("corpo_m"),
            tema().tinta,
            d.width() * 0.45,
            1,
        );
        let (sf, st, _) = cores_situacao(t.situacao);
        let sw = medir(ui, t.situacao.nome(), fonte("contagem"), f32::INFINITY).x + 12.0;
        selo(ui, pos2(d.right() - sw, y + 4.0), t.situacao.nome(), sf, st);
        let mut det = t.empresa.clone();
        if let Some(dias) = fechamento::esperando_ha(t, agora) {
            det.push_str(&format!(" · aguardando há {} dias", um_decimal(dias)));
        }
        if !t.motivo.is_empty() {
            det.push_str(&format!(" · {}", t.motivo));
        }
        texto(
            ui,
            pos2(d.left(), y + 24.0),
            &det,
            fonte("legenda"),
            tema().apagado,
            d.width(),
            1,
        );
        y += 48.0;
    }
    if lista.len() > mostrar {
        ui.painter().text(
            pos2(d.left(), y + 8.0),
            Align2::LEFT_CENTER,
            format!("+ {} no Mês", lista.len() - mostrar),
            fonte("legenda"),
            tema().apagado,
        );
    }
}

// ---------------------------------------------------------------- Gargalos

/// O que sustenta o mapa de Gargalos: quanto do tempo é espera, quem você espera agora e o que se repete.
pub(super) fn detalhes_gargalos(ui: &mut Ui, m: &Meses, agora: NaiveDateTime, ir: &mut Option<Ir>) {
    let todas: Vec<&Tarefa> = m.meses.iter().flat_map(|(_, t)| t.iter()).collect();
    let (comp, atuais) = m.meses.last().expect("seis meses");
    let w = ui.available_width();
    if let Some(g) = tempo_medio(todas.iter().copied(), agora) {
        let soma: f64 = g.iter().sum();
        if soma > 0.0 {
            ui.label(
                egui::RichText::new(format!(
                    "Esperar consome {:.0}% do tempo marcado das tarefas: {} dias por tarefa, em média, e mais {} dias com erro.",
                    g[1] / soma * 100.0,
                    um_decimal(g[1]),
                    um_decimal(g[2])
                ))
                .font(fonte("corpo"))
                .color(tema().tinta),
            );
            ui.add_space(14.0);
        }
    }

    // quem você espera agora
    let mut esperando: Vec<&Tarefa> = atuais
        .iter()
        .filter(|t| t.situacao == Situacao::Aguardando)
        .collect();
    esperando.sort_by(|a, b| {
        fechamento::esperando_ha(b, agora)
            .unwrap_or(0.0)
            .total_cmp(&fechamento::esperando_ha(a, agora).unwrap_or(0.0))
    });
    lista_tarefas(
        ui,
        w,
        "Quem você está esperando agora",
        &format!(
            "{} · as mais antigas primeiro",
            nome_mes(comp).to_lowercase()
        ),
        "Nenhuma tarefa aguardando alguém neste mês.",
        &esperando,
        comp,
        agora,
        ir,
    );
    ui.add_space(18.0);

    // para onde vai o tempo
    let linhas: Vec<(String, [f64; 3])> = Depto::TODOS
        .into_iter()
        .filter_map(|d| {
            tempo_medio(todas.iter().copied().filter(|t| t.depto == d), agora)
                .map(|v| (d.nome().to_string(), v))
        })
        .collect();
    if linhas.is_empty() {
        vazio(
            ui,
            w,
            "Para onde vai o tempo de cada tarefa",
            "Quando uma tarefa passa por Em andamento, Aguardando ou Com erro, a Central guarda quanto tempo ela ficou em cada situação. Com algumas semanas de uso, aparece aqui quanto de cada departamento é trabalho, espera e erro.",
        );
    } else {
        let max = linhas
            .iter()
            .map(|(_, v)| v.iter().sum::<f64>())
            .fold(0.5, f64::max);
        let alto = 18.0 + 30.0 + linhas.len() as f32 * 34.0 + 20.0;
        let d = cartao_titulo(
            ui,
            w,
            alto,
            "Para onde vai o tempo de cada tarefa",
            "dias em média, por tarefa marcada",
        );
        legenda_tempo(ui, pos2(d.right() - 200.0, d.top() - 21.0));
        let mut y = d.top() + 4.0;
        for (nome, v) in &linhas {
            ui.painter().text(
                pos2(d.left(), y + 11.0),
                Align2::LEFT_CENTER,
                nome,
                fonte("corpo_m"),
                tema().tinta,
            );
            barra_tempo(
                ui,
                Rect::from_min_size(pos2(d.left() + 110.0, y), vec2(d.width() - 170.0, 22.0)),
                *v,
                max,
            );
            ui.painter().text(
                pos2(d.right(), y + 11.0),
                Align2::RIGHT_CENTER,
                um_decimal(v.iter().sum()),
                fonte("corpo_m"),
                tema().tinta,
            );
            y += 34.0;
        }
    }
    ui.add_space(18.0);

    // o que se repete: a mesma tarefa aguardando ou com erro em 2+ meses
    let mut repete: BTreeMap<String, (usize, &Tarefa, String)> = BTreeMap::new();
    for (c, ts) in &m.meses {
        for t in ts {
            let teve = t
                .eventos
                .iter()
                .any(|(_, s)| matches!(s, Situacao::Aguardando | Situacao::Erro));
            if teve {
                let e = repete.entry(t.chave.clone()).or_insert((0, t, c.clone()));
                e.0 += 1;
                e.1 = t;
                e.2 = c.clone();
            }
        }
    }
    let mut repete: Vec<(usize, &Tarefa, String)> =
        repete.into_values().filter(|(n, _, _)| *n >= 2).collect();
    repete.sort_by_key(|b| std::cmp::Reverse(b.0));
    if repete.is_empty() {
        vazio(
            ui,
            w,
            "O que se repete",
            "Nenhuma tarefa ficou aguardando ou com erro em dois meses ou mais (das marcadas).",
        );
    } else {
        let mostrar = repete.len().min(6);
        let alto = 18.0 + 30.0 + mostrar as f32 * 48.0 + 12.0;
        let d = cartao_titulo(
            ui,
            w,
            alto,
            "O que se repete",
            "aguardando ou com erro em 2 meses ou mais",
        );
        let mut y = d.top();
        for (n, t, c) in repete.iter().take(mostrar) {
            let r = Rect::from_min_size(pos2(d.left() - 8.0, y), vec2(d.width() + 16.0, 44.0));
            if linha_clicavel(ui, r, ("repete", &t.chave)) {
                *ir = Some(Ir::Tarefa(c.clone(), t.empresa.clone(), t.chave.clone()));
            }
            texto(
                ui,
                pos2(d.left(), y + 3.0),
                &format!("{} · {}", t.nome, t.empresa),
                fonte("corpo_m"),
                tema().tinta,
                d.width(),
                1,
            );
            let det = if t.motivo.is_empty() {
                format!("{n} de {MESES_ANALISE} meses parada")
            } else {
                format!(
                    "{n} de {MESES_ANALISE} meses parada · último motivo: {}",
                    t.motivo
                )
            };
            texto(
                ui,
                pos2(d.left(), y + 24.0),
                &det,
                fonte("legenda"),
                tema().apagado,
                d.width(),
                1,
            );
            y += 48.0;
        }
    }
}

// ---------------------------------------------------------------- Comparar

fn comparar(ui: &mut Ui, m: &Meses, agora: NaiveDateTime, ir: &mut Option<Ir>) {
    let (comp, atuais) = m.meses.last().expect("seis meses");
    let mut nomes: Vec<String> = Vec::new();
    for t in atuais {
        if !nomes.contains(&t.empresa) {
            nomes.push(t.empresa.clone());
        }
    }
    struct Linha {
        nome: String,
        feitas: usize,
        total: usize,
        dia_medio: Option<f64>,
        historico: Vec<Option<u32>>,
        espera: Option<f64>,
        erros: usize,
        auto: f64,
        mix: Option<[f64; 3]>,
    }
    let linhas: Vec<Linha> = nomes
        .iter()
        .map(|nome| {
            let doas: Vec<&Tarefa> = atuais.iter().filter(|t| &t.empresa == nome).collect();
            let feitas = doas
                .iter()
                .filter(|t| t.situacao == Situacao::Feita)
                .count();
            let historico: Vec<Option<u32>> = m
                .meses
                .iter()
                .map(|(_, ts)| {
                    let da: Vec<&Tarefa> = ts.iter().filter(|t| &t.empresa == nome).collect();
                    fechamento::dia_de_fechar(&da).map(|d| d.day())
                })
                .collect();
            let dias: Vec<f64> = historico.iter().flatten().map(|d| *d as f64).collect();
            let todas = m
                .meses
                .iter()
                .flat_map(|(_, ts)| ts.iter())
                .filter(|t| &t.empresa == nome);
            let mix = tempo_medio(todas.clone(), agora);
            let erros = todas
                .clone()
                .filter(|t| t.eventos.iter().any(|(_, s)| *s == Situacao::Erro))
                .count();
            let auto = doas
                .iter()
                .filter(|t| matches!(t.tipo, Tipo::Automacao(_)))
                .count() as f64
                / doas.len().max(1) as f64;
            Linha {
                nome: nome.clone(),
                feitas,
                total: doas.len(),
                dia_medio: (!dias.is_empty()).then(|| dias.iter().sum::<f64>() / dias.len() as f64),
                historico,
                espera: mix.map(|v| v[1]),
                erros,
                auto,
                mix,
            }
        })
        .collect();
    // título: a que mais demora para fechar, se houver dados; senão a mais atrasada no mês
    let com_dia: Vec<&Linha> = linhas.iter().filter(|l| l.dia_medio.is_some()).collect();
    let titulo = if com_dia.len() >= 2 {
        let pior = com_dia
            .iter()
            .max_by(|a, b| {
                a.dia_medio
                    .unwrap_or(0.0)
                    .total_cmp(&b.dia_medio.unwrap_or(0.0))
            })
            .expect("2+");
        let melhor = com_dia
            .iter()
            .min_by(|a, b| {
                a.dia_medio
                    .unwrap_or(0.0)
                    .total_cmp(&b.dia_medio.unwrap_or(0.0))
            })
            .expect("2+");
        format!(
            "A {} fecha no dia {:.0} em média; a {}, no dia {:.0}",
            pior.nome,
            pior.dia_medio.unwrap_or(0.0),
            melhor.nome,
            melhor.dia_medio.unwrap_or(0.0)
        )
    } else {
        let atras = linhas
            .iter()
            .min_by(|a, b| {
                (a.feitas as f64 / a.total.max(1) as f64)
                    .total_cmp(&(b.feitas as f64 / b.total.max(1) as f64))
            })
            .map(|l| {
                format!(
                    "Em {}, a {} é a que tem menos feito: {} de {}",
                    nome_mes(comp).to_lowercase(),
                    l.nome,
                    l.feitas,
                    l.total
                )
            })
            .unwrap_or_default();
        atras
    };
    heroi(
        ui,
        Qual::Comparar,
        &format!(
            "Comparar empresas · {} a {}",
            m.meses
                .first()
                .map(|(c, _)| nome_mes(c).to_lowercase())
                .unwrap_or_default(),
            nome_mes(comp).to_lowercase()
        ),
        &titulo,
        &[],
        ir,
    );
    ui.add_space(18.0);
    let w = ui.available_width();
    let alto = 18.0 + 30.0 + 26.0 + linhas.len() as f32 * 54.0 + 30.0;
    let d = cartao_titulo(ui, w, alto, "Lado a lado", "clique para abrir a empresa");
    let p = ui.painter().clone();
    let cols = [
        "Empresa",
        "Este mês",
        "Dia de fechar",
        "Espera",
        "Erros (6m)",
        "Pela Central",
        "Dia em que fechou",
    ];
    let pesos = [1.5f32, 1.1, 1.0, 1.0, 0.9, 0.9, 1.3];
    let soma: f32 = pesos.iter().sum();
    let mut xs = vec![d.left()];
    for pz in pesos {
        let ult = *xs.last().expect("um");
        xs.push(ult + pz / soma * d.width());
    }
    for (i, c) in cols.iter().enumerate() {
        p.text(
            pos2(xs[i] + 4.0, d.top() + 8.0),
            Align2::LEFT_CENTER,
            *c,
            fonte("legenda"),
            tema().sutil,
        );
    }
    // cor da célula: melhor (verde) a pior (vermelho) entre as empresas
    let calor = |v: Option<f64>, vals: &[Option<f64>], maior_melhor: bool| -> (Color32, Color32) {
        let Some(v) = v else {
            return (tema().painel, tema().inativo);
        };
        let lista: Vec<f64> = vals.iter().flatten().copied().collect();
        let (lo, hi) = lista
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        let mut r = if hi > lo { (v - lo) / (hi - lo) } else { 0.0 };
        if maior_melhor {
            r = 1.0 - r;
        }
        match (r * 3.999) as usize {
            0 => (tema().positivo_fundo, tema().positivo),
            1 => (tema().contagem, tema().tinta),
            2 => (tema().ambar_fundo, tema().ambar_tinta),
            _ => (tema().vermelho_fundo, tema().vermelho_tinta),
        }
    };
    let dias: Vec<Option<f64>> = linhas.iter().map(|l| l.dia_medio).collect();
    let esperas: Vec<Option<f64>> = linhas.iter().map(|l| l.espera).collect();
    let erros: Vec<Option<f64>> = linhas.iter().map(|l| Some(l.erros as f64)).collect();
    let autos: Vec<Option<f64>> = linhas.iter().map(|l| Some(l.auto)).collect();
    let mut y = d.top() + 22.0;
    for l in &linhas {
        let r = Rect::from_min_size(pos2(d.left() - 8.0, y), vec2(d.width() + 16.0, 50.0));
        p.line_segment(
            [pos2(d.left(), y), pos2(d.right(), y)],
            Stroke::new(1.0, tema().linha),
        );
        if linha_clicavel(ui, r, ("cmp", &l.nome)) {
            *ir = Some(Ir::Empresa(l.nome.clone()));
        }
        let meio = y + 25.0;
        texto(
            ui,
            pos2(xs[0] + 4.0, meio - 9.0),
            &l.nome,
            fonte("corpo_m"),
            tema().tinta,
            xs[1] - xs[0] - 12.0,
            1,
        );
        // este mês: feitas e barrinha
        p.text(
            pos2(xs[1] + 4.0, meio - 8.0),
            Align2::LEFT_CENTER,
            format!("{} de {}", l.feitas, l.total),
            fonte("legenda"),
            tema().tinta,
        );
        let bw = xs[2] - xs[1] - 20.0;
        let b = Rect::from_min_size(pos2(xs[1] + 4.0, meio + 4.0), vec2(bw, 6.0));
        p.rect_filled(b, 3.0, tema().painel);
        if l.total > 0 {
            p.rect_filled(
                Rect::from_min_size(b.min, vec2(bw * l.feitas as f32 / l.total as f32, 6.0)),
                3.0,
                tema().tinta,
            );
        }
        let celula = |i: usize, txt: String, cores: (Color32, Color32)| {
            let c = Rect::from_min_max(
                pos2(xs[i] + 2.0, meio - 13.0),
                pos2(xs[i + 1] - 8.0, meio + 13.0),
            );
            p.rect_filled(c, 8.0, cores.0);
            p.text(
                pos2(c.left() + 8.0, c.center().y),
                Align2::LEFT_CENTER,
                txt,
                fonte("legenda_m"),
                cores.1,
            );
        };
        celula(
            2,
            l.dia_medio
                .map(|v| format!("dia {v:.0}"))
                .unwrap_or_else(|| "sem dados".into()),
            calor(l.dia_medio, &dias, false),
        );
        celula(
            3,
            l.espera
                .map(|v| format!("{} dias", um_decimal(v)))
                .unwrap_or_else(|| "sem dados".into()),
            calor(l.espera, &esperas, false),
        );
        celula(
            4,
            l.erros.to_string(),
            calor(Some(l.erros as f64), &erros, false),
        );
        celula(
            5,
            format!("{:.0}%", l.auto * 100.0),
            calor(Some(l.auto), &autos, true),
        );
        // dia em que fechou, mês a mês (sparkline com a linha do dia 15)
        let sr = Rect::from_min_max(
            pos2(xs[6] + 4.0, meio - 14.0),
            pos2(xs[7] - 4.0, meio + 14.0),
        );
        let yv = |dia: f32| sr.bottom() - ((dia - 1.0) / 30.0).clamp(0.0, 1.0) * sr.height();
        let tem_mes = l.historico.iter().any(Option::is_some);
        if tem_mes {
            p.add(Shape::dashed_line(
                &[pos2(sr.left(), yv(15.0)), pos2(sr.right(), yv(15.0))],
                Stroke::new(1.0, tema().verde),
                3.0,
                3.0,
            ));
        }
        let n = l.historico.len().max(2) as f32;
        let pts: Vec<egui::Pos2> = l
            .historico
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                v.map(|dia| {
                    pos2(
                        sr.left() + i as f32 / (n - 1.0) * sr.width(),
                        yv(dia as f32),
                    )
                })
            })
            .collect();
        if pts.len() >= 2 {
            p.add(Shape::line(pts.clone(), Stroke::new(2.0, tema().tinta)));
        }
        for pt in &pts {
            p.circle_filled(*pt, 2.5, tema().tinta);
        }
        if pts.is_empty() {
            p.text(
                sr.left_center(),
                Align2::LEFT_CENTER,
                "sem meses fechados",
                fonte("contagem"),
                tema().inativo,
            );
        }
        y += 54.0;
    }
    p.text(
        pos2(d.left(), y + 14.0),
        Align2::LEFT_CENTER,
        "Cor: melhor (verde) a pior (vermelho) entre as empresas. Tracejado: dia 15, meta do Fiscal. Dia de fechar = a última tarefa marcada como feita.",
        fonte("contagem"),
        tema().sutil,
    );
    ui.add_space(18.0);
    // onde cada empresa gasta o tempo
    let com_mix: Vec<&Linha> = linhas.iter().filter(|l| l.mix.is_some()).collect();
    if com_mix.is_empty() {
        vazio(
            ui,
            w,
            "Onde cada empresa gasta o tempo",
            "Aparece quando as tarefas tiverem marcações (em andamento, aguardando, com erro) no Mês.",
        );
    } else {
        let max = com_mix
            .iter()
            .map(|l| l.mix.unwrap_or_default().iter().sum::<f64>())
            .fold(0.5, f64::max);
        let alto = 18.0 + 30.0 + com_mix.len() as f32 * 34.0 + 12.0;
        let d = cartao_titulo(
            ui,
            w,
            alto,
            "Onde cada empresa gasta o tempo",
            "dias em média, por tarefa marcada",
        );
        legenda_tempo(ui, pos2(d.right() - 200.0, d.top() - 21.0));
        let mut y = d.top() + 4.0;
        for l in com_mix {
            let v = l.mix.unwrap_or_default();
            texto(
                ui,
                pos2(d.left(), y + 2.0),
                &l.nome,
                fonte("corpo_m"),
                tema().tinta,
                170.0,
                1,
            );
            barra_tempo(
                ui,
                Rect::from_min_size(pos2(d.left() + 180.0, y), vec2(d.width() - 290.0, 22.0)),
                v,
                max,
            );
            let soma: f64 = v.iter().sum();
            ui.painter().text(
                pos2(d.right(), y + 11.0),
                Align2::RIGHT_CENTER,
                if soma > 0.0 {
                    format!("{:.0}% espera", v[1] / soma * 100.0)
                } else {
                    "—".into()
                },
                fonte("legenda_m"),
                tema().acento,
            );
            y += 34.0;
        }
    }
    let _ = StrokeKind::Inside;
}

#[cfg(test)]
mod testes {
    use super::super::mes::testes::tarefa;
    use super::*;

    #[test]
    fn dias_de_trabalho_e_de_espera() {
        let em = |dia| {
            NaiveDate::from_ymd_opt(2026, 12, dia)
                .unwrap()
                .and_hms_opt(9, 0, 0)
                .unwrap()
        };
        let com = |id: &str, ev: &[(u32, Situacao)]| {
            let mut t = tarefa("Tecmobil", id, Depto::Fiscal, ev.last().unwrap().1);
            t.eventos = ev.iter().map(|(d, s)| (em(*d), *s)).collect();
            t
        };
        use Situacao::*;
        let a = com("a", &[(2, Andamento), (4, Aguardando), (8, Feita)]);
        let b = com("b", &[(10, Andamento)]);
        let dias = |faixa| {
            let (inicio, hoje) = (em(1).date(), em(12).date());
            dias_da_faixa(&[&a, &b], inicio, hoje, faixa)
                .into_iter()
                .map(|(de, ate, t)| (de, ate, t.len()))
                .collect::<Vec<_>>()
        };
        // a feita conta só no dia 8; a que segue em andamento vai até hoje
        assert_eq!(dias(Faixa::Trabalho), [(2, 4, 1), (8, 8, 1), (10, 12, 1)]);
        assert_eq!(dias(Faixa::Parada), [(4, 8, 1)]);
    }
}
