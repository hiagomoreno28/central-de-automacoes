//! Tela de Empresas: a lista só com as empresas (quantas tarefas feitas, erro e atraso) e, ao clicar em uma, o
//! checklist do mês dela ao lado, por departamento. A aba "Últimos 6 meses" mostra a situação de cada tarefa
//! mês a mês; clicar numa casa abre a tarefa no Mês.

use super::mes::{
    atrasada, cartao, cores_situacao, ddmm, galera, icone_situacao, nome_mes, passo_checklist,
    segmentos, texto, AcaoMes, Dados, MESES,
};
use super::{busca_vale, cabecalho, plural, vazio};
use crate::{Central, Tela};
use chrono::{Local, NaiveDate};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, CursorIcon, Key, Layout, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, UiBuilder,
};
use nucleo::central;
use nucleo::fechamento::{self, Depto, Situacao, Tarefa, Tipo};
use serde_json::{Map, Value};
use std::path::Path;
use std::time::Instant;
use visual::{fonte, icone, medir, tema, Botao, Estilo};

/// competências mostradas na grade (a do Mês e as anteriores)
const MESES_GRADE: i32 = 6;
/// largura da lista com uma empresa aberta ao lado
const LISTA: f32 = 280.0;
/// abaixo disto a empresa aberta fica no lugar da lista
const ESTREITA: f32 = 760.0;

/// O que está à mostra na empresa aberta.
#[derive(Default)]
pub(crate) struct Estado {
    aba: Aba,
    /// o checklist com os passos abertos
    passos: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Aba {
    #[default]
    Checklist,
    Meses,
}

/// As contas de uma empresa no mês, para a linha da lista e o topo do checklist.
struct Resumo {
    feitas: usize,
    total: usize,
    erros: usize,
    atrasadas: usize,
}

impl Resumo {
    fn de(tarefas: &[Tarefa], empresa: &str, comp: &str, hoje: NaiveDate) -> Self {
        let mut r = Resumo {
            feitas: 0,
            total: 0,
            erros: 0,
            atrasadas: 0,
        };
        for t in tarefas.iter().filter(|t| t.empresa == empresa) {
            r.total += 1;
            r.feitas += usize::from(t.situacao == Situacao::Feita);
            r.erros += usize::from(t.situacao == Situacao::Erro);
            r.atrasadas += usize::from(atrasada(t, comp, hoje));
        }
        r
    }

    fn ruim(&self) -> bool {
        self.erros + self.atrasadas > 0
    }

    /// "1 com erro, 5 atrasadas", "Em dia" ou "Mês fechado".
    fn frase(&self) -> String {
        let mut v = Vec::new();
        if self.erros > 0 {
            v.push(format!("{} com erro", self.erros));
        }
        if self.atrasadas > 0 {
            v.push(plural(self.atrasadas, "atrasada", "atrasadas"));
        }
        if !v.is_empty() {
            v.join(", ")
        } else if self.total == 0 {
            "Sem tarefas neste mês".into()
        } else if self.feitas == self.total {
            "Mês fechado".into()
        } else {
            "Em dia".into()
        }
    }
}

/// O que a pessoa fez na tela de Empresas (aplicado depois de desenhar).
enum Clique {
    Empresa(usize),
    Fechar,
    /// competência e tarefa para abrir no Mês
    NoMes(String, String),
    Mes(Box<AcaoMes>),
    Pasta,
    Recarregar,
    Validar,
    Cadastro,
}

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

    /// A lista das empresas e, com uma `aberta`, o checklist dela ao lado (no lugar da lista, se for estreito).
    pub(crate) fn tela_empresas(&mut self, ui: &mut Ui, aberta: Option<usize>) {
        let aberta = aberta.filter(|&i| i < self.empresas.len());
        let sem_janela = self.avisos.is_empty() && self.validacao.is_none() && self.ficha.is_none();
        if aberta.is_some() && sem_janela && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.ir(Tela::Empresas);
            return;
        }
        self.garantir_mes();
        let Some(dados) = self.mes.take() else { return };
        let hoje = Local::now().date_naive();
        let mut clique = None;
        let estreita = ui.available_width() < ESTREITA;

