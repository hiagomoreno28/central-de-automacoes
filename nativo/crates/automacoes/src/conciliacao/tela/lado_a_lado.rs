//! A conciliação em tela cheia: os totais e os critérios em cima, o extrato e o razão lado a lado numa tabela só
//! (cada par na mesma linha) e, embaixo, a barra do que está marcado. Começa em "Só diferenças". Clicar num
//! lançamento sem par marca; clicar num par escolhe, para "Desconciliar". A regra está em `conciliacao::pares`.

use super::super::brl;
use super::super::pares::Pareamento;
use super::conciliar::criterios;
use super::Conciliacao;
use crate::comum::tela::{abas, aviso, cabecalho, cartao, nota, Tom};
use chrono::NaiveDate;
use eframe::egui::{
    pos2, vec2, Align, Color32, CursorIcon, FontId, Key, Layout, Modifiers, Painter, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui,
};
use visual::{dica, fonte, icone, tema, Botao, Estilo};

/// O que a tabela mostra.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Ver {
    #[default]
    Diferencas,
    Tudo,
    Conciliados,
}

/// Uma linha da tabela: o lançamento de cada lado e o par de que faz parte.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(super) struct LinhaPar {
    ext: Option<usize>,
    raz: Option<usize>,
    /// posição em `pares`; depois deles, em `gerados` (como o `desconciliar` espera)
    par: Option<usize>,
    como: &'static str,
}

/// As linhas em ordem de data, com os lançamentos de um mesmo par juntos.
pub(super) fn linhas(p: &Pareamento, ver: Ver) -> Vec<LinhaPar> {
    let mut grupos: Vec<(NaiveDate, Vec<LinhaPar>)> = Vec::new();
    if ver != Ver::Diferencas {
        for (k, par) in p.pares.iter().enumerate() {
            let Some(data) = (par.ext.first().map(|&i| p.ext[i].data))
                .or(par.raz.first().map(|&j| p.raz[j].data))
            else {
                continue;
            };
            let grupo = (0..par.ext.len().max(par.raz.len()))
                .map(|n| LinhaPar {
                    ext: par.ext.get(n).copied(),
                    raz: par.raz.get(n).copied(),
                    par: Some(k),
                    como: match (n, par.auto) {
                        (0, true) => "confere",
                        (0, false) => "manual",
                        _ => "mesmo par",
                    },
                })
                .collect();
            grupos.push((data, grupo));
        }
        for (n, &i) in p.gerados.iter().enumerate() {
            let l = LinhaPar {
                ext: Some(i),
                raz: None,
                par: Some(p.pares.len() + n),
                como: "gerado no TXT",
            };
            grupos.push((p.ext[i].data, vec![l]));
        }
    }
    if ver != Ver::Conciliados {
        let sozinho = |ext, raz, como| LinhaPar {
            ext,
            raz,
            par: None,
            como,
        };
        for i in p.livres_ext() {
            grupos.push((
                p.ext[i].data,
                vec![sozinho(Some(i), None, "falta no razão")],
            ));
        }
        for j in p.livres_raz() {
            grupos.push((p.raz[j].data, vec![sozinho(None, Some(j), "só no razão")]));
        }
    }
    grupos.sort_by_key(|(d, _)| *d);
    grupos.into_iter().flat_map(|(_, g)| g).collect()
}

/// Valor com sinal, sem o "-0,00" da soma em ponto flutuante.
fn valor(v: f64) -> String {
    brl(if v.abs() < 0.005 { 0.0 } else { v })
}

const ALTURA: f32 = 34.0;
const VAO: f32 = 10.0;

/// Onde fica cada coluna, a partir da esquerda da tabela.
struct Colunas {
    /// (x, largura) de: marca, data, documento, histórico, valor, par, valor, histórico, lote, data, marca
    c: [(f32, f32); 11],
    total: f32,
}

impl Colunas {
    fn novo(largura: f32) -> Self {
        const FIXAS: [f32; 11] = [
            18.0, 80.0, 66.0, 0.0, 92.0, 100.0, 92.0, 0.0, 58.0, 80.0, 18.0,
        ];
        let fixo: f32 = FIXAS.iter().sum::<f32>() + VAO * 12.0;
        let hist = ((largura - fixo) / 2.0).max(140.0);
        let mut x = VAO;
        let c = FIXAS.map(|w| {
            let w = if w == 0.0 { hist } else { w };
            let r = (x, w);
            x += w + VAO;
            r
        });
        Self { c, total: x }
    }

