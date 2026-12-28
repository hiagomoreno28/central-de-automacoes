//! Gargalos: em que dia cada empresa fechou cada mês (quanto mais tarde, mais forte a cor) e a tarefa que mais
//! segura cada uma. Embaixo, a previsão do mês aberto e, em "Mostrar detalhes", as listas de espera e de
//! repetição que saem das mesmas marcações.

use super::analise::{detalhes_gargalos, titulo_previsao, Ir, Meses, Qual};
use super::mes::{cartao, ddmm, icone_situacao, texto, MESES};
use super::plural;
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui,
};
use nucleo::fechamento::{self, Situacao, Tarefa};
use visual::{fonte, icone, medir, tema, Botao};

const LINHA: f32 = 62.0;

/// Como a empresa ficou numa competência.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mes {
    /// o dia em que a última tarefa ficou feita, quando a Central sabe
    Fechou(Option<NaiveDate>),
    Faltam(usize),
    /// sem tarefas ou sem nenhuma marcação
    Nada,
}

fn como_ficou(tarefas: &[&Tarefa]) -> Mes {
    let abertas = tarefas
        .iter()
        .filter(|t| t.situacao != Situacao::Feita)
        .count();
    if tarefas
        .iter()
        .all(|t| t.situacao == Situacao::AFazer && t.eventos.is_empty())
    {
        Mes::Nada
    } else if abertas > 0 {
        Mes::Faltam(abertas)
    } else {
        Mes::Fechou(fechamento::dia_de_fechar(tarefas))
    }
}

/// Quantos dias depois do começo do mês do fechamento: o dia 3 do mês seguinte conta como mais tarde que o 30.
fn demora(comp: &str, dia: NaiveDate) -> Option<i64> {
    let (ano, mes) = fechamento::mes_do_fechamento(comp)?;
    Some((dia - NaiveDate::from_ymd_opt(ano, mes, 1)?).num_days() + 1)
}

/// A tarefa que ficou aguardando ou com erro em mais meses (no empate, a que ficou parada mais dias).
struct Trava {
    nome: String,
    chave: String,
    /// a competência mais recente em que parou
    comp: String,
    meses: usize,
    motivo: String,
}

fn o_que_segura(
    meses: &[(String, Vec<Tarefa>)],
    empresa: &str,
    agora: NaiveDateTime,
) -> Option<Trava> {
    let parada = |s: &Situacao| matches!(s, Situacao::Aguardando | Situacao::Erro);
    let mut lista: Vec<(Trava, f64)> = Vec::new();
    for (comp, tarefas) in meses {
        for t in tarefas.iter().filter(|t| t.empresa == empresa) {
            if !parada(&t.situacao) && !t.eventos.iter().any(|(_, s)| parada(s)) {
                continue;
            }
            let dias: f64 = fechamento::tempo_por_situacao(t, agora)
                .iter()
                .filter(|(s, _)| parada(s))
                .map(|(_, d)| d)
                .sum();
            let i = match lista.iter().position(|(x, _)| x.chave == t.chave) {
                Some(i) => i,
                None => {
                    lista.push((
                        Trava {
                            nome: t.nome.clone(),
                            chave: t.chave.clone(),
                            comp: String::new(),
                            meses: 0,
                            motivo: String::new(),
                        },
                        0.0,
                    ));
                    lista.len() - 1
                }
            };
            let (trava, soma) = &mut lista[i];
            trava.meses += 1;
            trava.comp = comp.clone();
            trava.motivo = t.motivo.clone();
            *soma += dias;
        }
    }
    lista
        .into_iter()
        .max_by(|(a, x), (b, y)| a.meses.cmp(&b.meses).then(x.total_cmp(y)))
        .map(|(t, _)| t)
}

struct Linha {
    empresa: String,
    meses: Vec<Mes>,
    trava: Option<Trava>,
}