        match aberta {
            Some(emp) if estreita => {
                if self.voltar_ui(ui) {
                    clique = Some(Clique::Fechar);
                }
                ui.add_space(12.0);
                let r = ui.available_rect_before_wrap();
                self.empresa_aberta(ui, r, emp, &dados, hoje, &mut clique);
            }
            _ => {
                self.topo_empresas(ui, dados.competencia(), &mut clique);
                let enter = self.busca_ui(ui);
                ui.add_space(16.0);
                let visiveis: Vec<usize> = (0..self.empresas.len())
                    .filter(|&i| busca_vale(&self.empresas[i].nome, &self.busca))
                    .collect();
                if let (true, Some(&i)) = (enter, visiveis.first()) {
                    clique = Some(Clique::Empresa(i));
                }
                let r = ui.available_rect_before_wrap();
                let lista = if aberta.is_some() { LISTA } else { r.width() };
                let r_lista = Rect::from_min_size(r.min, vec2(lista, r.height()));
                self.lista_empresas(ui, r_lista, &visiveis, aberta, &dados, hoje, &mut clique);
                if let Some(emp) = aberta {
                    let r = Rect::from_min_max(pos2(r_lista.right() + 16.0, r.top()), r.max);
                    self.empresa_aberta(ui, r, emp, &dados, hoje, &mut clique);
                }
            }
        }
        self.mes = Some(dados);