    /// O meio da coluna do par: separa o lado do extrato do lado do razão.
    fn meio(&self) -> f32 {
        self.c[5].0 + self.c[5].1 / 2.0
    }
}

#[derive(Clone, Copy)]
enum Lado {
    Esquerda,
    Centro,
    Direita,
}

fn celula(p: &Painter, r: Rect, col: (f32, f32), t: &str, f: FontId, cor: Color32, lado: Lado) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(t.to_string(), f, cor);
    job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(col.1);
    let g = p.layout_job(job);
    let x = r.left()
        + col.0
        + match lado {
            Lado::Esquerda => 0.0,
            Lado::Centro => (col.1 - g.size().x) / 2.0,
            Lado::Direita => col.1 - g.size().x,
        };
    p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, cor);
}

fn caixa(p: &Painter, r: Rect, col: (f32, f32), marcada: bool) {
    let c = Rect::from_center_size(
        pos2(r.left() + col.0 + col.1 / 2.0, r.center().y),
        vec2(16.0, 16.0),
    );
    if marcada {
        p.rect_filled(c, 4.0, tema().acento);
        icone(p, "check", c.min + vec2(2.0, 2.0), 12.0, tema().elevado);
    } else {
        p.rect_stroke(
            c,
            4.0,
            Stroke::new(1.0, tema().linha_campo),
            StrokeKind::Inside,
        );
    }
}

/// O que foi clicado na tabela.
enum Clique {
    Extrato(usize),
    Razao(usize),
    Par(usize),
}

impl Conciliacao {
    /// A conciliação em tela cheia. "Voltar aos arquivos" volta para a tela dos arquivos.
    pub(super) fn ui_conciliando(&mut self, ui: &mut Ui) {
        let mut sub = self.nome_conta();
        if !self.empresa.is_empty() {
            sub = format!("{} · {sub}", self.empresa);
        }
        sub += &format!(" · {} a {}", self.conc.ini.trim(), self.conc.fim.trim());
        let sobra = self.conc.p.as_ref().map_or(0, |p| p.livres_ext().len());
        let (mut voltar, mut auto, mut gerar) = (false, false, false);
        cabecalho(ui, "Conciliação Bancária", &sub, |ui| {
            auto = ui
                .add(Botao::new("Conciliação automática").estilo(Estilo::Primario))
                .clicked();
            gerar = ui
                .add(Botao::new(&format!("Gerar lançamentos ({sobra})")).ativo(sobra > 0))
                .on_hover_text("O que sobrou do extrato vira lançamento no TXT de importação")
                .clicked();
            voltar = ui
                .add(Botao::new("Voltar aos arquivos").estilo(Estilo::Contorno))
                .clicked();
        });
        if voltar {
            self.conc.conciliando = false;
            self.conc.gerar = None;
            return;
        }
        if auto {
            self.automatica();
        }
        if gerar {
            self.abrir_gerar();
        }
        ui.add_space(14.0);
        self.resumo_ui(ui);
        ui.add_space(12.0);
        self.vistas_ui(ui);
        ui.add_space(10.0);
        let altura = (ui.available_height() - 78.0).max(150.0);
        let clique = self.tabela_ui(ui, altura);
        ui.add_space(10.0);
        self.barra_ui(ui);
        match clique {
            Some(Clique::Extrato(i)) => {
                self.conc.par = None;
                if !self.conc.sel_ext.remove(&i) {
                    self.conc.sel_ext.insert(i);
                }
            }
            Some(Clique::Razao(j)) => {
                self.conc.par = None;
                if !self.conc.sel_raz.remove(&j) {
                    self.conc.sel_raz.insert(j);
                }
            }
            Some(Clique::Par(k)) => {
                self.conc.par = (self.conc.par != Some(k)).then_some(k);
            }
            None => {}
        }
        self.janela_gerar(ui.ctx());
    }

