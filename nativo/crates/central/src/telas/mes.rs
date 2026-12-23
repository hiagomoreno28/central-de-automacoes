//! Tela do Mês (o "Fechamento do mês", tela inicial pedida pelo escritório): competência com ‹ ›, andamento,
//! a linha do fechamento (prazo de cada departamento nos dias do mês seguinte, com o que já foi feito, a
//! meta e o dia de hoje), filtros e o quadro das tarefas por situação. Clicar numa tarefa abre o painel dela
//! à direita: abrir a automação, marcar os passos do checklist, mudar a situação e anotar o motivo.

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
use std::time::{Duration, Instant};
use visual::{cor_depto, fonte, icone, medir, tema, Botao, Estilo};

/// cartões por coluna antes do "+ N tarefas"
const POR_COLUNA: usize = 6;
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
}

/// O que a pessoa escolheu na tela (fica enquanto a Central estiver aberta).
#[derive(Default)]
pub(crate) struct Estado {
    depto: Option<Depto>,
    empresa: Option<String>,
    /// chave da tarefa aberta no painel
    aberta: Option<String>,
    /// motivo sendo digitado (aguardando, com erro)
    motivo: String,
    /// colunas com todos os cartões à mostra
    abertas_todas: HashSet<usize>,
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
    let g = ui.fonts_mut(|fs| {
        let mut job = egui::text::LayoutJob::simple(t.to_owned(), f, cor, largura);
        job.wrap.max_rows = linhas;
        fs.layout_job(job)
    });
    let h = g.size().y;
    ui.painter().galley(pos, g, cor);
    h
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
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(r, 14.0, tema().elevado);
        p.rect_stroke(r, 14.0, Stroke::new(1.0, tema().linha), StrokeKind::Inside);
        let mut x = r.left() + 14.0;
        let y = r.center().y;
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
        xr -= wv + 18.0;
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
        let esquerda = if aberta.is_some() && tudo.width() > 760.0 {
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
                self.cabecalho_mes(ui, &dados, hoje, &mut passo);
                ui.add_space(20.0);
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
                ui.add_space(18.0);
                self.filtros(ui, &dados);
                ui.add_space(12.0);
                self.quadro(ui, &dados, &mut acao);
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

        if let Some(t) = &aberta {
            if tudo.width() > 760.0 {
                let r =
                    Rect::from_min_max(pos2(tudo.right() - PAINEL_TAREFA, tudo.top()), tudo.max);
                let mut p = ui.new_child(UiBuilder::new().max_rect(r));
                self.painel_tarefa(&mut p, t, &mut acao);
            }
        }

        self.mes = Some(dados);
        if passo != 0 {
            self.competencia = central::mudar_competencia(&self.competencia, passo);
            self.mes_estado.aberta = None;
        }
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
            None => {}
        }
    }

    fn cabecalho_mes(&mut self, ui: &mut Ui, dados: &Dados, hoje: NaiveDate, passo: &mut i32) {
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
        let (feitas, total) = fechamento::contagem(&dados.tarefas, None);
        let mut sub = format!("{feitas} de {total} tarefas feitas · hoje é {}", ddmm(hoje));
        if let Some((nome, dia)) = proximo_prazo(dados, hoje) {
            let quando = match (dia - hoje).num_days() {
                0 => "hoje".to_string(),
                1 => "amanhã".to_string(),
                _ => format!("em {}", ddmm(dia)),
            };
            sub.push_str(&format!(" · {nome} vence {quando}"));
        }
        ui.painter().text(
            pos2(r.left() + 26.0, r.top() + 50.0),
            Align2::LEFT_CENTER,
            sub,
            fonte("corpo"),
            tema().apagado,
        );
        // anel do andamento, à direita
        let c = pos2(r.right() - 34.0, r.center().y);
        anel(
            ui,
            c,
            28.0,
            if total == 0 {
                0.0
            } else {
                feitas as f32 / total as f32
            },
        );
        let pct = (feitas * 100).checked_div(total).unwrap_or(0);
        ui.painter().text(
            c,
            Align2::CENTER_CENTER,
            format!("{pct}%"),
            fonte("corpo_m"),
            tema().tinta,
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

    fn quadro(&mut self, ui: &mut Ui, dados: &Dados, acao: &mut Option<AcaoMes>) {
        let est = &mut self.mes_estado;
        let visiveis: Vec<&Tarefa> = dados
            .tarefas
            .iter()
            .filter(|t| est.depto.is_none_or(|d| t.depto == d))
            .filter(|t| est.empresa.as_ref().is_none_or(|e| &t.empresa == e))
            .collect();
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
            let alturas: Vec<f32> = lista[..mostrar].iter().map(|_| 70.0).collect();
            let resto = lista.len() - mostrar;
            let alt = 44.0
                + alturas.iter().map(|h| h + 8.0).sum::<f32>()
                + if resto > 0 || todas && lista.len() > POR_COLUNA {
                    30.0
                } else {
                    0.0
                }
                + 6.0;
            let col = Rect::from_min_size(pos2(x, topo_fileira), vec2(lc, alt.max(120.0)));
            ui.painter().rect_filled(col, 16.0, tema().painel);
            let (_, _, forte) = cores_situacao(s);
            icone(
                ui.painter(),
                icone_situacao(s),
                pos2(col.left() + 10.0, col.top() + 15.0),
                14.0,
                forte,
            );
            ui.painter().text(
                pos2(col.left() + 28.0, col.top() + 22.0),
                Align2::LEFT_CENTER,
                s.nome(),
                fonte("legenda_m"),
                tema().tinta,
            );
            ui.painter().text(
                pos2(col.right() - 14.0, col.top() + 22.0),
                Align2::RIGHT_CENTER,
                lista.len().to_string(),
                fonte("legenda_m"),
                tema().sutil,
            );
            let mut y = col.top() + 44.0;
            for t in &lista[..mostrar] {
                let r = Rect::from_min_size(pos2(col.left() + 8.0, y), vec2(lc - 16.0, 70.0));
                let selecionada = est.aberta.as_ref() == Some(&t.chave);
                if cartao_tarefa(ui, r, t, selecionada, dados) {
                    *acao = Some(AcaoMes::Abrir(t.chave.clone()));
                }
                y += 78.0;
            }
            if resto > 0 || todas && lista.len() > POR_COLUNA {
                let txt = if todas {
                    "mostrar menos".to_string()
                } else {
                    format!("+ {resto} tarefas")
                };
                let r = Rect::from_min_size(pos2(col.left() + 8.0, y), vec2(lc - 16.0, 26.0));
                let resp = ui
                    .interact(r, ui.scope_id().with(("mais", ci)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().text(
                    pos2(r.left() + 6.0, r.center().y),
                    Align2::LEFT_CENTER,
                    txt,
                    fonte("legenda"),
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

    fn painel_tarefa(&mut self, ui: &mut Ui, t: &Tarefa, acao: &mut Option<AcaoMes>) {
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
enum AcaoMes {
    Abrir(String),
    Fechar,
    Situacao(Tarefa, Situacao),
    Motivo(Tarefa),
    Item(Tarefa, usize, bool),
    Automacao(String, String),
    Empresa(String),
}

/// "2026-12-04 10:05" -> "04/12 às 10:05".
fn data_br(q: &str) -> String {
    match chrono::NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M") {
        Ok(d) => format!("{} às {}", ddmm(d.date()), d.format("%H:%M")),
        Err(_) => q.to_string(),
    }
}

/// O próximo prazo (meta ou limite) de um departamento que ainda tem tarefa aberta.
fn proximo_prazo(dados: &Dados, hoje: NaiveDate) -> Option<(&'static str, NaiveDate)> {
    Depto::TODOS
        .into_iter()
        .filter(|d| {
            let (f, t) = fechamento::contagem(&dados.tarefas, Some(*d));
            f < t
        })
        .filter_map(|d| {
            let p = fechamento::prazo(d, &dados.competencia);
            [p.meta, p.limite]
                .into_iter()
                .flatten()
                .filter(|x| *x >= hoje)
                .min()
                .map(|x| (d.nome(), x))
        })
        .min_by_key(|(_, x)| *x)
}

fn anel(ui: &Ui, c: egui::Pos2, raio: f32, frac: f32) {
    let p = ui.painter();
    p.circle_stroke(c, raio, Stroke::new(7.0, tema().painel));
    if frac > 0.0 {
        let n = 64;
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2
                    + std::f32::consts::TAU * frac * i as f32 / n as f32;
                c + vec2(a.cos(), a.sin()) * raio
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(7.0, tema().verde)));
    }
}

/// Cartão de uma tarefa no quadro; devolve se foi clicado.
fn cartao_tarefa(ui: &mut Ui, r: Rect, t: &Tarefa, selecionada: bool, dados: &Dados) -> bool {
    let resp = ui
        .interact(r, ui.scope_id().with(("tarefa", &t.chave)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    p.rect_filled(r, 12.0, tema().elevado);
    if selecionada {
        p.rect_stroke(r, 12.0, Stroke::new(1.5, tema().tinta), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_stroke(
            r,
            12.0,
            Stroke::new(1.0, tema().linha_campo),
            StrokeKind::Inside,
        );
    }
    let (_, fundo, cor) = cor_depto(t.depto.nome());
    let mut x = r.left() + 10.0;
    x += selo(ui, pos2(x, r.top() + 10.0), t.depto.nome(), fundo, cor) + 6.0;
    if t.tipo == Tipo::Checklist {
        let feitos = t.itens.iter().filter(|(_, m)| *m).count();
        selo(
            ui,
            pos2(x, r.top() + 10.0),
            &format!("{feitos}/{}", t.itens.len()),
            tema().painel,
            tema().apagado,
        );
    }
    texto(
        ui,
        pos2(r.left() + 10.0, r.top() + 32.0),
        &t.nome,
        fonte("corpo_m"),
        tema().tinta,
        r.width() - 20.0,
        1,
    );
    let explicacao = if t.motivo.is_empty() && t.automatica {
        &t.visto
    } else {
        &t.motivo
    };
    let (detalhe, cor) = match t.situacao {
        Situacao::Aguardando | Situacao::Erro if !explicacao.is_empty() => (
            format!("{} · {}", t.empresa, explicacao),
            if t.situacao == Situacao::Erro {
                tema().vermelho_tinta
            } else {
                tema().ambar_tinta
            },
        ),
        Situacao::Feita => (t.empresa.clone(), tema().positivo),
        _ => {
            let pz = fechamento::prazo(t.depto, &dados.competencia).limite;
            match pz {
                Some(l) => (format!("{} · até {}", t.empresa, ddmm(l)), tema().apagado),
                None => (t.empresa.clone(), tema().apagado),
            }
        }
    };
    texto(
        ui,
        pos2(r.left() + 10.0, r.top() + 50.0),
        &detalhe,
        fonte("legenda"),
        cor,
        r.width() - 20.0,
        1,
    );
    resp.clicked()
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
fn passo_checklist(ui: &mut Ui, txt: &str, marcado: bool, i: usize) -> bool {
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
    let alto = 18.0 + 22.0 + 30.0 + deptos.len() as f32 * 40.0 + 6.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto + 36.0), Sense::hover());
    let d = cartao(ui, r);
    let p = ui.painter();
    p.text(
        d.min,
        Align2::LEFT_TOP,
        "Linha do fechamento",
        fonte("nav"),
        tema().tinta,
    );
    let w_t = medir(ui, "Linha do fechamento", fonte("nav"), f32::INFINITY).x;
    p.text(
        pos2(d.left() + w_t + 12.0, d.top() + 3.0),
        Align2::LEFT_TOP,
        format!(
            "{} · faixa = prazo, preenchido = feito, losango = meta",
            MESES[mes as usize - 1].to_lowercase()
        ),
        fonte("legenda"),
        tema().sutil,
    );
    let rotulo = 130.0;
    let x0 = d.left() + rotulo;
    let largura = d.width() - rotulo;
    let dia_w = largura / ultimo as f32;
    let xd = |dia: f32| x0 + (dia - 1.0) * dia_w;
    // cabeçalho dos dias
    let y_dias = d.top() + 40.0;
    for dia in 1..=ultimo {
        let data = NaiveDate::from_ymd_opt(ano, mes, dia).expect("dia do mês");
        let util = fechamento::dia_util(data);
        let cel = Rect::from_min_size(pos2(xd(dia as f32), y_dias - 11.0), vec2(dia_w, 22.0))
            .shrink2(vec2(1.0, 0.0));
        if data == hoje {
            p.rect_filled(cel, 6.0, tema().tinta);
        } else if !util {
            p.rect_filled(cel, 6.0, tema().painel);
        }
        if dia_w >= 18.0 || dia % 2 == 1 || data == hoje {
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
    let mut y = y_dias + 26.0;
    for dep in &deptos {
        let (feitas, total) = fechamento::contagem(&dados.tarefas, Some(*dep));
        let (forte, fundo, tinta) = cor_depto(dep.nome());
        p.text(
            pos2(d.left(), y + 10.0),
            Align2::LEFT_CENTER,
            dep.nome(),
            fonte("corpo_m"),
            tema().tinta,
        );
        p.text(
            pos2(d.left(), y + 27.0),
            Align2::LEFT_CENTER,
            format!("{feitas}/{total}"),
            fonte("legenda"),
            tema().sutil,
        );
        let pz = fechamento::prazo(*dep, &dados.competencia);
        let banda_y = Rect::from_min_size(pos2(x0, y + 4.0), vec2(0.0, 26.0));
        match pz.limite {
            Some(lim) => {
                let fim = xd(lim.day() as f32 + 1.0);
                let banda =
                    Rect::from_min_max(pos2(x0, banda_y.top()), pos2(fim, banda_y.bottom()));
                p.rect_filled(banda, 8.0, fundo);
                if total > 0 && feitas > 0 {
                    let w = banda.width() * feitas as f32 / total as f32;
                    p.rect_filled(
                        Rect::from_min_size(banda.min, vec2(w, banda.height())),
                        8.0,
                        forte,
                    );
                }
                if let Some(meta) = pz.meta.filter(|m| *m != lim) {
                    let c = pos2(xd(meta.day() as f32 + 0.5), banda.center().y);
                    let s = 6.0;
                    p.add(Shape::convex_polygon(
                        vec![
                            c + vec2(0.0, -s),
                            c + vec2(s, 0.0),
                            c + vec2(0.0, s),
                            c + vec2(-s, 0.0),
                        ],
                        tema().verde,
                        Stroke::new(1.5, tema().elevado),
                    ));
                }
                let txt = format!("até {}", ddmm(lim));
                let w_txt = medir(ui, &txt, fonte("contagem"), f32::INFINITY).x;
                if banda.width() > w_txt + 70.0 {
                    // no pedaço preenchido o texto troca de cor, para continuar legível nos dois lados
                    let cheio = banda.width() * feitas as f32 / total.max(1) as f32;
                    let mut pintado = banda;
                    pintado.set_width(cheio);
                    let mut resto = banda;
                    resto.min.x += cheio;
                    for (area, cor_txt) in [(resto, tinta), (pintado, tema().sobre_forte)] {
                        p.with_clip_rect(area.intersect(p.clip_rect())).text(
                            pos2(banda.right() - 8.0, banda.center().y),
                            Align2::RIGHT_CENTER,
                            &txt,
                            fonte("contagem"),
                            cor_txt,
                        );
                    }
                } else {
                    // faixa curta: o prazo fica do lado de fora
                    p.text(
                        pos2(banda.right() + 8.0, banda.center().y),
                        Align2::LEFT_CENTER,
                        txt,
                        fonte("contagem"),
                        tinta,
                    );
                }
            }
            None => {
                let banda = Rect::from_min_max(
                    pos2(x0, banda_y.top()),
                    pos2(x0 + largura, banda_y.bottom()),
                );
                p.rect_stroke(
                    banda,
                    8.0,
                    Stroke::new(1.0, forte.gamma_multiply(0.5)),
                    StrokeKind::Inside,
                );
                if total > 0 && feitas > 0 {
                    let w = banda.width() * feitas as f32 / total as f32;
                    p.rect_filled(
                        Rect::from_min_size(banda.min, vec2(w, banda.height())),
                        8.0,
                        fundo,
                    );
                }
                p.text(
                    pos2(banda.left() + 10.0, banda.center().y),
                    Align2::LEFT_CENTER,
                    "depende da apuração · conferir na Receita",
                    fonte("legenda"),
                    tinta,
                );
            }
        }
        y += 40.0;
    }
    // hoje: linha vertical sobre as faixas
    if hoje.year() == ano && hoje.month() == mes && hoje.day() <= ultimo {
        let x = xd(hoje.day() as f32 + 0.5);
        p.line_segment(
            [pos2(x, y_dias + 12.0), pos2(x, y - 6.0)],
            Stroke::new(2.0, tema().tinta),
        );
    }
}