        match (clique, aberta) {
            (Some(Clique::Empresa(i)), _) if Some(i) != aberta => {
                self.empresa_estado.passos = None;
                self.ir(Tela::Empresa(i));
            }
            // clicar de novo na empresa aberta fecha o checklist dela
            (Some(Clique::Empresa(_) | Clique::Fechar), _) => self.ir(Tela::Empresas),
            (Some(Clique::NoMes(comp, chave)), Some(emp)) => {
                let nome = self.empresas[emp].nome.clone();
                self.abrir_no_mes(&comp, &nome, &chave);
            }
            (Some(Clique::Mes(acao)), _) => self.aplicar_mes(Some(*acao)),
            (Some(Clique::Pasta), Some(emp)) => {
                let pasta = self.empresas[emp].pasta.clone();
                self.abrir_pasta(&pasta);
            }
            (Some(Clique::Recarregar), _) => self.carregar(),
            (Some(Clique::Validar), emp) => self.validar(emp),
            (Some(Clique::Cadastro), emp) => self.abrir_ficha(emp),
            _ => {}
        }
    }

    fn topo_empresas(&mut self, ui: &mut Ui, comp: &str, clique: &mut Option<Clique>) {
        let (mut validar, mut recarregar, mut cfg, mut nova) = (false, false, false, false);
        cabecalho(ui, "Empresas", &nome_mes(comp), |ui| {
            nova = ui
                .add(Botao::new("Nova empresa").estilo(Estilo::Primario))
                .clicked();
            cfg = ui.add(Botao::new("central.json")).clicked();
            recarregar = ui.add(Botao::new("Recarregar")).clicked();
            validar = ui.add(Botao::new("Validar cadastro")).clicked();
        });
        if nova {
            self.abrir_ficha(None);
        }
        if validar {
            self.validar(None);
        }
        if recarregar {
            *clique = Some(Clique::Recarregar);
        }
        if cfg {
            self.abrir_cfg();
        }
        ui.add_space(16.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn lista_empresas(
        &self,
        ui: &mut Ui,
        r: Rect,
        visiveis: &[usize],
        aberta: Option<usize>,
        dados: &Dados,
        hoje: NaiveDate,
        clique: &mut Option<Clique>,
    ) {
        if visiveis.is_empty() {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(r));
            vazio(
                &mut ui,
                if self.empresas.is_empty() {
                    "Nenhuma empresa cadastrada."
                } else {
                    "Nenhuma empresa com esse nome."
                },
            );
            return;
        }
        let alto = if aberta.is_some() { 60.0 } else { 66.0 };
        // o cartão acompanha a lista curta e, na comprida, vai até embaixo e rola por dentro
        let total = visiveis.len() as f32 * alto + 16.0;
        let caixa = Rect::from_min_size(r.min, vec2(r.width(), total.min(r.height())));
        cartao(ui, caixa);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(caixa.shrink(8.0)));
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        egui::ScrollArea::vertical()
            .id_salt("lista_empresas")
            .auto_shrink([false, false])
            .show(&mut ui, |ui| {
                for &i in visiveis {
                    let nome = &self.empresas[i].nome;
                    let res = Resumo::de(dados.tarefas(), nome, dados.competencia(), hoje);
                    if linha_empresa(ui, nome, &res, alto, aberta.map(|a| a == i)) {
                        *clique = Some(Clique::Empresa(i));
                    }
                }
            });
    }

    /// O cartão da empresa: nome, ações, avisos do cadastro e a aba escolhida.
    fn empresa_aberta(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        emp: usize,
        dados: &Dados,
        hoje: NaiveDate,
        clique: &mut Option<Clique>,
    ) {
        let dentro = cartao(ui, r);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(dentro));
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let e = self.empresas[emp].clone();
        let res = Resumo::de(dados.tarefas(), &e.nome, dados.competencia(), hoje);

        ui.horizontal(|ui| {
            // as ações primeiro, da direita para a esquerda; o nome fica com o que sobrar
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let x = ui.add(Botao::new("Fechar").estilo(Estilo::Fantasma));
                if visual::dica(x, "Fechar o checklist", Some("Esc")).clicked() {
                    *clique = Some(Clique::Fechar);
                }
                if e.cadastro.is_some() {
                    if ui.add(Botao::new("Cadastro")).clicked() {
                        *clique = Some(Clique::Cadastro);
                    }
                    if ui.add(Botao::new("Validar")).clicked() {
                        *clique = Some(Clique::Validar);
                    }
                }
                if !e.pasta.is_empty() {
                    let b = ui.add(Botao::new("Pasta"));
                    if visual::dica(b, &e.pasta, None).clicked() {
                        *clique = Some(Clique::Pasta);
                    }
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(&e.nome)
                                .font(fonte("secao"))
                                .color(tema().tinta),
                        )
                        .truncate(),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} de {} feitas · {}",
                            res.feitas,
                            res.total,
                            res.frase()
                        ))
                        .font(fonte("legenda"))
                        .color(if res.ruim() {
                            tema().vermelho_tinta
                        } else {
                            tema().apagado
                        }),
                    );
                });
            });
        });
        for aviso in self.avisos_empresa(emp) {
            ui.add_space(8.0);
            ui.label(
                RichText::new(aviso)
                    .font(fonte("legenda"))
                    .color(tema().vermelho_tinta),
            );
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            segmentos(
                ui,
                &[
                    (Aba::Checklist, "Checklist".to_string()),
                    (Aba::Meses, "Últimos 6 meses".to_string()),
                ],
                &mut self.empresa_estado.aba,
            );
        });
        ui.add_space(8.0);
        let aba = self.empresa_estado.aba;
        egui::ScrollArea::vertical()
            .id_salt(("empresa", emp, aba == Aba::Meses))
            .auto_shrink([false, false])
            .show(&mut ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                match aba {
                    Aba::Checklist => self.checklist(ui, &e.nome, dados, hoje, clique),
                    Aba::Meses => {
                        let velha = self.historia.as_ref().is_none_or(|h| {
                            h.empresa != e.nome
                                || h.competencia != self.competencia
                                || h.lido < dados.lido()
                        });
                        if velha {
                            self.historia = Some(self.ler_historia(emp));
                        }
                        if let Some(h) = &self.historia {
                            self.grade_meses(ui, h, clique);
                        }
                    }
                }
            });
    }

    /// O que está errado no cadastro da empresa e atrapalha as automações.
    fn avisos_empresa(&self, emp: usize) -> Vec<String> {
        let e = &self.empresas[emp];
        let mut v = Vec::new();
        if !e.pasta.is_empty() && !Path::new(&e.pasta).is_dir() {
            v.push("Pasta da empresa não encontrada: as automações abrem sem ela.".to_string());
        }
        let faltam: Vec<&str> = e
            .automacoes
            .iter()
            .filter(|a| !self.cat.contains_key(*a))
            .map(String::as_str)
            .collect();
        if !faltam.is_empty() {
            v.push(format!("Não estão no catálogo: {}", faltam.join(", ")));
        }
        if !e.automacoes.iter().any(|a| self.cat.contains_key(a)) {
            v.push("Nenhuma automação ligada para esta empresa. Ligue em Cadastro.".to_string());
        }
        v
    }

    /// As tarefas do mês por departamento: situação, o que falta e o botão de abrir ou de marcar feita.
    fn checklist(
        &mut self,
        ui: &mut Ui,
        empresa: &str,
        dados: &Dados,
        hoje: NaiveDate,
        clique: &mut Option<Clique>,
    ) {
        for d in Depto::TODOS {
            let doas: Vec<&Tarefa> = dados
                .tarefas()
                .iter()
                .filter(|t| t.empresa == empresa && t.depto == d)
                .collect();
            if doas.is_empty() {
                continue;
            }
            titulo_depto(ui, d, &doas, dados.competencia(), hoje);
            for t in doas {
                let aberta = self.empresa_estado.passos.as_ref() == Some(&t.chave);
                let na_frente = match &t.tipo {
                    Tipo::Automacao(a) => self
                        .abertas
                        .iter()
                        .any(|x| x.chave.0 == *a && x.chave.1 == t.empresa),
                    Tipo::Checklist => false,
                };
                match linha_tarefa(ui, t, aberta, na_frente) {
                    Some(Toque::Linha) if t.tipo == Tipo::Checklist => {
                        self.empresa_estado.passos = (!aberta).then(|| t.chave.clone());
                    }
                    Some(Toque::Linha) => {
                        *clique = Some(Clique::NoMes(
                            dados.competencia().to_string(),
                            t.chave.clone(),
                        ));
                    }
                    Some(Toque::Botao) => {
                        *clique = Some(Clique::Mes(Box::new(match &t.tipo {
                            Tipo::Automacao(a) => AcaoMes::Automacao(a.clone(), t.empresa.clone()),
                            Tipo::Checklist => AcaoMes::Situacao(t.clone(), Situacao::Feita),
                        })));
                    }
                    None => {}
                }
                if aberta {
                    ui.indent(("passos", &t.chave), |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for (i, (txt, marcado)) in t.itens.iter().enumerate() {
                            if passo_checklist(ui, txt, *marcado, i) {
                                *clique = Some(Clique::Mes(Box::new(AcaoMes::Item(
                                    t.clone(),
                                    i,
                                    !marcado,
                                ))));
                            }
                        }
                    });
                    ui.add_space(10.0);
                }
            }
            ui.add_space(14.0);
        }
    }

    /// Cada tarefa da empresa nas últimas competências, pela cor da situação.
    fn grade_meses(&self, ui: &mut Ui, hist: &Historia, clique: &mut Option<Clique>) {
        let Some((_, atuais)) = hist.meses.last() else {
            return;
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
        let (d, _) = ui.allocate_exact_size(vec2(w, 26.0 + corpo + 30.0), Sense::hover());
        let p = ui.painter().clone();
        let col_nome = (d.width() * 0.34).clamp(170.0, 260.0);
        let col_abrir = 84.0;
        let x_meses = d.left() + col_nome;
        let w_mes = (d.width() - col_nome - col_abrir) / MESES_GRADE as f32;
        let mut y = d.top();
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
                if atual { tema().tinta } else { tema().sutil },
            );
        }
        y += 26.0;
        for (dep, tarefa) in &linhas {
            if let Some(dep) = dep {
                p.text(
                    pos2(d.left(), y + alt_depto / 2.0 + 2.0),
                    Align2::LEFT_CENTER,
                    dep.nome(),
                    fonte("legenda_m"),
                    tema().tinta,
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
                    Stroke::new(1.0, tema().linha),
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
                tema().tinta,
                col_nome - 12.0,
                1,
            );
            for (i, (comp, tarefas)) in hist.meses.iter().enumerate() {
                let cel = Rect::from_min_size(
                    pos2(x_meses + i as f32 * w_mes + 3.0, y + 4.0),
                    vec2(w_mes - 6.0, alt_linha - 8.0),
                );
                let Some(tm) = tarefas.iter().find(|x| x.chave == t.chave) else {
                    p.rect_stroke(cel, 7.0, Stroke::new(1.0, tema().linha), StrokeKind::Inside);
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
                p.rect_filled(cel, 7.0, fundo);
                if resp.hovered() {
                    p.rect_stroke(cel, 7.0, Stroke::new(1.5, tema().tinta), StrokeKind::Inside);
                }
                // checklist em andamento mostra os passos; as outras situações, o ícone delas (a fazer fica vazia)
                if tm.situacao == Situacao::Andamento && tm.tipo == Tipo::Checklist {
                    let n = tm.itens.iter().filter(|(_, m)| *m).count();
                    p.text(
                        cel.center(),
                        Align2::CENTER_CENTER,
                        format!("{n}/{}", tm.itens.len()),
                        fonte("legenda_m"),
                        tinta,
                    );
                } else if tm.situacao != Situacao::AFazer {
                    visual::icone(
                        &p,
                        icone_situacao(tm.situacao),
                        cel.center() - vec2(8.0, 8.0),
                        16.0,
                        forte,
                    );
                }
                if resp.clicked() {
                    *clique = Some(Clique::NoMes(comp.clone(), t.chave.clone()));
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
                    p.rect_filled(b, 8.0, tema().sobre);
                }
                p.rect_stroke(b, 8.0, Stroke::new(1.0, tema().linha), StrokeKind::Inside);
                p.text(
                    b.center(),
                    Align2::CENTER_CENTER,
                    format!("{txt} ↗"),
                    fonte("legenda_m"),
                    tema().tinta,
                );
                if resp.clicked() {
                    *clique = Some(Clique::Mes(Box::new(AcaoMes::Automacao(
                        aut.clone(),
                        t.empresa.clone(),
                    ))));
                }
            }
            y += alt_linha;
        }
        // legenda
        let mut x = d.left();
        let ly = y + 16.0;
        for s in Situacao::TODAS {
            let (_, _, forte) = cores_situacao(s);
            visual::icone(&p, icone_situacao(s), pos2(x, ly - 7.0), 14.0, forte);
            x += 18.0;
            let wt = medir(ui, s.nome(), fonte("contagem"), f32::INFINITY).x;
            p.text(
                pos2(x, ly),
                Align2::LEFT_CENTER,
                s.nome().to_lowercase(),
                fonte("contagem"),
                tema().apagado,
            );
            x += wt + 14.0;
        }
        p.text(
            pos2(d.right(), ly),
            Align2::RIGHT_CENTER,
            "clique numa casa para abrir a tarefa no Mês",
            fonte("contagem"),
            tema().sutil,
        );
    }
}