    /// Os totais do período e os critérios da automática.
    fn resumo_ui(&mut self, ui: &mut Ui) {
        let Some(p) = &self.conc.p else { return };
        let te: f64 = p.ext.iter().map(|m| m.valor).sum();
        let tr: f64 = p.raz.iter().map(|m| m.valor).sum();
        let sem = p.livres_ext().len() + p.livres_raz().len();
        let bate = (tr - te).abs() < 0.005;
        let quantos = |n: usize| match n {
            1 => "1 lançamento".to_string(),
            n => format!("{n} lançamentos"),
        };
        let itens = [
            (
                "Movimento do extrato",
                valor(te),
                quantos(p.ext.len()),
                tema().tinta,
            ),
            (
                "Movimento do razão",
                valor(tr),
                quantos(p.raz.len()),
                tema().tinta,
            ),
            (
                "Diferença (razão - extrato)",
                valor(tr - te),
                format!("{sem} sem par"),
                if bate {
                    tema().positivo
                } else {
                    tema().vermelho_tinta
                },
            ),
        ];
        cartao(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(36.0, 12.0);
                for (nome, v, embaixo, cor) in itens {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(nome)
                                .font(fonte("legenda"))
                                .color(tema().apagado),
                        );
                        ui.label(RichText::new(v).font(fonte("secao")).color(cor));
                        ui.label(
                            RichText::new(embaixo)
                                .font(fonte("legenda"))
                                .color(tema().apagado),
                        );
                    });
                }
            });
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Casar por")
                        .font(fonte("legenda"))
                        .color(tema().apagado),
                );
                criterios(ui, &mut self.conc.crit);
            });
        });
    }

    fn vistas_ui(&mut self, ui: &mut Ui) {
        let Some(p) = &self.conc.p else { return };
        let sem = p.livres_ext().len() + p.livres_raz().len();
        let pares = p.pares.len() + p.gerados.len();
        abas(
            ui,
            &[
                (Ver::Diferencas, format!("Só diferenças ({sem})")),
                (Ver::Tudo, "Tudo".to_string()),
                (Ver::Conciliados, format!("Conciliados ({pares})")),
            ],
            &mut self.conc.ver,
        );
    }

    fn tabela_ui(&self, ui: &mut Ui, altura: f32) -> Option<Clique> {
        let p = self.conc.p.as_ref()?;
        let ls = linhas(p, self.conc.ver);
        let mut clique = None;
        cartao(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let dentro = altura - 36.0;
            if ls.is_empty() {
                let (t, tom) = match self.conc.ver {
                    Ver::Conciliados => ("Nenhum par ainda.", Tom::Neutro),
                    _ if p.ext.is_empty() && p.raz.is_empty() => {
                        ("Nenhum lançamento no período.", Tom::Neutro)
                    }
                    _ => ("Tudo conciliado no período.", Tom::Ok),
                };
                aviso(ui, t, tom);
                ui.add_space((dentro - 20.0).max(0.0));
                return;
            }
            let col = Colunas::novo(ui.available_width());
            ScrollArea::horizontal()
                .id_salt("lado a lado horizontal")
                .show(ui, |ui| {
                    ui.set_width(col.total);
                    titulos(ui, &col);
                    ScrollArea::vertical()
                        .id_salt("lado a lado")
                        .max_height((dentro - ALTURA - 8.0).max(ALTURA * 2.0))
                        .auto_shrink([false, false])
                        .show_rows(ui, ALTURA, ls.len(), |ui, faixa| {
                            for l in &ls[faixa] {
                                if let Some(c) = self.linha_ui(ui, p, &col, l) {
                                    clique = Some(c);
                                }
                            }
                        });
                });
        });
        clique
    }

    fn linha_ui(&self, ui: &mut Ui, p: &Pareamento, col: &Colunas, l: &LinhaPar) -> Option<Clique> {
        let (r, _) = ui.allocate_exact_size(vec2(col.total, ALTURA), Sense::hover());
        let meio = r.left() + col.meio();
        let (esq, dir) = (
            Rect::from_min_max(r.min, pos2(meio, r.bottom())),
            Rect::from_min_max(pos2(meio, r.top()), r.max),
        );
        let mut clique = None;
        // o par responde na linha toda; o lançamento sem par, só no lado dele
        let area = match (l.par, l.ext) {
            (Some(_), _) => r,
            (None, Some(_)) => esq,
            (None, None) => dir,
        };
        // cada lançamento aparece numa linha só, então os dois juntos identificam a linha
        let id = ("linha", l.ext, l.raz);
        let resp = ui
            .interact(area, ui.scope_id().with(id), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let marcado = l.par.is_none()
            && (l.ext.is_some_and(|i| self.conc.sel_ext.contains(&i))
                || l.raz.is_some_and(|j| self.conc.sel_raz.contains(&j)));
        let escolhido = l.par.is_some() && l.par == self.conc.par;
        let pt = ui.painter();
        if marcado || escolhido {
            pt.rect_filled(area, 6.0, tema().positivo_fundo);
        } else if resp.hovered() {
            pt.rect_filled(area, 6.0, tema().painel);
        }
        let cor = if l.par.is_some() && !escolhido {
            tema().apagado
        } else {
            tema().tinta
        };
        let (f, n) = (fonte("corpo"), fonte("corpo_m"));
        if let Some(m) = l.ext.map(|i| &p.ext[i]) {
            if l.par.is_none() {
                caixa(pt, r, col.c[0], marcado);
            }
            let data = m.data.format("%d/%m/%Y").to_string();
            celula(pt, r, col.c[1], &data, f.clone(), cor, Lado::Esquerda);
            celula(pt, r, col.c[2], &m.doc, f.clone(), cor, Lado::Esquerda);
            celula(
                pt,
                r,
                col.c[3],
                &m.historico,
                f.clone(),
                cor,
                Lado::Esquerda,
            );
            celula(
                pt,
                r,
                col.c[4],
                &valor(m.valor),
                n.clone(),
                cor,
                Lado::Direita,
            );
        }
        let cor_par = if l.par.is_none() {
            tema().ambar_tinta
        } else {
            tema().apagado
        };
        celula(
            pt,
            r,
            col.c[5],
            l.como,
            fonte("legenda"),
            cor_par,
            Lado::Centro,
        );
        if let Some(m) = l.raz.map(|j| &p.raz[j]) {
            if l.par.is_none() {
                caixa(pt, r, col.c[10], marcado);
            }
            let data = m.data.format("%d/%m/%Y").to_string();
            celula(pt, r, col.c[6], &valor(m.valor), n, cor, Lado::Direita);
            celula(
                pt,
                r,
                col.c[7],
                &m.historico,
                f.clone(),
                cor,
                Lado::Esquerda,
            );
            celula(pt, r, col.c[8], &m.doc, f.clone(), cor, Lado::Esquerda);
            celula(pt, r, col.c[9], &data, f, cor, Lado::Esquerda);
        }
        // os históricos inteiros, que na coluna podem estar cortados
        let inteiro: Vec<&str> = l
            .ext
            .map(|i| p.ext[i].historico.as_str())
            .into_iter()
            .chain(l.raz.map(|j| p.raz[j].historico.as_str()))
            .filter(|t| !t.is_empty())
            .collect();
        let clicou = resp.clicked();
        if !inteiro.is_empty() {
            resp.on_hover_text(inteiro.join("\n"));
        }
        if clicou {
            clique = match (l.par, l.ext, l.raz) {
                (Some(k), _, _) => Some(Clique::Par(k)),
                (None, Some(i), _) => Some(Clique::Extrato(i)),
                (None, None, Some(j)) => Some(Clique::Razao(j)),
                _ => None,
            };
        }
        clique
    }

    /// O que está marcado e o que fazer com ele.
    fn barra_ui(&mut self, ui: &mut Ui) {
        let Some(p) = &self.conc.p else { return };
        let e: Vec<usize> = self.conc.sel_ext.iter().copied().collect();
        let r: Vec<usize> = self.conc.sel_raz.iter().copied().collect();
        let (se, sr) = (p.soma_ext(&e), p.soma_raz(&r));
        let marcou = !e.is_empty() || !r.is_empty();
        let pode = !e.is_empty() && !r.is_empty();
        let bate = pode && (se - sr).abs() < 0.005;
        let (mut conciliar, mut limpar, mut descon, mut desfazer) = (false, false, false, false);
        let conc = &self.conc;
        let textos = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            if let (Some((t, tom)), false) = (&conc.msg, marcou) {
                aviso(ui, t, *tom);
            } else if conc.par.is_some() {
                nota(
                    ui,
                    "Par escolhido. Desconciliar devolve os lançamentos dele.",
                );
            } else if marcou {
                let cor = if bate {
                    tema().positivo
                } else {
                    tema().ambar_tinta
                };
                for (t, v, cor) in [
                    ("Marcado no extrato", se, tema().tinta),
                    ("no razão", sr, tema().tinta),
                    ("diferença", sr - se, cor),
                ] {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(t).font(fonte("corpo")).color(tema().apagado));
                        ui.label(RichText::new(valor(v)).font(fonte("corpo_m")).color(cor));
                    });
                }
            } else {
                nota(
                    ui,
                    "Marque um ou mais de cada lado, com a mesma soma. Os pares ficam gravados.",
                );
            }
        };
        // na janela pequena o texto fica em cima dos botões
        let larga = ui.available_width() >= 820.0;
        if !larga {
            ui.horizontal_wrapped(textos);
        }
        ui.horizontal(|ui| {
            ui.set_min_height(44.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if conc.par.is_some() {
                    descon = ui
                        .add(Botao::new("Desconciliar").estilo(Estilo::Primario))
                        .clicked();
                } else {
                    let b = Botao::new("Conciliar marcados").ativo(pode);
                    let b = ui.add(if bate { b.estilo(Estilo::Primario) } else { b });
                    conciliar = dica(b, "Juntar os marcados num par", Some("Ctrl Enter")).clicked();
                    let b = ui.add(Botao::new("Limpar marcação").ativo(marcou));
                    limpar = dica(b, "Desmarcar tudo", Some("Esc")).clicked();
                }
                if conc.pode_desfazer && !marcou && conc.par.is_none() {
                    desfazer = ui.add(Botao::new("Desfazer")).clicked();
                }
                if larga {
                    ui.with_layout(Layout::left_to_right(Align::Center), textos);
                }
            });
        });
        let ctx = ui.ctx();
        if marcou && visual::tecla(ctx, Key::Escape) {
            limpar = true;
        }
        if pode
            && ctx.memory(|m| m.top_modal_layer().is_none())
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
        {
            conciliar = true;
        }
        if conciliar {
            self.manual();
        }
        if limpar {
            self.conc.sel_ext.clear();
            self.conc.sel_raz.clear();
            self.conc.msg = None;
        }
        if descon {
            self.desconciliar();
        }
        if desfazer {
            self.desfazer_manual();
        }
    }
}

