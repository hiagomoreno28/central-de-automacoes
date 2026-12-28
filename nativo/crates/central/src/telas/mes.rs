//! Tela do Mês (o "Fechamento do mês", tela inicial pedida pelo escritório): competência com ‹ ›, quatro
//! indicadores e duas visões. No Quadro, a linha do fechamento (prazo de cada departamento nos dias do mês
//! seguinte, com o que já foi feito, a meta e o dia de hoje), filtros e as tarefas por situação, com os próximos
//! passos dos checklists no próprio cartão; a Grade (`grade.rs`) mostra empresas por tarefas. Clicar numa tarefa
//! abre o painel dela: abrir a automação, marcar os passos, mudar a situação e anotar o motivo.

use super::grade;
use crate::{Central, Tela};
use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    UiBuilder,
};
use nucleo::central;
use nucleo::fechamento::{self, Depto, Situacao, Tarefa, Tipo};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use visual::{cor_depto, fonte, icone, medir, tema, Botao, Estilo};

/// cartões por coluna antes do "Ver mais"
const POR_COLUNA: usize = 5;
/// próximos passos do checklist à mostra no cartão; os outros ficam no painel da tarefa
const PASSOS: usize = 3;
/// largura do painel da tarefa aberta
const PAINEL_TAREFA: f32 = 320.0;
/// relê os arquivos (históricos das automações) depois deste tempo
const RELER: Duration = Duration::from_secs(15);

pub(super) const MESES: [&str; 12] = [
    "Janeiro",
    "Fevereiro",
    "Março",
    "Abril",
    "Maio",
    "Junho",
    "Julho",
    "Agosto",
    "Setembro",
    "Outubro",
    "Novembro",
    "Dezembro",
];

/// O que a tela do Mês lê dos arquivos.
pub(crate) struct Dados {
    competencia: String,
    lido: Instant,
    tarefas: Vec<Tarefa>,
    erros_modelo: Vec<String>,
}

impl Dados {
    pub(crate) fn tarefas(&self) -> &[Tarefa] {
        &self.tarefas
    }

    pub(super) fn competencia(&self) -> &str {
        &self.competencia
    }

    pub(super) fn lido(&self) -> Instant {
        self.lido
    }
}

/// O que a pessoa escolheu na tela (fica enquanto a Central estiver aberta).
#[derive(Default)]
pub(crate) struct Estado {
    depto: Option<Depto>,
    empresa: Option<String>,
    /// chave da tarefa aberta no painel
    pub(super) aberta: Option<String>,
    /// motivo sendo digitado (aguardando, com erro)
    motivo: String,
    /// colunas com todos os cartões à mostra
    abertas_todas: HashSet<usize>,
    /// checklists mexidos agora, o último primeiro: ficam em cima da coluna, para continuar marcando
    mexidas: Vec<String>,
    /// filtro da grade
    pub(super) mostrar: grade::Mostrar,
}

pub(super) fn nome_mes(comp: &str) -> String {
    match fechamento::ano_mes(comp) {
        Some((a, m)) => format!("{} {a}", MESES[m as usize - 1]),
        None => comp.to_string(),
    }
}

pub(super) fn ddmm(d: NaiveDate) -> String {
    format!("{:02}/{:02}", d.day(), d.month())
}

/// Fundo, texto e cor forte de cada situação.
pub(super) fn cores_situacao(s: Situacao) -> (Color32, Color32, Color32) {
    let t = tema();
    match s {
        Situacao::AFazer => (t.painel, t.apagado, t.sutil),
        Situacao::Andamento => (t.marcado, t.tinta, t.tinta),
        Situacao::Aguardando => (t.ambar_fundo, t.ambar_tinta, t.ambar),
        Situacao::Erro => (t.vermelho_fundo, t.vermelho_tinta, t.vermelho),
        Situacao::Feita => (t.positivo_fundo, t.positivo, t.verde),
    }
}

/// Selo arredondado com texto (departamento, situação); devolve a largura usada.
pub(super) fn selo(ui: &Ui, canto: egui::Pos2, texto: &str, fundo: Color32, cor: Color32) -> f32 {
    let f = fonte("contagem");
    let w = medir(ui, texto, f.clone(), f32::INFINITY).x + 12.0;
    let r = Rect::from_min_size(canto, vec2(w, 18.0));
    ui.painter().rect_filled(r, 6.0, fundo);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, texto, f, cor);
    w
}

/// Ícone de cada situação: ela nunca aparece só pela cor.
pub(super) fn icone_situacao(s: Situacao) -> &'static str {
    match s {
        Situacao::AFazer => "a_fazer",
        Situacao::Andamento => "andamento",
        Situacao::Aguardando => "relogio",
        Situacao::Erro => "alerta",
        Situacao::Feita => "check",
    }
}

/// Cartão com contorno fino e sombra curta; devolve a área de dentro (18 de margem).
pub(super) fn cartao(ui: &Ui, r: Rect) -> Rect {
    let p = ui.painter();
    p.rect_filled(
        r.translate(vec2(0.0, 1.0)),
        16.0,
        Color32::from_black_alpha(10),
    );
    p.rect_filled(r, 16.0, tema().elevado);
    p.rect_stroke(r, 16.0, Stroke::new(1.0, tema().linha), StrokeKind::Inside);
    r.shrink(18.0)
}

/// Texto quebrado em até `linhas` linhas, cortado com "…".
pub(super) fn texto(
    ui: &Ui,
    pos: egui::Pos2,
    t: &str,
    f: egui::FontId,
    cor: Color32,
    largura: f32,
    linhas: usize,
) -> f32 {
    let g = galera(ui, t, f, cor, largura, linhas);
    let h = g.size().y;
    ui.painter().galley(pos, g, cor);
    h
}

pub(super) fn galera(
    ui: &Ui,
    t: &str,
    f: egui::FontId,
    cor: Color32,
    largura: f32,
    linhas: usize,
) -> Arc<egui::Galley> {
    ui.fonts_mut(|fs| {
        let mut job = egui::text::LayoutJob::simple(t.to_owned(), f, cor, largura);
        job.wrap.max_rows = linhas;
        fs.layout_job(job)
    })
}

impl Central {
    fn dados_mes(&self) -> Dados {
        let base = self.base.clone().unwrap_or_default();
        let regs = central::registros(&base.join("central_historico.json"));
        let historicos: Map<String, Value> = self
            .cat
            .iter()
            .map(|(k, a)| (k.clone(), Value::Object(central::historico_da(&base, a))))
            .collect();
        let (modelo, erros_modelo) = fechamento::ler_modelo(&base);
        let marcacoes = fechamento::marcacoes(&base, &self.competencia);
        let tarefas = fechamento::tarefas(&fechamento::Fontes {
            empresas: &self.empresas,
            cat: &self.cat,
            modelo: &modelo,
            comp: &self.competencia,
            regs: &regs,
            historicos: &historicos,
            marcacoes: &marcacoes,
        });
        Dados {
            competencia: self.competencia.clone(),
            lido: Instant::now(),
            tarefas,
            erros_modelo,
        }
    }

    /// Abre o Mês na competência `comp`, filtrado pela empresa, com a tarefa `chave` no painel.
    pub(crate) fn abrir_no_mes(&mut self, comp: &str, empresa: &str, chave: &str) {
        self.competencia = comp.to_string();
        self.mes_estado.empresa = Some(empresa.to_string());
        self.mes_estado.depto = None;
        self.mes_estado.aberta = Some(chave.to_string());
        self.mes_estado.motivo = String::new();
        self.ir(Tela::Mes);
        self.garantir_mes();
        if let Some(t) = self
            .mes
            .as_ref()
            .and_then(|d| d.tarefas.iter().find(|t| t.chave == chave))
        {
            self.mes_estado.motivo = t.motivo.clone();
        }
    }