/// Uma empresa na lista; `aberta` é `None` sem nenhuma aberta, senão se é esta. Devolve se foi clicada.
fn linha_empresa(ui: &mut Ui, nome: &str, res: &Resumo, alto: f32, aberta: Option<bool>) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::click());
    let p = ui.painter();
    if aberta == Some(true) {
        p.rect_filled(r, 10.0, tema().marcado);
    } else if resp.hovered() {
        p.rect_filled(r, 10.0, tema().sobre);
    }
    let d = r.shrink2(vec2(12.0, 0.0));
    let conta = format!("{}/{}", res.feitas, res.total);
    p.text(
        pos2(d.right(), d.center().y),
        Align2::RIGHT_CENTER,
        &conta,
        fonte("corpo_m"),
        tema().tinta,
    );
    let mut direita = d.right() - 56.0;
    // a barra só com a lista inteira à mostra
    if aberta.is_none() && d.width() > 520.0 {
        let barra =
            Rect::from_min_size(pos2(direita - 240.0, d.center().y - 3.0), vec2(240.0, 6.0));
        p.rect_filled(barra, 3.0, tema().contagem);
        if res.feitas > 0 {
            let w = barra.width() * res.feitas as f32 / res.total as f32;
            p.rect_filled(
                Rect::from_min_size(barra.min, vec2(w.max(6.0), 6.0)),
                3.0,
                tema().verde,
            );
        }
        direita = barra.left() - 20.0;
    }
    let w = direita - d.left();
    let meio = d.center().y;
    texto(
        ui,
        pos2(d.left(), meio - 20.0),
        nome,
        fonte("corpo_m"),
        tema().tinta,
        w,
        1,
    );
    texto(
        ui,
        pos2(d.left(), meio + 2.0),
        &res.frase(),
        fonte("legenda"),
        if res.ruim() {
            tema().vermelho_tinta
        } else {
            tema().apagado
        },
        w,
        1,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// "Balancete 3/8" e, à direita, o prazo.
fn titulo_depto(ui: &mut Ui, d: Depto, tarefas: &[&Tarefa], comp: &str, hoje: NaiveDate) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let feitas = tarefas
        .iter()
        .filter(|t| t.situacao == Situacao::Feita)
        .count();
    let p = ui.painter();
    let y = r.center().y;
    let nome = p.text(
        pos2(r.left(), y),
        Align2::LEFT_CENTER,
        d.nome(),
        fonte("corpo_m"),
        tema().tinta,
    );
    p.text(
        pos2(nome.right() + 8.0, y),
        Align2::LEFT_CENTER,
        format!("{feitas}/{}", tarefas.len()),
        fonte("legenda"),
        tema().apagado,
    );
    let (prazo, cor) = if feitas == tarefas.len() {
        ("tudo feito".to_string(), tema().apagado)
    } else {
        match fechamento::prazo(d, comp).limite {
            Some(l) if l < hoje => (format!("venceu {}", ddmm(l)), tema().vermelho_tinta),
            Some(l) => (format!("até {}", ddmm(l)), tema().apagado),
            None => ("depende da apuração".to_string(), tema().apagado),
        }
    };
    p.text(
        pos2(r.right(), y),
        Align2::RIGHT_CENTER,
        prazo,
        fonte("legenda"),
        cor,
    );
}