/// Uma linha por empresa, da que mais demora para fechar para a mais rápida; sem mês fechado, no fim.
fn linhas(meses: &[(String, Vec<Tarefa>)], agora: NaiveDateTime) -> Vec<Linha> {
    let mut nomes: Vec<&str> = Vec::new();
    for t in meses.last().map(|(_, t)| t.as_slice()).unwrap_or(&[]) {
        if !nomes.contains(&t.empresa.as_str()) {
            nomes.push(&t.empresa);
        }
    }
    let mut v: Vec<(Linha, f64)> = nomes
        .into_iter()
        .map(|nome| {
            let como: Vec<Mes> = meses
                .iter()
                .map(|(_, ts)| {
                    como_ficou(&ts.iter().filter(|t| t.empresa == nome).collect::<Vec<_>>())
                })
                .collect();
            let dias: Vec<i64> = como
                .iter()
                .zip(meses)
                .filter_map(|(m, (comp, _))| match m {
                    Mes::Fechou(Some(d)) => demora(comp, *d),
                    _ => None,
                })
                .collect();
            let media = if dias.is_empty() {
                f64::MIN
            } else {
                dias.iter().sum::<i64>() as f64 / dias.len() as f64
            };
            let linha = Linha {
                empresa: nome.to_string(),
                meses: como,
                trava: o_que_segura(meses, nome, agora),
            };
            (linha, media)
        })
        .collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v.into_iter().map(|(l, _)| l).collect()
}

/// Cor da casa: jade mais forte quanto mais tarde (`f` de 0 a 1).
fn cor_dia(f: f32) -> Color32 {
    tema().elevado.lerp_to_gamma(tema().verde, 0.08 + f * 0.44)
}

pub(super) fn gargalos(ui: &mut Ui, m: &Meses, agora: NaiveDateTime, ir: &mut Option<Ir>) {
    visual::cabecalho(
        ui,
        "Gargalos",
        "Em que dia cada empresa fechou o mês. Quanto mais forte a cor, mais tarde.",
        |_| {},
    );
    ui.add_space(18.0);
    let lista = linhas(m.meses(), agora);
    if lista.is_empty() {
        super::vazio(ui, "Nenhuma empresa com tarefas neste mês.");
        return;
    }
    mapa(ui, m.meses(), &lista, ir);
    ui.add_space(16.0);
    previsao(ui, m, agora.date(), ir);
    ui.add_space(16.0);

    let id = Id::unique("gargalos_detalhes");
    let mut aberto = ui.data_mut(|d| d.get_temp(id).unwrap_or(false));
    let rotulo = if aberto {
        "Esconder detalhes"
    } else {
        "Mostrar detalhes"
    };
    if ui.add(Botao::new(rotulo)).clicked() {
        aberto = !aberto;
        ui.data_mut(|d| d.insert_temp(id, aberto));
    }
    if aberto {
        ui.add_space(16.0);
        detalhes_gargalos(ui, m, agora, ir);
    }
}