    /// Faixa da tarefa em cima de uma automação aberta numa aba (a "tarefa em tela cheia"): de que mês e
    /// departamento ela é, o prazo, a situação (clicar muda) e "Ver no Mês". Sem tarefa para a aba, nada.
    pub(crate) fn faixa_tarefa(&mut self, ui: &mut Ui, aut_id: &str, empresa: &str) {
        if empresa.is_empty() {
            return;
        }
        let chave = fechamento::chave(empresa, aut_id);
        let Some(t) = self
            .mes
            .as_ref()
            .and_then(|d| d.tarefas.iter().find(|t| t.chave == chave))
            .cloned()
        else {
            return;
        };
        // na janela estreita as situações descem para uma segunda linha: ao lado, cobriam o texto
        let duas = ui.available_width() < 860.0;
        let alto = if duas { 88.0 } else { 52.0 };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(r, 14.0, tema().elevado);
        p.rect_stroke(r, 14.0, Stroke::new(1.0, tema().linha), StrokeKind::Inside);
        let mut x = r.left() + 14.0;
        let mut y = r.top() + 26.0;
        let mes = nome_mes(&self.competencia);
        p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            format!("Tarefa de {mes}"),
            fonte("legenda"),
            tema().sutil,
        );
        x += medir(
            ui,
            &format!("Tarefa de {mes}"),
            fonte("legenda"),
            f32::INFINITY,
        )
        .x + 10.0;
        let (_, fundo, cor) = cor_depto(t.depto.nome());
        x += selo(ui, pos2(x, y - 9.0), t.depto.nome(), fundo, cor) + 8.0;
        let prazo = match fechamento::prazo(t.depto, &self.competencia).limite {
            Some(l) => format!("até {}", ddmm(l)),
            None => "depende da apuração".into(),
        };
        p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            prazo,
            fonte("legenda"),
            tema().apagado,
        );
        // à direita: as situações e "Ver no Mês"
        let mut xr = r.right() - 14.0;
        let ver = "Ver no Mês ›";
        let wv = medir(ui, ver, fonte("legenda_m"), f32::INFINITY).x;
        let rv = Rect::from_min_max(pos2(xr - wv, y - 12.0), pos2(xr, y + 12.0));
        let resp = ui
            .interact(rv, ui.scope_id().with("ver_no_mes"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        p.text(
            rv.right_center(),
            Align2::RIGHT_CENTER,
            ver,
            fonte("legenda_m"),
            if resp.hovered() {
                tema().tinta
            } else {
                tema().acento
            },
        );
        let mut acao = None;
        if resp.clicked() {
            acao = Some(None);
        }
        if duas {
            xr = r.right() - 14.0;
            y += 34.0;
        } else {
            xr -= wv + 18.0;
        }
        for s in Situacao::TODAS.into_iter().rev() {
            let (fundo, tinta, forte) = cores_situacao(s);
            let on = s == t.situacao;
            let f = fonte("legenda_m");
            let w = medir(ui, s.nome(), f.clone(), f32::INFINITY).x + 18.0;
            let b = Rect::from_min_max(pos2(xr - w, y - 14.0), pos2(xr, y + 14.0));
            let resp = ui
                .interact(b, ui.scope_id().with(("faixa", s.chave())), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if on {
                p.rect_filled(b, 8.0, fundo);
                p.rect_stroke(b, 8.0, Stroke::new(1.5, forte), StrokeKind::Inside);
            } else {
                p.rect_stroke(
                    b,
                    8.0,
                    Stroke::new(
                        1.0,
                        if resp.hovered() {
                            forte
                        } else {
                            tema().linha_campo
                        },
                    ),
                    StrokeKind::Inside,
                );
            }
            p.text(
                b.center(),
                Align2::CENTER_CENTER,
                s.nome(),
                f,
                if on { tinta } else { tema().apagado },
            );
            if resp.clicked() && !on {
                acao = Some(Some(s));
            }
            xr -= w + 6.0;
        }
        ui.add_space(12.0);
        match acao {
            Some(Some(s)) => self.mudar(&t, s, &t.motivo.clone()),
            Some(None) => {
                let comp = self.competencia.clone();
                self.aba = None;
                self.abrir_no_mes(&comp, empresa, &chave);
            }
            None => {}
        }
    }

    /// Andamento da competência para o pé do menu (lido junto com a tela do Mês).
    pub(crate) fn andamento(&self) -> Option<(String, usize, usize)> {
        self.mes.as_ref().map(|d| {
            let (f, t) = fechamento::contagem(&d.tarefas, None);
            (d.competencia.clone(), f, t)
        })
    }

    /// Lê de novo se mudou a competência ou passou um tempo (uma automação pode ter gravado o histórico).
    pub(crate) fn garantir_mes(&mut self) {
        let velho = self
            .mes
            .as_ref()
            .is_none_or(|d| d.competencia != self.competencia || d.lido.elapsed() > RELER);
        if velho {
            self.mes = Some(self.dados_mes());
        }
    }

    fn mudar(&mut self, tarefa: &Tarefa, s: Situacao, motivo: &str) {
        let Some(base) = self.base.clone() else {
            return;
        };
        let quando = Local::now().naive_local();
        let antes = fechamento::guardada(&base, &self.competencia, &tarefa.chave);
        match fechamento::marcar(&base, &self.competencia, tarefa, s, motivo, quando) {
            Ok(()) => {
                let texto = if s == tarefa.situacao {
                    format!("Motivo salvo: {}, {}", tarefa.nome, tarefa.empresa)
                } else {
                    format!("{}: {}, {}", s.nome(), tarefa.nome, tarefa.empresa)
                };
                self.oferecer_desfazer(texto, &tarefa.chave, antes);
            }
            Err(e) => self.avisar("Mês", format!("Não gravei a situação:\n{e}"), true),
        }
    }

    fn marcar_item(&mut self, tarefa: &Tarefa, i: usize, marcado: bool) {
        let Some(base) = self.base.clone() else {
            return;
        };
        let quando = Local::now().naive_local();
        let antes = fechamento::guardada(&base, &self.competencia, &tarefa.chave);
        match fechamento::marcar_item(&base, &self.competencia, tarefa, i, marcado, quando) {
            Ok(()) => {
                self.mes_estado.mexidas.retain(|c| c != &tarefa.chave);
                self.mes_estado.mexidas.insert(0, tarefa.chave.clone());
                let feito = if marcado { "marcado" } else { "desmarcado" };
                let texto = format!("Passo {feito}: {}, {}", tarefa.nome, tarefa.empresa);
                self.oferecer_desfazer(texto, &tarefa.chave, antes);
            }
            Err(e) => self.avisar("Mês", format!("Não gravei o passo:\n{e}"), true),
        }
    }

    pub(crate) fn tela_mes(&mut self, ui: &mut Ui) {
        self.garantir_mes();
        let dados = self.mes.take().expect("lido acima");
        let hoje = Local::now().date_naive();
        let mut passo = 0;
        let mut acao: Option<AcaoMes> = None;

        let tudo = ui.available_rect_before_wrap();
        ui.allocate_rect(tudo, Sense::hover());
        let aberta = self
            .mes_estado
            .aberta
            .as_ref()
            .and_then(|c| dados.tarefas.iter().find(|t| &t.chave == c))
            .cloned();
        if aberta.is_some() && visual::tecla(ui.ctx(), egui::Key::Escape) {
            acao = Some(AcaoMes::Fechar);
        }
        let grade = ui.data_mut(|d| d.get_persisted::<bool>(id_grade()).unwrap_or(false));
        // na janela estreita a tarefa aberta ocupa o lugar do quadro, até fechar
        if let Some(t) = aberta.as_ref().filter(|_| !grade && tudo.width() <= 760.0) {
            let mut p = ui.new_child(UiBuilder::new().max_rect(tudo));
            self.painel_tarefa(&mut p, t, &mut acao);
            self.mes = Some(dados);
            self.aplicar_mes(acao);
            return;
        }
        let esquerda = if aberta.is_some() && !grade {
            Rect::from_min_max(
                tudo.min,
                pos2(tudo.right() - PAINEL_TAREFA - 20.0, tudo.bottom()),
            )
        } else {
            tudo
        };

        let mut filho = ui.new_child(UiBuilder::new().max_rect(esquerda));
        egui::ScrollArea::vertical()
            .id_salt("mes")
            .auto_shrink([false, false])
            .show(&mut filho, |ui| {
                ui.set_max_width(ui.available_width() - 14.0); // espaço da barra de rolagem
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                self.cabecalho_mes(ui, &dados, hoje, &mut passo, &mut acao);
                ui.add_space(16.0);
                if dados.tarefas.is_empty() {
                    ui.label(
                        egui::RichText::new(
                            "Nenhuma tarefa nesta competência. Verifique o cadastro de empresas.",
                        )
                        .font(fonte("corpo"))
                        .color(tema().apagado),
                    );
                    return;
                }
                if grade {
                    self.grade(ui, &dados, hoje, aberta.as_ref(), &mut acao);
                    ui.add_space(8.0);
                    return;
                }
                indicadores(ui, &dados, hoje);
                ui.add_space(12.0);
                // com uma empresa escolhida, a linha mostra só as tarefas dela
                let vista = Dados {
                    competencia: dados.competencia.clone(),
                    lido: dados.lido,
                    tarefas: dados
                        .tarefas
                        .iter()
                        .filter(|t| {
                            self.mes_estado
                                .empresa
                                .as_ref()
                                .is_none_or(|e| &t.empresa == e)
                        })
                        .cloned()
                        .collect(),
                    erros_modelo: Vec::new(),
                };
                linha_do_fechamento(ui, &vista, hoje);
                ui.add_space(14.0);
                self.filtros(ui, &dados);
                ui.add_space(12.0);
                self.quadro(ui, &dados, hoje, &mut acao);
                if !dados.erros_modelo.is_empty() {
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "fechamento/modelo.json: {}",
                            dados.erros_modelo.join("; ")
                        ))
                        .font(fonte("legenda"))
                        .color(tema().vermelho_tinta),
                    );
                }
                ui.add_space(8.0);
            });

        if let Some(t) = aberta.as_ref().filter(|_| !grade) {
            let r = Rect::from_min_max(pos2(tudo.right() - PAINEL_TAREFA, tudo.top()), tudo.max);
            let mut p = ui.new_child(UiBuilder::new().max_rect(r));
            self.painel_tarefa(&mut p, t, &mut acao);
        }

        self.mes = Some(dados);
        if passo != 0 {
            self.competencia = central::mudar_competencia(&self.competencia, passo);
            self.mes_estado.aberta = None;
        }
        self.aplicar_mes(acao);
    }

    pub(super) fn aplicar_mes(&mut self, acao: Option<AcaoMes>) {
        match acao {
            Some(AcaoMes::Abrir(chave)) => {
                if self.mes_estado.aberta.as_ref() != Some(&chave) {
                    self.mes_estado.motivo = self
                        .mes
                        .as_ref()
                        .and_then(|d| d.tarefas.iter().find(|t| t.chave == chave))
                        .map(|t| t.motivo.clone())
                        .unwrap_or_default();
                }
                self.mes_estado.aberta = Some(chave);
            }
            Some(AcaoMes::Fechar) => self.mes_estado.aberta = None,
            Some(AcaoMes::Situacao(t, s)) => {
                let motivo = if matches!(s, Situacao::Aguardando | Situacao::Erro) {
                    self.mes_estado.motivo.clone()
                } else {
                    String::new()
                };
                self.mudar(&t, s, &motivo);
            }
            Some(AcaoMes::Motivo(t)) => {
                let motivo = self.mes_estado.motivo.clone();
                self.mudar(&t, t.situacao, &motivo);
            }
            Some(AcaoMes::Item(t, i, m)) => self.marcar_item(&t, i, m),
            Some(AcaoMes::Automacao(aut, empresa)) => {
                if let Some(i) = self.empresas.iter().position(|e| e.nome == empresa) {
                    self.executar(&aut, i);
                }
            }
            Some(AcaoMes::Empresa(empresa)) => {
                if let Some(i) = self.empresas.iter().position(|e| e.nome == empresa) {
                    self.ir(Tela::Empresa(i));
                }
            }
            Some(AcaoMes::Lote) => self.fechar_mes(),
            None => {}
        }
    }

    fn cabecalho_mes(
        &mut self,
        ui: &mut Ui,
        dados: &Dados,
        hoje: NaiveDate,
        passo: &mut i32,
        acao: &mut Option<AcaoMes>,
    ) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
        // ‹ Novembro 2026 ›
        let f_titulo = egui::FontId::new(30.0, egui::FontFamily::Name(visual::MEDIO.into()));
        let titulo = nome_mes(&dados.competencia);
        let w = medir(ui, &titulo, f_titulo.clone(), f32::INFINITY).x;
        let seta = |ui: &mut Ui, x: f32, t: &str, id: &str| -> bool {
            let b = Rect::from_min_size(pos2(x, r.top() + 2.0), vec2(28.0, 36.0));
            let resp = ui
                .interact(b, ui.scope_id().with(id), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter().rect_filled(b, 8.0, tema().sobre);
            }
            ui.painter().text(
                b.center(),
                Align2::CENTER_CENTER,
                t,
                fonte("secao"),
                tema().apagado,
            );
            resp.clicked()
        };
        if seta(ui, r.left() - 6.0, "‹", "mes_ant") {
            *passo = -1;
        }
        ui.painter().text(
            pos2(r.left() + 26.0, r.top() + 20.0),
            Align2::LEFT_CENTER,
            &titulo,
            f_titulo,
            tema().tinta,
        );
        if seta(ui, r.left() + 30.0 + w, "›", "mes_prox") {
            *passo = 1;
        }
        // à direita: a visão e o lote
        let dir = Rect::from_min_size(
            pos2(r.left() + 60.0 + w, r.top() + 2.0),
            vec2((r.width() - 60.0 - w).max(0.0), 36.0),
        );
        let mut d = ui.new_child(
            UiBuilder::new()
                .max_rect(dir)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        d.spacing_mut().item_spacing.x = 10.0;
        let lote = d.add(Botao::new("Fechar em lote").estilo(Estilo::Primario));
        if lote.clicked() {
            *acao = Some(AcaoMes::Lote);
        }
        d.spacing_mut().item_spacing.x = 6.0;
        let mut grade = d.data_mut(|m| m.get_persisted::<bool>(id_grade()).unwrap_or(false));
        // da direita para a esquerda
        let itens = [(true, "Grade".to_string()), (false, "Quadro".to_string())];
        if segmentos(&mut d, &itens, &mut grade) {
            d.data_mut(|m| m.insert_persisted(id_grade(), grade));
        }
        texto(
            ui,
            pos2(r.left() + 26.0, r.top() + 42.0),
            &frase(&dados.tarefas, &dados.competencia, hoje),
            fonte("corpo"),
            tema().apagado,
            r.width() - 26.0,
            1,
        );
    }

    fn filtros(&mut self, ui: &mut Ui, dados: &Dados) {
        let est = &mut self.mes_estado;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.spacing_mut().interact_size.y = 30.0;
            let chip = |ui: &mut Ui, t: &str, on: bool, cor: Option<Color32>| -> bool {
                visual::chip(ui, t, on, cor).clicked()
            };
            if chip(ui, "Todos", est.depto.is_none(), None) {
                est.depto = None;
            }
            for d in Depto::TODOS {
                let da_empresa: Vec<Tarefa> = dados
                    .tarefas
                    .iter()
                    .filter(|t| est.empresa.as_ref().is_none_or(|e| &t.empresa == e))
                    .cloned()
                    .collect();
                let (f, t) = fechamento::contagem(&da_empresa, Some(d));
                if t == 0 {
                    continue;
                }
                let txt = format!("{} {f}/{t}", d.nome());
                if chip(ui, &txt, est.depto == Some(d), None) {
                    est.depto = if est.depto == Some(d) { None } else { Some(d) };
                }
            }
            ui.add_space(12.0);
            let mut nomes: Vec<&str> = Vec::new();
            for t in &dados.tarefas {
                if !nomes.contains(&t.empresa.as_str()) {
                    nomes.push(t.empresa.as_str());
                }
            }
            let atual = est
                .empresa
                .clone()
                .unwrap_or_else(|| "Todas as empresas".into());
            egui::ComboBox::from_id_salt("mes_empresa")
                .selected_text(atual)
                .width(200.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(est.empresa.is_none(), "Todas as empresas")
                        .clicked()
                    {
                        est.empresa = None;
                    }
                    for n in nomes {
                        if ui
                            .selectable_label(est.empresa.as_deref() == Some(n), n)
                            .clicked()
                        {
                            est.empresa = Some(n.to_string());
                        }
                    }
                });
        });
    }

    fn quadro(&mut self, ui: &mut Ui, dados: &Dados, hoje: NaiveDate, acao: &mut Option<AcaoMes>) {
        let est = &mut self.mes_estado;
        let mut visiveis: Vec<&Tarefa> = dados
            .tarefas
            .iter()
            .filter(|t| est.depto.is_none_or(|d| t.depto == d))
            .filter(|t| est.empresa.as_ref().is_none_or(|e| &t.empresa == e))
            .collect();
        // em cima, o checklist que a pessoa está marcando; depois, o que passou do limite
        visiveis.sort_by_key(|t| {
            let mexida = est.mexidas.iter().position(|c| c == &t.chave);
            (
                mexida.unwrap_or(usize::MAX),
                !atrasada(t, &dados.competencia, hoje),
            )
        });
        let largura = ui.available_width();
        let vao = 12.0;
        // colunas de no mínimo 150 px; sem espaço para as cinco, elas quebram em mais de uma fileira
        let cols =
            (((largura + vao) / (150.0 + vao)).floor() as usize).clamp(1, Situacao::TODAS.len());
        let lc = (largura - vao * (cols as f32 - 1.0)) / cols as f32;
        let topo = ui.cursor().top();
        let mut fundo_max: f32 = topo;
        let mut topo_fileira = topo;
        for (ci, s) in Situacao::TODAS.into_iter().enumerate() {
            if ci > 0 && ci % cols == 0 {
                topo_fileira = fundo_max + vao;
            }
            let x = ui.max_rect().left() + (ci % cols) as f32 * (lc + vao);
            let lista: Vec<&&Tarefa> = visiveis.iter().filter(|t| t.situacao == s).collect();
            let todas = est.abertas_todas.contains(&ci);
            let mostrar = if todas {
                lista.len()
            } else {
                lista.len().min(POR_COLUNA)
            };
            // medir os cartões primeiro para desenhar o fundo da coluna
            let cartoes: Vec<Cartao> = lista[..mostrar]
                .iter()
                .map(|t| Cartao::medir(ui, t, lc - 16.0, &dados.competencia, hoje))
                .collect();
            let resto = lista.len() - mostrar;
            let rodape = resto > 0 || todas && lista.len() > POR_COLUNA;
            let alt = 44.0
                + cartoes.iter().map(|c| c.alto + 8.0).sum::<f32>()
                + if rodape { 30.0 } else { 0.0 }
                + 2.0;
            let col = Rect::from_min_size(pos2(x, topo_fileira), vec2(lc, alt.max(90.0)));
            ui.painter().rect_filled(col, 16.0, tema().painel);
            ui.painter().text(
                pos2(col.left() + 14.0, col.top() + 22.0),
                Align2::LEFT_CENTER,
                s.nome(),
                fonte("corpo_m"),
                tema().tinta,
            );
            ui.painter().text(
                pos2(col.right() - 14.0, col.top() + 22.0),
                Align2::RIGHT_CENTER,
                lista.len().to_string(),
                fonte("legenda_m"),
                tema().apagado,
            );
            let mut y = col.top() + 44.0;
            for (t, c) in lista.iter().zip(cartoes) {
                let r = Rect::from_min_size(pos2(col.left() + 8.0, y), vec2(lc - 16.0, c.alto));
                y += c.alto + 8.0;
                let selecionada = est.aberta.as_ref() == Some(&t.chave);
                if let Some(a) = c.desenhar(ui, r, t, selecionada) {
                    *acao = Some(a);
                }
            }
            if rodape {
                let txt = if todas {
                    "Mostrar menos".to_string()
                } else {
                    format!("Ver mais {resto}")
                };
                let r = Rect::from_min_size(pos2(col.left() + 8.0, y), vec2(lc - 16.0, 26.0));
                let resp = ui
                    .interact(r, ui.scope_id().with(("mais", ci)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().text(
                    pos2(r.left() + 6.0, r.center().y),
                    Align2::LEFT_CENTER,
                    txt,
                    fonte("legenda_m"),
                    if resp.hovered() {
                        tema().acento
                    } else {
                        tema().apagado
                    },
                );
                if resp.clicked() {
                    if todas {
                        est.abertas_todas.remove(&ci);
                    } else {
                        est.abertas_todas.insert(ci);
                    }
                }
            }
            fundo_max = fundo_max.max(col.bottom());
        }
        ui.allocate_exact_size(vec2(largura, fundo_max - topo), Sense::hover());
    }

    pub(super) fn painel_tarefa(&mut self, ui: &mut Ui, t: &Tarefa, acao: &mut Option<AcaoMes>) {
        let r = ui.max_rect();
        let dentro = cartao(ui, r);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(dentro));
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let comp = self.competencia.clone();
        egui::ScrollArea::vertical()
            .id_salt("painel_tarefa")
            .auto_shrink([false, false])
            .show(&mut ui, |ui| {
                // topo: departamento, prazo e ×
                let (topo, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                let (_, fundo, cor) = cor_depto(t.depto.nome());
                let w = selo(ui, topo.min, t.depto.nome(), fundo, cor);
                let pz = fechamento::prazo(t.depto, &comp);
                let prazo_txt = match pz.limite {
                    Some(l) => format!("até {}", ddmm(l)),
                    None => "depende da apuração".into(),
                };
                ui.painter().text(
                    pos2(topo.left() + w + 8.0, topo.top() + 9.0),
                    Align2::LEFT_CENTER,
                    prazo_txt,
                    fonte("legenda"),
                    tema().apagado,
                );
                let x = Rect::from_center_size(
                    pos2(topo.right() - 10.0, topo.top() + 9.0),
                    vec2(22.0, 22.0),
                );
                let resp = ui
                    .interact(x, ui.scope_id().with("fechar_tarefa"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let resp = visual::dica(resp, "Fechar a tarefa", Some("Esc"));
                icone(
                    ui.painter(),
                    "x",
                    x.min + vec2(3.0, 3.0),
                    16.0,
                    if resp.hovered() {
                        tema().tinta
                    } else {
                        tema().sutil
                    },
                );
                if resp.clicked() {
                    *acao = Some(AcaoMes::Fechar);
                }
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&t.nome)
                        .font(egui::FontId::new(
                            22.0,
                            egui::FontFamily::Name(visual::MEDIO.into()),
                        ))
                        .color(tema().tinta),
                );
                let emp = ui.add(
                    egui::Label::new(
                        egui::RichText::new(&t.empresa)
                            .font(fonte("corpo"))
                            .color(tema().acento),
                    )
                    .sense(Sense::click()),
                );
                if emp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    *acao = Some(AcaoMes::Empresa(t.empresa.clone()));
                }
                ui.add_space(6.0);

                // situação atual e as outras para escolher
                ui.label(
                    egui::RichText::new("Situação")
                        .font(fonte("legenda_m"))
                        .color(tema().sutil),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for s in Situacao::TODAS {
                        let (fundo, cor, forte) = cores_situacao(s);
                        let on = s == t.situacao;
                        let f = fonte("legenda_m");
                        let w = medir(ui, s.nome(), f.clone(), f32::INFINITY).x + 20.0;
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
                        let p = ui.painter();
                        if on {
                            p.rect_filled(r, 8.0, fundo);
                            p.rect_stroke(r, 8.0, Stroke::new(1.5, forte), StrokeKind::Inside);
                        } else {
                            p.rect_stroke(
                                r,
                                8.0,
                                Stroke::new(
                                    1.0,
                                    if resp.hovered() {
                                        forte
                                    } else {
                                        tema().linha_campo
                                    },
                                ),
                                StrokeKind::Inside,
                            );
                        }
                        p.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            s.nome(),
                            f,
                            if on { cor } else { tema().apagado },
                        );
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !on {
                            *acao = Some(AcaoMes::Situacao(t.clone(), s));
                        }
                    }
                });
                // o que a Central viu nos arquivos e se é isso que vale ou a marcação
                if let Some(txt) = texto_visto(t) {
                    ui.label(
                        egui::RichText::new(txt)
                            .font(fonte("legenda"))
                            .color(tema().sutil),
                    );
                }
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Motivo (aguardando ou com erro)")
                        .font(fonte("legenda_m"))
                        .color(tema().sutil),
                );
                let campo = ui.add(
                    egui::TextEdit::multiline(&mut self.mes_estado.motivo)
                        .hint_text("Ex.: falta o OFX do banco")
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                if self.mes_estado.motivo.trim() != t.motivo.trim()
                    && ui.add(Botao::new("Salvar motivo")).clicked()
                {
                    *acao = Some(AcaoMes::Motivo(t.clone()));
                }
                let _ = campo;
                ui.add_space(6.0);

                match &t.tipo {
                    Tipo::Automacao(aut) => {
                        let desc = self
                            .cat
                            .get(aut)
                            .and_then(|a| a.get("descricao"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if !desc.is_empty() {
                            ui.label(
                                egui::RichText::new(desc)
                                    .font(fonte("legenda"))
                                    .color(tema().apagado),
                            );
                        }
                        ui.add_space(4.0);
                        if ui
                            .add(
                                Botao::new("Abrir a automação")
                                    .estilo(Estilo::Primario)
                                    .icone("seta"),
                            )
                            .clicked()
                        {
                            *acao = Some(AcaoMes::Automacao(aut.clone(), t.empresa.clone()));
                        }
                    }
                    Tipo::Checklist => {
                        let feitos = t.itens.iter().filter(|(_, m)| *m).count();
                        ui.label(
                            egui::RichText::new(format!("Passos · {feitos} de {}", t.itens.len()))
                                .font(fonte("legenda_m"))
                                .color(tema().sutil),
                        );
                        for (i, (txt, marcado)) in t.itens.iter().enumerate() {
                            if passo_checklist(ui, txt, *marcado, i) {
                                *acao = Some(AcaoMes::Item(t.clone(), i, !marcado));
                            }
                        }
                    }
                }
                if !t.quando.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("Última mudança: {}", data_br(&t.quando)))
                            .font(fonte("legenda"))
                            .color(tema().sutil),
                    );
                }
            });
    }
}