enum Toque {
    Linha,
    Botao,
}

/// O que falta na tarefa, ao lado do nome: o motivo, o que a Central viu ou os passos marcados.
fn detalhe(t: &Tarefa) -> String {
    if !t.motivo.is_empty() {
        t.motivo.clone()
    } else if t.tipo == Tipo::Checklist && !t.itens.is_empty() && t.situacao != Situacao::Feita {
        let n = t.itens.iter().filter(|(_, m)| *m).count();
        format!("{n} de {} passos", t.itens.len())
    } else if t.automatica && t.situacao != Situacao::Feita {
        t.visto.clone()
    } else {
        String::new()
    }
}

/// Uma tarefa do checklist: situação, nome com o que falta embaixo e o botão à direita.
fn linha_tarefa(ui: &mut Ui, t: &Tarefa, aberta: bool, na_frente: bool) -> Option<Toque> {
    let feita = t.situacao == Situacao::Feita;
    let sub = detalhe(t);
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(
        vec2(w, if sub.is_empty() { 44.0 } else { 54.0 }),
        Sense::click(),
    );
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let resp = match t.tipo {
        Tipo::Automacao(_) => visual::dica(resp, "Ver a tarefa no Mês", None),
        Tipo::Checklist if aberta => visual::dica(resp, "Esconder os passos", None),
        Tipo::Checklist => visual::dica(resp, "Mostrar os passos", None),
    };
    let p = ui.painter().clone();
    p.hline(r.x_range(), r.top(), Stroke::new(1.0, tema().linha));
    if resp.hovered() {
        p.rect_filled(r.shrink2(vec2(0.0, 2.0)), 8.0, tema().sobre);
    }
    let meio = r.center().y;
    let (_, tinta, forte) = cores_situacao(t.situacao);
    icone(
        &p,
        icone_situacao(t.situacao),
        pos2(r.left() + 6.0, meio - 9.0),
        18.0,
        if feita { tema().sutil } else { forte },
    );
    let rotulo = match t.tipo {
        Tipo::Automacao(_) if na_frente => "Ir para",
        Tipo::Automacao(_) => "Abrir",
        Tipo::Checklist => "Marcar feita",
    };
    let mut direita = r.right();
    let mut toque = resp.clicked().then_some(Toque::Linha);
    if !(feita && t.tipo == Tipo::Checklist) {
        let f = fonte("legenda_m");
        let wb = medir(ui, rotulo, f.clone(), f32::INFINITY).x + 24.0;
        let b = Rect::from_min_size(pos2(r.right() - wb, meio - 15.0), vec2(wb, 30.0));
        let rb = ui
            .interact(b, ui.scope_id().with(("botao", &t.chave)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if rb.hovered() {
            p.rect_filled(b, 8.0, tema().marcado);
        }
        if !feita {
            p.rect_stroke(
                b,
                8.0,
                Stroke::new(1.0, tema().linha_campo),
                StrokeKind::Inside,
            );
        }
        p.text(
            b.center(),
            Align2::CENTER_CENTER,
            rotulo,
            f,
            if feita { tema().apagado } else { tema().tinta },
        );
        if rb.clicked() {
            toque = Some(Toque::Botao);
        }
        direita = b.left() - 12.0;
    }
    let x = r.left() + 36.0;
    let (f, cor) = if feita {
        (fonte("corpo"), tema().apagado)
    } else {
        (fonte("corpo_m"), tema().tinta)
    };
    let nome = galera(ui, &t.nome, f, cor, direita - x, 1);
    let y = if sub.is_empty() {
        meio - nome.size().y / 2.0
    } else {
        meio - 19.0
    };
    p.galley(pos2(x, y), nome, cor);
    if !sub.is_empty() {
        let cor = if matches!(t.situacao, Situacao::Erro | Situacao::Aguardando) {
            tinta
        } else {
            tema().apagado
        };
        texto(
            ui,
            pos2(x, meio + 2.0),
            &sub,
            fonte("legenda"),
            cor,
            direita - x,
            1,
        );
    }
    toque
}

#[cfg(test)]
mod testes {
    use super::super::mes::testes::tarefa;
    use super::*;

    #[test]
    fn resumo_da_empresa() {
        let dia = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let mut v = vec![
            tarefa("Tecmobil", "a", Depto::Balancete, Situacao::Feita),
            tarefa("Tecmobil", "b", Depto::Balancete, Situacao::Erro),
            tarefa("Gabardine", "c", Depto::Balancete, Situacao::Feita),
        ];
        let frase = |v: &[Tarefa], e: &str, d| Resumo::de(v, e, "11/2026", dia(d)).frase();
        assert_eq!(frase(&v, "Tecmobil", 1), "1 com erro");
        assert_eq!(frase(&v, "Tecmobil", 23), "1 com erro, 1 atrasada");
        assert_eq!(frase(&v, "Gabardine", 23), "Mês fechado");
        assert_eq!(frase(&v, "C D F", 23), "Sem tarefas neste mês");
        v[1].situacao = Situacao::AFazer;
        assert_eq!(frase(&v, "Tecmobil", 1), "Em dia");
        let r = Resumo::de(&v, "Tecmobil", "11/2026", dia(1));
        assert_eq!((r.feitas, r.total), (1, 2));
    }

    #[test]
    fn detalhe_mostra_o_que_falta() {
        let mut t = tarefa("Tecmobil", "dep", Depto::Balancete, Situacao::Andamento);
        t.tipo = Tipo::Checklist;
        t.itens = vec![("um".into(), true), ("dois".into(), false)];
        assert_eq!(detalhe(&t), "1 de 2 passos");
        t.motivo = "falta o extrato".into();
        assert_eq!(detalhe(&t), "falta o extrato");
        t.motivo.clear();
        t.situacao = Situacao::Feita;
        assert_eq!(detalhe(&t), "");
    }
}