fn mapa(ui: &mut Ui, meses: &[(String, Vec<Tarefa>)], lista: &[Linha], ir: &mut Option<Ir>) {
    let dias: Vec<i64> = lista
        .iter()
        .flat_map(|l| l.meses.iter().zip(meses))
        .filter_map(|(m, (comp, _))| match m {
            Mes::Fechou(Some(d)) => demora(comp, *d),
            _ => None,
        })
        .collect();
    let (cedo, tarde) = (
        dias.iter().min().copied().unwrap_or(0),
        dias.iter().max().copied().unwrap_or(0),
    );
    let forca = |dia: i64| {
        if tarde > cedo {
            (dia - cedo) as f32 / (tarde - cedo) as f32
        } else {
            0.0
        }
    };

    let w = ui.available_width();
    let alto = 18.0 + 26.0 + lista.len() as f32 * LINHA + 36.0 + 18.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, alto), Sense::hover());
    let d = cartao(ui, r);
    let p = ui.painter().clone();
    // na janela estreita, o que segura vai para baixo do nome da empresa
    let larga = d.width() > 780.0;
    let w_nome = if larga {
        150.0
    } else {
        (d.width() * 0.36).max(150.0)
    };
    let w_trava = if larga {
        (d.width() * 0.29).min(330.0)
    } else {
        0.0
    };
    let x0 = d.left() + w_nome;
    let w_mes = (d.width() - w_nome - w_trava) / meses.len() as f32;
    let titulo = |x: f32, a: Align2, t: &str| {
        p.text(
            pos2(x, d.top() + 8.0),
            a,
            t,
            fonte("legenda"),
            tema().apagado,
        );
    };
    titulo(d.left(), Align2::LEFT_CENTER, "Empresa");
    for (i, (comp, _)) in meses.iter().enumerate() {
        if let Some((_, mes)) = fechamento::ano_mes(comp) {
            let nome = MESES[mes as usize - 1].to_lowercase();
            let nome = if w_mes > 76.0 { &nome } else { &nome[..3] };
            titulo(x0 + (i as f32 + 0.5) * w_mes, Align2::CENTER_CENTER, nome);
        }
    }
    if larga {
        titulo(
            d.right() - w_trava + 18.0,
            Align2::LEFT_CENTER,
            "O que mais segura",
        );
    }

    let mut y = d.top() + 26.0;
    for l in lista {
        let r = Rect::from_min_size(pos2(d.left() - 8.0, y), vec2(d.width() + 16.0, LINHA));
        let resp = ui
            .interact(
                r,
                ui.scope_id().with(("empresa", &l.empresa)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(r, 10.0, tema().sobre);
        }
        if resp.clicked() {
            *ir = Some(Ir::Empresa(l.empresa.clone()));
        }
        let meio = r.center().y;
        texto(
            ui,
            pos2(d.left(), if larga { meio - 9.0 } else { meio - 20.0 }),
            &l.empresa,
            fonte("corpo_m"),
            tema().tinta,
            w_nome - 12.0,
            1,
        );
        for (i, (m, (comp, _))) in l.meses.iter().zip(meses).enumerate() {
            let c =
                Rect::from_min_size(pos2(x0 + i as f32 * w_mes, y), vec2(w_mes, LINHA)).shrink(3.0);
            casa(ui, c, *m, comp, &forca);
        }
        let area = if larga {
            Rect::from_min_max(
                pos2(d.right() - w_trava + 10.0, y + 6.0),
                pos2(d.right(), r.bottom() - 6.0),
            )
        } else {
            Rect::from_min_max(pos2(d.left() - 8.0, meio), pos2(x0 - 6.0, r.bottom() - 4.0))
        };
        if o_que_segura_ui(ui, area, l, meses.len(), larga) {
            if let Some(t) = &l.trava {
                *ir = Some(Ir::Tarefa(
                    t.comp.clone(),
                    l.empresa.clone(),
                    t.chave.clone(),
                ));
            }
        }
        y += LINHA;
    }

    // legenda: a escala de cor e o que são as casas sem dia
    let y = d.bottom() - 8.0;
    let mut x = d.left();
    let escreve = |x: f32, t: &str| {
        p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            t,
            fonte("legenda"),
            tema().apagado,
        )
        .right()
    };
    if dias.is_empty() {
        escreve(
            x,
            "O dia aparece quando todas as tarefas do mês estiverem feitas.",
        );
        return;
    }
    x = escreve(x, &format!("cedo, dia {cedo}")) + 10.0;
    for k in 0..5 {
        p.rect_filled(
            Rect::from_min_size(pos2(x, y - 6.0), vec2(24.0, 12.0)),
            4.0,
            cor_dia(k as f32 / 4.0),
        );
        x += 28.0;
    }
    // depois do dia 31, a data escrita na casa é a do mês seguinte
    let fim = if tarde > 31 {
        "tarde, no mês seguinte".to_string()
    } else {
        format!("tarde, dia {tarde}")
    };
    escreve(x + 6.0, &fim);
}