/// O que a pessoa fez na tela do Mês (aplicado depois de desenhar).
pub(super) enum AcaoMes {
    Abrir(String),
    Fechar,
    Situacao(Tarefa, Situacao),
    Motivo(Tarefa),
    Item(Tarefa, usize, bool),
    Automacao(String, String),
    Empresa(String),
    Lote,
}

/// "2026-12-04 10:05" -> "04/12 às 10:05".
fn data_br(q: &str) -> String {
    match chrono::NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M") {
        Ok(d) => format!("{} às {}", ddmm(d.date()), d.format("%H:%M")),
        Err(_) => q.to_string(),
    }
}

/// O quadro ou a grade: a escolha fica para a próxima vez que abrir a Central.
fn id_grade() -> egui::Id {
    egui::Id::unique("mes_em_grade")
}

/// Passou do limite do departamento e não está feita.
pub(super) fn atrasada(t: &Tarefa, comp: &str, hoje: NaiveDate) -> bool {
    t.situacao != Situacao::Feita
        && fechamento::prazo(t.depto, comp)
            .limite
            .is_some_and(|l| l < hoje)
}

/// Empresas com todas as tarefas feitas, e quantas têm tarefa no mês.
fn empresas_fechadas(tarefas: &[Tarefa]) -> (usize, usize) {
    let mut v: Vec<(&str, bool)> = Vec::new();
    for t in tarefas {
        let feita = t.situacao == Situacao::Feita;
        match v.iter_mut().find(|(e, _)| *e == t.empresa) {
            Some((_, f)) => *f &= feita,
            None => v.push((&t.empresa, feita)),
        }
    }
    (v.iter().filter(|(_, f)| *f).count(), v.len())
}