fn titulos(ui: &mut Ui, col: &Colunas) {
    let (r, _) = ui.allocate_exact_size(vec2(col.total, ALTURA), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 8.0, tema().painel);
    for (k, t, lado) in [
        (1, "Data", Lado::Esquerda),
        (2, "Doc.", Lado::Esquerda),
        (3, "Histórico do extrato", Lado::Esquerda),
        (4, "Extrato", Lado::Direita),
        (5, "Par", Lado::Centro),
        (6, "Razão", Lado::Direita),
        (7, "Histórico contábil", Lado::Esquerda),
        (8, "Lote", Lado::Esquerda),
        (9, "Data", Lado::Esquerda),
    ] {
        celula(p, r, col.c[k], t, fonte("legenda_m"), tema().apagado, lado);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conciliacao::Mov;

    fn mov(dia: u32, v: f64) -> Mov {
        Mov {
            data: NaiveDate::from_ymd_opt(2026, 11, dia).unwrap(),
            valor: v,
            historico: String::new(),
            doc: String::new(),
            saldo: None,
            cpart: String::new(),
        }
    }

    /// Dois do extrato pagos com um do razão, um par automático, um gerado e um sem par de cada lado.
    #[test]
    fn linhas_de_cada_vista() {
        let ini = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        let fim = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let ext = [
            mov(6, 10.0),
            mov(6, 20.0),
            mov(3, 5.0),
            mov(9, 7.0),
            mov(8, 1.0),
        ];
        let raz = [mov(6, 30.0), mov(3, 5.0), mov(2, 9.0)];
        let mut p = Pareamento::novo(&ext, &raz, ini, fim);
        assert_eq!(p.automatica(&Default::default()), 1);
        p.manual(&[0, 1], &[0]).unwrap();
        p.gerados.push(4);
        let l = |ext, raz, par, como| LinhaPar {
            ext,
            raz,
            par,
            como,
        };
        let sem = [
            l(None, Some(2), None, "só no razão"),
            l(Some(3), None, None, "falta no razão"),
        ];
        assert_eq!(linhas(&p, Ver::Diferencas), sem);
        let pares = [
            l(Some(2), Some(1), Some(0), "confere"),
            l(Some(0), Some(0), Some(1), "manual"),
            l(Some(1), None, Some(1), "mesmo par"),
            l(Some(4), None, Some(2), "gerado no TXT"),
        ];
        assert_eq!(linhas(&p, Ver::Conciliados), pares);
        let tudo = linhas(&p, Ver::Tudo);
        assert_eq!(tudo.len(), 6);
        assert_eq!((tudo[0], tudo[5]), (sem[0], sem[1]));
    }
}