fn casa(ui: &Ui, r: Rect, m: Mes, comp: &str, forca: &dyn Fn(i64) -> f32) {
    let p = ui.painter();
    let meio = |t: String, f: egui::FontId, cor: Color32| {
        p.text(r.center(), Align2::CENTER_CENTER, t, f, cor);
    };
    match m {
        Mes::Fechou(Some(dia)) => {
            let demora = demora(comp, dia).unwrap_or(0);
            p.rect_filled(r, 10.0, cor_dia(forca(demora)));
            let mesmo = fechamento::mes_do_fechamento(comp) == Some((dia.year(), dia.month()));
            if mesmo {
                meio(
                    dia.day().to_string(),
                    egui::FontId::proportional(18.0),
                    tema().tinta,
                );
            } else {
                meio(ddmm(dia), fonte("corpo"), tema().tinta);
            }
        }
        Mes::Fechou(None) => {
            p.rect_stroke(r, 10.0, Stroke::new(1.0, tema().linha), StrokeKind::Inside);
            icone(
                p,
                icone_situacao(Situacao::Feita),
                r.center() - vec2(8.0, 8.0),
                16.0,
                tema().apagado,
            );
        }
        Mes::Faltam(n) => {
            p.rect_stroke(r, 10.0, Stroke::new(1.0, tema().linha), StrokeKind::Inside);
            let falta = if n == 1 { "falta" } else { "faltam" };
            let longo = format!("{falta} {n}");
            let cabe = medir(ui, &longo, fonte("legenda"), f32::INFINITY).x < r.width() - 8.0;
            meio(
                if cabe { longo } else { format!("{falta}\n{n}") },
                fonte("legenda"),
                tema().apagado,
            );
        }
        Mes::Nada => meio("—".into(), fonte("legenda"), tema().inativo),
    }
}

/// A tarefa que mais segura a empresa; devolve se foi clicada.
fn o_que_segura_ui(ui: &Ui, r: Rect, l: &Linha, de: usize, larga: bool) -> bool {
    let x = r.left() + 8.0;
    let w = r.width() - 16.0;
    let Some(t) = &l.trava else {
        let y = if larga { r.center().y - 8.0 } else { r.top() };
        texto(
            ui,
            pos2(x, y),
            "Nada parado",
            fonte("legenda"),
            tema().apagado,
            w,
            1,
        );
        return false;
    };
    let resp = ui
        .interact(r, ui.scope_id().with(("trava", &l.empresa)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(r, 8.0, tema().marcado);
    }
    let mut sub = format!("parou em {} de {de} meses", t.meses);
    if !t.motivo.is_empty() {
        sub = format!("{sub} · {}", t.motivo);
    }
    if larga {
        texto(
            ui,
            pos2(x, r.center().y - 19.0),
            &t.nome,
            fonte("corpo"),
            tema().tinta,
            w,
            1,
        );
        texto(
            ui,
            pos2(x, r.center().y + 2.0),
            &sub,
            fonte("legenda"),
            tema().apagado,
            w,
            1,
        );
    } else {
        texto(
            ui,
            pos2(x, r.top() + 2.0),
            &t.nome,
            fonte("legenda"),
            tema().apagado,
            w,
            1,
        );
    }
    visual::dica(
        resp,
        &format!("{}: {sub}. Clique para ver no Mês.", t.nome),
        None,
    )
    .clicked()
}

/// A previsão do mês aberto em uma frase, com o caminho para Prazos.
fn previsao(ui: &mut Ui, m: &Meses, hoje: NaiveDate, ir: &mut Option<Ir>) {
    let Some((comp, tarefas)) = m.meses().last() else {
        return;
    };
    let (_, prev) = fechamento::previsao(tarefas, comp, hoje);
    let (feitas, total) = fechamento::contagem(tarefas, None);
    let frase = titulo_previsao(&prev, comp, feitas, total);
    let w = ui.available_width();
    let botao = "Ver os prazos";
    let wb = medir(ui, botao, fonte("corpo_m"), f32::INFINITY).x + 28.0;
    let wt = w - 36.0 - wb - 16.0;
    let h = medir(ui, &frase, fonte("corpo_m"), wt).y + 24.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, h + 32.0), Sense::hover());
    cartao(ui, r);
    let y = r.top() + 16.0;
    let alto = texto(
        ui,
        pos2(r.left() + 18.0, y),
        &frase,
        fonte("corpo_m"),
        tema().tinta,
        wt,
        4,
    );
    texto(
        ui,
        pos2(r.left() + 18.0, y + alto + 4.0),
        &format!(
            "{} em aberto de {total} neste mês",
            plural(total - feitas, "tarefa", "tarefas")
        ),
        fonte("legenda"),
        tema().apagado,
        wt,
        1,
    );
    let b = Rect::from_min_size(
        pos2(r.right() - 18.0 - wb, r.center().y - 18.0),
        vec2(wb, 36.0),
    );
    // `new_child` não mexe no lugar do que vem embaixo do cartão
    let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(b));
    if dentro.add(Botao::new(botao)).clicked() {
        *ir = Some(Ir::Tela(Qual::Prazos));
    }
}