/// "todas do Balancete" ou "Folha 2, Fiscal 1".
fn por_depto<'a>(tarefas: impl Iterator<Item = &'a Tarefa>) -> String {
    let deptos: Vec<Depto> = tarefas.map(|t| t.depto).collect();
    let partes: Vec<(Depto, usize)> = Depto::TODOS
        .into_iter()
        .map(|d| (d, deptos.iter().filter(|x| **x == d).count()))
        .filter(|(_, n)| *n > 0)
        .collect();
    match partes[..] {
        [(d, 1)] => format!("do departamento {}", d.nome()),
        [(d, _)] => format!("todas: {}", d.nome()),
        _ => partes
            .iter()
            .map(|(d, n)| format!("{} {n}", d.nome()))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// O próximo prazo de um departamento que ainda tem tarefa aberta: o dia e se é a meta (o limite vem depois).
fn proximo_prazo(
    tarefas: &[Tarefa],
    comp: &str,
    hoje: NaiveDate,
) -> Option<(Depto, NaiveDate, bool)> {
    Depto::TODOS
        .into_iter()
        .filter(|d| {
            let (f, t) = fechamento::contagem(tarefas, Some(*d));
            f < t
        })
        .filter_map(|d| {
            let p = fechamento::prazo(d, comp);
            let dia = [p.meta, p.limite]
                .into_iter()
                .flatten()
                .find(|x| *x >= hoje)?;
            Some((d, dia, p.limite != Some(dia)))
        })
        .min_by_key(|(_, dia, _)| *dia)
}

fn daqui(dia: NaiveDate, hoje: NaiveDate) -> String {
    match (dia - hoje).num_days() {
        0 => "hoje".into(),
        1 => "amanhã".into(),
        n => format!("em {n} dias"),
    }
}

/// O subtítulo: o que passou do limite ou, sem atraso, quanto falta.
fn frase(tarefas: &[Tarefa], comp: &str, hoje: NaiveDate) -> String {
    let vencidos: Vec<&str> = Depto::TODOS
        .into_iter()
        .filter(|d| {
            tarefas
                .iter()
                .any(|t| t.depto == *d && atrasada(t, comp, hoje))
        })
        .map(Depto::nome)
        .collect();
    let (f, n) = fechamento::contagem(tarefas, None);
    let resto = match vencidos.split_last() {
        Some((d, [])) => format!("{d} passou do limite com tarefas em aberto."),
        Some((ult, outros)) => format!(
            "{} e {ult} passaram do limite com tarefas em aberto.",
            outros.join(", ")
        ),
        None if n > 0 && f == n => "Tudo feito neste mês.".into(),
        None => "Nenhum departamento passou do limite.".into(),
    };
    format!("Hoje é {}. {resto}", ddmm(hoje))
}

/// Os quatro números do mês; só o que está fora do normal ganha cor.
fn indicadores(ui: &mut Ui, dados: &Dados, hoje: NaiveDate) {
    let (ts, comp) = (&dados.tarefas, dados.competencia.as_str());
    let (fechadas, empresas) = empresas_fechadas(ts);
    let (feitas, total) = fechamento::contagem(ts, None);
    let atrasadas = || ts.iter().filter(|t| atrasada(t, comp, hoje));
    let erros = || ts.iter().filter(|t| t.situacao == Situacao::Erro);
    let cor = |n: usize| {
        if n > 0 {
            tema().vermelho_tinta
        } else {
            tema().tinta
        }
    };
    let (na, ne) = (atrasadas().count(), erros().count());
    let (dia, quem) = match proximo_prazo(ts, comp, hoje) {
        Some((d, dia, meta)) => (
            ddmm(dia),
            format!(
                "{}{}, {}",
                if meta { "meta: " } else { "" },
                d.nome(),
                daqui(dia, hoje)
            ),
        ),
        None => ("-".into(), "nenhum prazo pela frente".into()),
    };
    let itens = [
        (
            "Empresas fechadas",
            format!("{fechadas} de {empresas}"),
            format!("{feitas} de {total} tarefas feitas"),
            tema().tinta,
        ),
        (
            "Atrasadas",
            na.to_string(),
            if na == 0 {
                "nada passou do limite".into()
            } else {
                por_depto(atrasadas())
            },
            cor(na),
        ),
        (
            "Com erro",
            ne.to_string(),
            if ne == 0 {
                "nenhuma tarefa com erro".into()
            } else {
                por_depto(erros())
            },
            cor(ne),
        ),
        ("Prazo mais perto", dia, quem, tema().tinta),
    ];
    let largura = ui.available_width();
    const VAO: f32 = 12.0;
    let cols = if largura >= 680.0 { 4 } else { 2 };
    let w = (largura - VAO * (cols as f32 - 1.0)) / cols as f32;
    let fileiras = itens.len().div_ceil(cols);
    let alto = fileiras as f32 * (88.0 + VAO) - VAO;
    let (r, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
    for (i, (rotulo, valor, sub, cor)) in itens.iter().enumerate() {
        let canto = r.min
            + vec2(
                (i % cols) as f32 * (w + VAO),
                (i / cols) as f32 * (88.0 + VAO),
            );
        let q = Rect::from_min_size(canto, vec2(w, 88.0));
        cartao(ui, q);
        let x = q.left() + 16.0;
        let wt = w - 32.0;
        let f = egui::FontId::new(26.0, egui::FontFamily::Name(visual::MEDIO.into()));
        let y = q.top();
        texto(
            ui,
            pos2(x, y + 11.0),
            rotulo,
            fonte("legenda"),
            tema().apagado,
            wt,
            1,
        );
        texto(ui, pos2(x, y + 27.0), valor, f, *cor, wt, 1);
        texto(
            ui,
            pos2(x, y + 62.0),
            sub,
            fonte("legenda"),
            tema().apagado,
            wt,
            1,
        );
    }
}

/// Botões em que um fica escolhido (Quadro ou Grade, os filtros da grade). Devolve se trocou.
pub(super) fn segmentos<T: PartialEq + Copy>(
    ui: &mut Ui,
    itens: &[(T, String)],
    atual: &mut T,
) -> bool {
    let mut trocou = false;
    for (v, t) in itens {
        if visual::chip(ui, t, v == atual, None).clicked() && v != atual {
            *atual = *v;
            trocou = true;
        }
    }
    trocou
}

/// Os próximos passos do checklist que o cartão mostra: os que faltam, na ordem.
fn passos_do_cartao(t: &Tarefa) -> Vec<usize> {
    if t.situacao == Situacao::Feita {
        return Vec::new();
    }
    t.itens
        .iter()
        .enumerate()
        .filter(|(_, (_, m))| !m)
        .map(|(i, _)| i)
        .take(PASSOS)
        .collect()
}

/// Cartão de uma tarefa no quadro, medido antes de desenhar: o nome e os passos quebram linha.
struct Cartao {
    alto: f32,
    /// nome, empresa e o que falta (prazo ou motivo)
    textos: Vec<Arc<egui::Galley>>,
    passos: Vec<(usize, Arc<egui::Galley>)>,
}

impl Cartao {
    const MARGEM: f32 = 11.0;

    fn medir(ui: &Ui, t: &Tarefa, largura: f32, comp: &str, hoje: NaiveDate) -> Self {
        let w = largura - 2.0 * Self::MARGEM;
        let g = |t: &str, f: &str, cor, w: f32, linhas| galera(ui, t, fonte(f), cor, w, linhas);
        let explicacao = if t.motivo.is_empty() && t.automatica {
            &t.visto
        } else {
            &t.motivo
        };
        let limite = fechamento::prazo(t.depto, comp).limite;
        let (detalhe, cor) = match t.situacao {
            Situacao::Erro if !explicacao.is_empty() => (explicacao.clone(), tema().vermelho_tinta),
            Situacao::Aguardando if !explicacao.is_empty() => {
                (explicacao.clone(), tema().ambar_tinta)
            }
            Situacao::Feita => (t.depto.nome().to_string(), tema().apagado),
            _ => match limite {
                Some(l) if atrasada(t, comp, hoje) => {
                    (format!("venceu {}", ddmm(l)), tema().vermelho_tinta)
                }
                Some(l) => (format!("limite {}", ddmm(l)), tema().apagado),
                None => ("depende da apuração".into(), tema().apagado),
            },
        };
        let mut textos = vec![
            g(&t.nome, "corpo_m", tema().tinta, w - 22.0, 2),
            g(&t.empresa, "legenda", tema().apagado, w, 1),
            g(&detalhe, "legenda", cor, w, 2),
        ];
        let passos: Vec<_> = passos_do_cartao(t)
            .into_iter()
            .map(|i| (i, g(&t.itens[i].0, "legenda", tema().tinta, w - 24.0, 3)))
            .collect();
        if !passos.is_empty() {
            let feitos = t.itens.iter().filter(|(_, m)| *m).count();
            let conta = format!("{feitos} de {} passos feitos", t.itens.len());
            textos.push(g(&conta, "legenda", tema().apagado, w, 1));
        }
        let alto = 2.0 * Self::MARGEM - 2.0
            + textos.iter().map(|g| g.size().y + 2.0).sum::<f32>()
            + passos.iter().map(|(_, g)| Self::alto_passo(g)).sum::<f32>()
            + if passos.is_empty() { 0.0 } else { 14.0 };
        Self {
            alto,
            textos,
            passos,
        }
    }

    fn alto_passo(g: &egui::Galley) -> f32 {
        (g.size().y + 10.0).max(28.0)
    }

    fn desenhar(self, ui: &mut Ui, r: Rect, t: &Tarefa, selecionada: bool) -> Option<AcaoMes> {
        let resp = ui
            .interact(r, ui.scope_id().with(("tarefa", &t.chave)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| {
            let nome = format!("{}, {}", t.nome, t.empresa);
            egui::WidgetInfo::selected(egui::Role::Button, true, selecionada, nome)
        });
        let p = ui.painter().clone();
        p.rect_filled(r, 12.0, tema().elevado);
        let borda = if selecionada || resp.has_focus() {
            Stroke::new(1.5, tema().acento)
        } else if resp.hovered() {
            Stroke::new(1.0, tema().linha_campo)
        } else {
            Stroke::new(1.0, tema().linha)
        };
        p.rect_stroke(r, 12.0, borda, StrokeKind::Inside);
        icone(
            &p,
            icone_situacao(t.situacao),
            pos2(r.right() - Self::MARGEM - 16.0, r.top() + Self::MARGEM),
            16.0,
            cores_situacao(t.situacao).2,
        );
        let x = r.left() + Self::MARGEM;
        let mut y = r.top() + Self::MARGEM;
        let mut acao = resp.clicked().then(|| AcaoMes::Abrir(t.chave.clone()));
        for (k, g) in self.textos.into_iter().enumerate() {
            // o traço separa a tarefa dos passos dela
            if k == 3 {
                y += 5.0;
                p.hline(
                    x..=r.right() - Self::MARGEM,
                    y,
                    Stroke::new(1.0, tema().linha),
                );
                y += 5.0;
            }
            let h = g.size().y;
            p.galley(pos2(x, y), g, tema().tinta);
            y += h + 2.0;
        }
        y += 2.0;
        for (i, g) in self.passos {
            let h = Self::alto_passo(&g);
            let linha = Rect::from_min_size(pos2(r.left() + 4.0, y), vec2(r.width() - 8.0, h));
            y += h;
            let resp = ui
                .interact(
                    linha,
                    ui.scope_id().with(("passo", &t.chave, i)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, false, &t.itens[i].0)
            });
            let caixa = Rect::from_min_size(pos2(x, linha.top() + 6.0), vec2(16.0, 16.0));
            let cor = if resp.hovered() || resp.has_focus() {
                p.rect_filled(linha, 8.0, tema().sobre);
                tema().acento
            } else {
                tema().linha_campo
            };
            p.rect_stroke(caixa, 5.0, Stroke::new(1.5, cor), StrokeKind::Inside);
            p.galley(pos2(x + 24.0, linha.top() + 5.0), g, tema().tinta);
            if resp.clicked() {
                acao = Some(AcaoMes::Item(t.clone(), i, true));
            }
        }
        acao
    }
}

/// A linha do painel da tarefa que diz de onde veio a situação: o que a Central viu nos arquivos (TXT na
/// pasta, revisão, PDF na pasta do mês) ou a abertura no mês; com marcação à mão, ela vale e o visto fica
/// como informação.
fn texto_visto(t: &Tarefa) -> Option<String> {
    match (t.automatica, t.visto.is_empty()) {
        (true, false) => Some(format!("Pela Central: {}.", t.visto)),
        (true, true) if t.situacao == Situacao::Andamento => {
            Some("Em andamento porque a automação foi aberta neste mês.".into())
        }
        (true, true) => None,
        (false, false) => Some(format!(
            "A Central viu: {}. Vale a situação marcada.",
            t.visto
        )),
        (false, true) => None,
    }
}

/// Um passo do checklist: caixinha e texto; devolve se foi clicado.
pub(super) fn passo_checklist(ui: &mut Ui, txt: &str, marcado: bool, i: usize) -> bool {
    let w = ui.available_width();
    let h = medir(ui, txt, fonte("corpo"), w - 52.0).y.max(18.0) + 20.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let _ = i;
    let p = ui.painter();
    let (fundo, borda) = if marcado {
        (tema().painel, tema().linha)
    } else {
        (
            tema().elevado,
            if resp.hovered() {
                tema().linha_campo
            } else {
                tema().linha
            },
        )
    };
    p.rect_filled(r, 12.0, fundo);
    p.rect_stroke(r, 12.0, Stroke::new(1.0, borda), StrokeKind::Inside);
    let caixa = Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 10.0), vec2(20.0, 20.0));
    if marcado {
        p.rect_filled(caixa, 6.0, tema().verde);
        icone(
            p,
            "check",
            caixa.min + vec2(2.0, 2.0),
            16.0,
            tema().sobre_forte,
        );
    } else {
        p.rect_stroke(
            caixa,
            6.0,
            Stroke::new(2.0, tema().linha_campo),
            StrokeKind::Inside,
        );
    }
    texto(
        ui,
        pos2(r.left() + 42.0, r.top() + 10.0),
        txt,
        fonte("corpo"),
        if marcado { tema().sutil } else { tema().tinta },
        w - 52.0,
        3,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A linha do fechamento: os dias do mês seguinte até o último limite, com a faixa de cada departamento
/// (do dia 1 ao limite), o que já foi feito, a meta (◆), o limite e o dia de hoje.
fn linha_do_fechamento(ui: &mut Ui, dados: &Dados, hoje: NaiveDate) {
    let Some((ano, mes)) = fechamento::mes_do_fechamento(&dados.competencia) else {
        return;
    };
    let deptos: Vec<Depto> = Depto::TODOS
        .into_iter()
        .filter(|d| fechamento::contagem(&dados.tarefas, Some(*d)).1 > 0)
        .collect();
    let ultimo = Depto::TODOS
        .into_iter()
        .filter_map(|d| fechamento::prazo(d, &dados.competencia).limite)
        .map(|d| d.day())
        .max()
        .unwrap_or(25)
        .max(10);
    const FAIXA: f32 = 30.0;
    let alto = 26.0 + deptos.len() as f32 * FAIXA + 4.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto + 28.0), Sense::hover());
    cartao(ui, r);
    let d = r.shrink2(vec2(18.0, 14.0));
    let p = ui.painter();
    p.text(
        pos2(d.left(), d.top() + 11.0),
        Align2::LEFT_CENTER,
        MESES[mes as usize - 1].to_lowercase(),
        fonte("legenda"),
        tema().apagado,
    );
    // à esquerda o departamento, à direita o prazo escrito (na janela estreita, só o limite)
    let largo = d.width() >= 720.0;
    let (rotulo, prazo_w) = if largo {
        (140.0, 190.0)
    } else {
        (132.0, 104.0)
    };
    let x0 = d.left() + rotulo;
    let largura = d.width() - rotulo - prazo_w;
    let dia_w = largura / ultimo as f32;
    let xd = |dia: f32| x0 + (dia - 1.0) * dia_w;
    // cabeçalho dos dias
    let y_dias = d.top() + 11.0;
    for dia in 1..=ultimo {
        let data = NaiveDate::from_ymd_opt(ano, mes, dia).expect("dia do mês");
        let util = fechamento::dia_util(data);
        let cel = Rect::from_min_size(pos2(xd(dia as f32), y_dias - 10.0), vec2(dia_w, 20.0))
            .shrink2(vec2(1.0, 0.0));
        if data == hoje {
            let q = Rect::from_center_size(cel.center(), vec2(cel.width().max(20.0), 20.0));
            p.rect_filled(q, 6.0, tema().tinta);
        }
        let perto = hoje.year() == ano && hoje.month() == mes && hoje.day().abs_diff(dia) == 1;
        if dia_w >= 18.0 || data == hoje || dia % 2 == 1 && !perto {
            p.text(
                cel.center(),
                Align2::CENTER_CENTER,
                dia.to_string(),
                fonte("contagem"),
                if data == hoje {
                    tema().elevado
                } else if util {
                    tema().apagado
                } else {
                    tema().inativo
                },
            );
        }
    }
    // hoje: linha atrás das faixas, para não cortar o que elas mostram
    let mut y = y_dias + 15.0;
    let fim = y + deptos.len() as f32 * FAIXA;
    if hoje.year() == ano && hoje.month() == mes && hoje.day() <= ultimo {
        let x = xd(hoje.day() as f32 + 0.5);
        p.vline(x, y..=fim, Stroke::new(1.0, tema().sutil));
    }
    for dep in &deptos {
        let (feitas, total) = fechamento::contagem(&dados.tarefas, Some(*dep));
        let meio = y + FAIXA / 2.0;
        p.text(
            pos2(d.left(), meio),
            Align2::LEFT_CENTER,
            dep.nome(),
            fonte("corpo_m"),
            tema().tinta,
        );
        p.text(
            pos2(x0 - 14.0, meio),
            Align2::RIGHT_CENTER,
            format!("{feitas}/{total}"),
            fonte("legenda"),
            tema().apagado,
        );
        let pz = fechamento::prazo(*dep, &dados.competencia);
        let (y0, y1) = (meio - 8.0, meio + 8.0);
        let venceu = feitas < total && pz.limite.is_some_and(|l| l < hoje);
        let ate = pz.limite.map_or(x0 + largura, |l| xd(l.day() as f32 + 1.0));
        let banda = Rect::from_min_max(pos2(x0, y0), pos2(ate, y1));
        if pz.limite.is_some() {
            p.rect_filled(banda, 6.0, tema().marcado);
        } else {
            p.rect_filled(banda, 6.0, tema().elevado);
            p.rect_stroke(
                banda,
                6.0,
                Stroke::new(1.0, tema().linha_campo),
                StrokeKind::Inside,
            );
        }
        if feitas > 0 {
            let w = banda.width() * feitas as f32 / total as f32;
            p.rect_filled(
                Rect::from_min_size(banda.min, vec2(w, banda.height())),
                6.0,
                tema().verde,
            );
        }
        if let Some(lim) = pz.limite {
            let cor = if venceu {
                tema().vermelho
            } else {
                tema().apagado
            };
            let marco = Rect::from_min_max(pos2(ate - 1.0, y0 - 3.0), pos2(ate + 1.0, y1 + 3.0));
            p.rect_filled(marco, 0.0, cor);
            if let Some(meta) = pz.meta.filter(|m| *m != lim) {
                let c = pos2(xd(meta.day() as f32 + 0.5), meio);
                let s = 5.5;
                p.add(Shape::convex_polygon(
                    vec![
                        c + vec2(0.0, -s),
                        c + vec2(s, 0.0),
                        c + vec2(0.0, s),
                        c + vec2(-s, 0.0),
                    ],
                    tema().elevado,
                    Stroke::new(1.5, tema().apagado),
                ));
            }
        }
        let xp = x0 + largura + 14.0;
        match (pz.limite, pz.meta) {
            _ if feitas == total => {
                let f = fonte("legenda");
                p.text(
                    pos2(xp, meio),
                    Align2::LEFT_CENTER,
                    "tudo feito",
                    f,
                    tema().apagado,
                );
            }
            (Some(l), _) if venceu => {
                let t = format!("venceu {}", ddmm(l));
                let f = fonte("legenda_m");
                p.text(
                    pos2(xp, meio),
                    Align2::LEFT_CENTER,
                    t,
                    f,
                    tema().vermelho_tinta,
                );
            }
            (Some(l), meta) => {
                let mut x = xp;
                if let Some(m) = meta.filter(|m| *m != l && largo) {
                    let t = format!("meta {}", ddmm(m));
                    let f = fonte("legenda");
                    let q = p.text(pos2(x, meio), Align2::LEFT_CENTER, t, f, tema().apagado);
                    x = q.right() + 14.0;
                }
                let t = format!("limite {}", ddmm(l));
                let f = fonte("legenda_m");
                p.text(pos2(x, meio), Align2::LEFT_CENTER, t, f, tema().tinta);
            }
            (None, _) => {
                let t = if largo {
                    "depende da apuração"
                } else {
                    "sem data fixa"
                };
                let f = fonte("legenda");
                p.text(pos2(xp, meio), Align2::LEFT_CENTER, t, f, tema().apagado);
            }
        }
        y += FAIXA;
    }
}

#[cfg(test)]
pub(super) mod testes {
    use super::*;

    pub(crate) fn tarefa(empresa: &str, id: &str, depto: Depto, situacao: Situacao) -> Tarefa {
        Tarefa {
            chave: fechamento::chave(empresa, id),
            empresa: empresa.into(),
            id: id.into(),
            nome: id.into(),
            depto,
            tipo: Tipo::Automacao(id.into()),
            situacao,
            automatica: false,
            visto: String::new(),
            visto_em: None,
            motivo: String::new(),
            itens: Vec::new(),
            quando: String::new(),
            eventos: Vec::new(),
        }
    }

    fn dia(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    #[test]
    fn numeros_do_mes() {
        // novembro/2026: Folha até 10/12, Balancete até 07/12, Fiscal com meta em 15/12
        let v = [
            tarefa("Tecmobil", "folha", Depto::Folha, Situacao::Feita),
            tarefa("Tecmobil", "estoque", Depto::Balancete, Situacao::Feita),
            tarefa("Gabardine", "folha", Depto::Folha, Situacao::Feita),
            tarefa(
                "Gabardine",
                "estoque",
                Depto::Balancete,
                Situacao::Aguardando,
            ),
            tarefa("Gabardine", "efd_icms", Depto::Fiscal, Situacao::AFazer),
            tarefa("Gabardine", "dctfweb", Depto::Impostos, Situacao::AFazer),
        ];
        assert_eq!(empresas_fechadas(&v), (1, 2));
        let atrasadas = |d: u32| {
            v.iter()
                .filter(|t| atrasada(t, "11/2026", dia(d)))
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>()
        };
        assert!(atrasadas(7).is_empty(), "no dia do limite ainda dá tempo");
        assert_eq!(atrasadas(8), ["estoque"]);
        assert_eq!(
            proximo_prazo(&v, "11/2026", dia(8)),
            Some((Depto::Fiscal, dia(15), true)),
            "a Folha já está feita"
        );
        assert_eq!(
            frase(&v, "11/2026", dia(8)),
            "Hoje é 08/12. Balancete passou do limite com tarefas em aberto."
        );
        assert_eq!(por_depto(v[3..5].iter()), "Balancete 1, Fiscal 1");
        assert_eq!(por_depto(v[..1].iter()), "do departamento Folha");
    }

    #[test]
    fn cartao_mostra_os_proximos_passos() {
        let mut t = tarefa("Tecmobil", "dctfweb", Depto::Impostos, Situacao::Andamento);
        t.tipo = Tipo::Checklist;
        t.itens = [true, false, true, false, false, false]
            .iter()
            .map(|m| ("passo".to_string(), *m))
            .collect();
        assert_eq!(passos_do_cartao(&t), [1, 3, 4]);
        t.situacao = Situacao::Feita;
        assert!(passos_do_cartao(&t).is_empty());
    }
}