#[cfg(test)]
mod testes {
    use super::super::mes::testes::tarefa;
    use super::*;
    use nucleo::fechamento::Depto;

    fn em(mes: u32, dia: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, mes, dia)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap()
    }

    fn com(id: &str, eventos: &[(NaiveDateTime, Situacao)]) -> Tarefa {
        let mut t = tarefa("Tecmobil", id, Depto::Balancete, eventos.last().unwrap().1);
        t.eventos = eventos.to_vec();
        t
    }

    #[test]
    fn como_a_empresa_ficou_no_mes() {
        use Situacao::*;
        let a = com("a", &[(em(11, 5), Feita)]);
        let b = com("b", &[(em(12, 2), Feita)]);
        let c = com("c", &[(em(11, 5), Erro)]);
        let nova = tarefa("Tecmobil", "d", Depto::Balancete, AFazer);
        assert_eq!(como_ficou(&[&a, &b]), Mes::Fechou(Some(em(12, 2).date())));
        assert_eq!(como_ficou(&[&a, &c, &nova]), Mes::Faltam(2));
        assert_eq!(como_ficou(&[&nova]), Mes::Nada);
        assert_eq!(como_ficou(&[]), Mes::Nada);
        // o fechamento de outubro é em novembro; dezembro já é mais tarde que o dia 30
        assert_eq!(demora("10/2026", em(11, 5).date()), Some(5));
        assert_eq!(demora("10/2026", em(12, 2).date()), Some(32));
    }

    #[test]
    fn a_tarefa_que_mais_segura() {
        use Situacao::*;
        let meses = vec![
            (
                "09/2026".to_string(),
                vec![com("banco", &[(em(10, 1), Aguardando), (em(10, 3), Feita)])],
            ),
            (
                "10/2026".to_string(),
                vec![
                    com("banco", &[(em(11, 1), Erro), (em(11, 2), Feita)]),
                    com("xml", &[(em(11, 1), Aguardando), (em(11, 25), Feita)]),
                ],
            ),
        ];
        let t = o_que_segura(&meses, "Tecmobil", em(12, 1)).unwrap();
        assert_eq!(
            (t.nome.as_str(), t.meses, t.comp.as_str()),
            ("banco", 2, "10/2026")
        );
        // no mesmo número de meses, a que ficou mais dias parada
        let t = o_que_segura(&meses[1..], "Tecmobil", em(12, 1)).unwrap();
        assert_eq!(t.nome, "xml");
        assert!(o_que_segura(&meses, "Gabardine", em(12, 1)).is_none());
    }
}
