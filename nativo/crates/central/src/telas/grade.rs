//! A segunda visão do Mês (design de 23/12/2026): uma linha por empresa e uma coluna por tarefa, com a situação de
//! cada uma. O que está feito fica apagado; embaixo, "Precisa de você" junta o que está com erro ou aguardando.

use super::mes::{
    atrasada, cartao, cores_situacao, ddmm, icone_situacao, segmentos, texto, AcaoMes, Dados,
};
use crate::Central;
use chrono::NaiveDate;
use eframe::egui::{
    self, pos2, vec2, Align2, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder,
};
use nucleo::fechamento::{self, Depto, Situacao, Tarefa};
use visual::{fonte, icone, medir, tema};

const NOME: f32 = 132.0;
const FEITAS: f32 = 58.0;
/// menos que isto por coluna e a grade rola para o lado
const COLUNA: f32 = 46.0;
const LINHA: f32 = 42.0;
const PRAZOS: f32 = 62.0;
const TITULOS: f32 = 40.0;
const PAINEL: f32 = 500.0;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mostrar {
    #[default]
    Tudo,
    Falta,
    Travadas,
}

impl Mostrar {
    fn vale(self, s: Situacao) -> bool {
        match self {
            Mostrar::Tudo => true,
            Mostrar::Falta => s != Situacao::Feita,
            Mostrar::Travadas => travada(s),
        }
    }
}

fn travada(s: Situacao) -> bool {
    matches!(s, Situacao::Aguardando | Situacao::Erro)
}

/// As tarefas conhecidas na ordem do trabalho dentro do departamento, com o nome curto do título.
const ORDEM: [(&str, &str); 18] = [
    ("folha", "Folha"),
    ("conferencia_folha", "Conf. folha"),
    ("importacao_extrato", "Extrato"),
    ("conciliacao_bancaria", "Banco"),
    ("conciliacao_cartoes", "Cartões"),
    ("conciliacao_fornecedores", "Fornec."),
    ("estoque", "Estoque"),
    ("rj", "Recup. judicial"),
    ("depreciacao", "Deprec."),
    ("revisao_balancete", "Revisão"),
    ("efd_icms", "EFD ICMS"),
    ("efd_contribuicoes", "EFD Contrib."),
    ("servicos_tomados", "Serv. tom."),
    ("conferencia_xml", "XML"),
    ("revisao_fiscal", "Fiscal × Bal."),
    ("parcelamentos", "Parcel."),
    ("apuracao", "Apur. Receita"),
    ("dctfweb", "DCTF Web"),
];

/// Uma coluna da grade: a tarefa (id e nome) no departamento dela.
#[derive(Debug, PartialEq)]
struct Coluna {
    id: String,
    nome: String,
    depto: Depto,
}

/// As tarefas que alguma empresa tem, por departamento; as que a Central não conhece ficam no fim dele.
fn colunas(tarefas: &[Tarefa]) -> Vec<Coluna> {
    let mut v: Vec<Coluna> = Vec::new();
    for t in tarefas {
        if !v.iter().any(|c| c.id == t.id) {
            v.push(Coluna {
                id: t.id.clone(),
                nome: t.nome.clone(),
                depto: t.depto,
            });
        }
    }
    let ordem = |d: Depto| Depto::TODOS.iter().position(|x| *x == d);
    let lugar = |id: &str| ORDEM.iter().position(|(i, _)| *i == id);
    v.sort_by_key(|c| (ordem(c.depto), lugar(&c.id).unwrap_or(ORDEM.len())));
    v
}

/// O nome que cabe no título da coluna; o inteiro aparece com o mouse em cima.
fn curto<'a>(id: &str, nome: &'a str) -> &'a str {
    ORDEM
        .iter()
        .find(|(i, _)| *i == id)
        .map_or(nome, |(_, c)| c)
}

impl Central {
    /// Tudo / O que falta / Travadas.
    fn filtros_grade(&mut self, ui: &mut Ui, tarefas: &[Tarefa]) {
        let n = |m: Mostrar| tarefas.iter().filter(|t| m.vale(t.situacao)).count();
        let itens = [
            (Mostrar::Tudo, "Tudo".to_string()),
            (Mostrar::Falta, format!("O que falta {}", n(Mostrar::Falta))),
            (
                Mostrar::Travadas,
                format!("Travadas {}", n(Mostrar::Travadas)),
            ),
        ];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            segmentos(ui, &itens, &mut self.mes_estado.mostrar);
        });
    }

    pub(super) fn grade(
        &mut self,
        ui: &mut Ui,
        dados: &Dados,
        hoje: NaiveDate,
        aberta: Option<&Tarefa>,
        acao: &mut Option<AcaoMes>,
    ) {
        let tarefas = dados.tarefas();
        self.filtros_grade(ui, tarefas);
        ui.add_space(12.0);
        self.tabela_grade(ui, dados, hoje, acao);
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(18.0, 6.0);
            for s in [
                Situacao::Erro,
                Situacao::Aguardando,
                Situacao::Andamento,
                Situacao::Feita,
                Situacao::AFazer,
            ] {
                let w = medir(ui, s.nome(), fonte("legenda"), f32::INFINITY).x + 24.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
                marca(ui, Rect::from_min_size(r.min, vec2(18.0, 20.0)), s, 1.0);
                ui.painter().text(
                    pos2(r.left() + 24.0, r.center().y),
                    Align2::LEFT_CENTER,
                    s.nome(),
                    fonte("legenda"),
                    tema().apagado,
                );
            }
            ui.label(
                egui::RichText::new("Espaço vazio: a empresa não tem essa tarefa")
                    .font(fonte("legenda"))
                    .color(tema().apagado),
            );
        });
        ui.add_space(16.0);
        // embaixo: o que está travado e, ao lado, a tarefa escolhida
        let livre = ui.available_width();
        const VAO: f32 = 16.0;
        match aberta {
            Some(t) if livre >= 700.0 => {
                let w = (livre - VAO) / 2.0;
                let (r, _) = ui.allocate_exact_size(vec2(livre, PAINEL), Sense::hover());
                let esq = Rect::from_min_size(r.min, vec2(w, PAINEL));
                let dir = Rect::from_min_max(pos2(esq.right() + VAO, r.top()), r.max);
                let mut e = ui.new_child(UiBuilder::new().max_rect(esq));
                travadas(&mut e, dados, hoje, Some(&t.chave), acao);
                let mut p = ui.new_child(UiBuilder::new().max_rect(dir));
                self.painel_tarefa(&mut p, t, acao);
            }
            Some(t) => {
                let (r, _) = ui.allocate_exact_size(vec2(livre, PAINEL), Sense::hover());
                let mut p = ui.new_child(UiBuilder::new().max_rect(r));
                self.painel_tarefa(&mut p, t, acao);
                ui.add_space(VAO);
                travadas(ui, dados, hoje, Some(&t.chave), acao);
            }
            None => travadas(ui, dados, hoje, None, acao),
        }
    }

    fn tabela_grade(
        &mut self,
        ui: &mut Ui,
        dados: &Dados,
        hoje: NaiveDate,
        acao: &mut Option<AcaoMes>,
    ) {
        let tarefas = dados.tarefas();
        let cols = colunas(tarefas);
        let mut empresas: Vec<&str> = Vec::new();
        for t in tarefas {
            if !empresas.contains(&t.empresa.as_str()) {
                empresas.push(&t.empresa);
            }
        }
        let mostrar = self.mes_estado.mostrar;
        let aberta = self.mes_estado.aberta.clone();
        let livre = ui.available_width();
        let lc = ((livre - NOME - FEITAS) / cols.len().max(1) as f32).max(COLUNA);
        let total = NOME + FEITAS + lc * cols.len() as f32;
        let alto = PRAZOS + TITULOS + LINHA * empresas.len() as f32 + 8.0;
        let area = Rect::from_min_size(ui.cursor().min, vec2(livre, alto));
        // o fundo do cartão fica parado; só o conteúdo rola
        cartao(ui, area);
        egui::ScrollArea::horizontal()
            .id_salt("grade do mes")
            .show(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(total.max(livre), alto), Sense::hover());
                let p = ui.painter().clone();
                let fio = Stroke::new(1.0, tema().linha);
                let x0 = r.left() + NOME;
                let y1 = r.top() + PRAZOS;
                let y2 = y1 + TITULOS;
                p.hline(r.x_range(), y1, fio);
                p.hline(r.x_range(), y2, fio);
                // canto: o total do mês
                let (f, n) = fechamento::contagem(tarefas, None);
                p.text(
                    pos2(r.left() + 14.0, r.top() + 24.0),
                    Align2::LEFT_CENTER,
                    f.to_string(),
                    fonte("secao"),
                    tema().tinta,
                );
                p.text(
                    pos2(r.left() + 14.0, r.top() + 45.0),
                    Align2::LEFT_CENTER,
                    format!("de {n} feitas"),
                    fonte("legenda"),
                    tema().apagado,
                );
                // departamentos: feitas, andamento e prazo
                for d in Depto::TODOS {
                    let Some(i) = cols.iter().position(|c| c.depto == d) else {
                        continue;
                    };
                    let q = cols.iter().filter(|c| c.depto == d).count();
                    let g = Rect::from_min_size(
                        pos2(x0 + lc * i as f32, r.top()),
                        vec2(lc * q as f32, PRAZOS),
                    );
                    p.vline(g.left(), r.top()..=r.bottom(), fio);
                    self.titulo_depto(ui, g, d, dados, hoje);
                }
                p.vline(x0 + lc * cols.len() as f32, r.top()..=r.bottom(), fio);
                for (i, c) in cols.iter().enumerate() {
                    let q = Rect::from_min_size(pos2(x0 + lc * i as f32, y1), vec2(lc, TITULOS));
                    titulo_coluna(ui, q, curto(&c.id, &c.nome));
                    ui.interact(q, ui.scope_id().with(("titulo", &c.id)), Sense::hover())
                        .on_hover_text(&c.nome);
                }
                let y = y1 + TITULOS / 2.0;
                p.text(
                    pos2(r.left() + 14.0, y),
                    Align2::LEFT_CENTER,
                    "Empresa",
                    fonte("legenda"),
                    tema().apagado,
                );
                let fim = x0 + lc * cols.len() as f32 + FEITAS - 12.0;
                p.text(
                    pos2(fim, y),
                    Align2::RIGHT_CENTER,
                    "Feitas",
                    fonte("legenda"),
                    tema().apagado,
                );
                for (k, e) in empresas.iter().enumerate() {
                    let y = y2 + 4.0 + LINHA * k as f32;
                    let nome = Rect::from_min_size(pos2(r.left(), y), vec2(NOME, LINHA));
                    let resp = ui
                        .interact(nome, ui.scope_id().with(("empresa", e)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let cor = if resp.hovered() {
                        tema().acento
                    } else {
                        tema().tinta
                    };
                    let f = fonte("corpo_m");
                    let canto = pos2(r.left() + 14.0, y + 12.0);
                    texto(ui, canto, e, f, cor, NOME - 20.0, 1);
                    if resp.on_hover_text(*e).clicked() {
                        *acao = Some(AcaoMes::Empresa(e.to_string()));
                    }
                    let (mut feitas, mut n) = (0, 0);
                    for t in tarefas.iter().filter(|t| t.empresa == *e) {
                        n += 1;
                        feitas += (t.situacao == Situacao::Feita) as usize;
                        let Some(i) = cols.iter().position(|c| c.id == t.id) else {
                            continue;
                        };
                        let cel = Rect::from_min_size(pos2(x0 + lc * i as f32, y), vec2(lc, LINHA))
                            .shrink(2.0);
                        let on = aberta.as_ref() == Some(&t.chave);
                        let forca = if mostrar.vale(t.situacao) { 1.0 } else { 0.2 };
                        if celula(ui, cel, t, on, forca) {
                            *acao = Some(AcaoMes::Abrir(t.chave.clone()));
                        }
                    }
                    p.text(
                        pos2(fim, y + LINHA / 2.0),
                        Align2::RIGHT_CENTER,
                        format!("{feitas}/{n}"),
                        fonte("legenda_m"),
                        tema().tinta,
                    );
                }
            });
    }

    fn titulo_depto(&self, ui: &Ui, g: Rect, d: Depto, dados: &Dados, hoje: NaiveDate) {
        let p = ui.painter();
        let (f, n) = fechamento::contagem(dados.tarefas(), Some(d));
        let dentro = g.shrink2(vec2(10.0, 0.0));
        p.text(
            pos2(dentro.left(), g.top() + 17.0),
            Align2::LEFT_CENTER,
            d.nome(),
            fonte("legenda_m"),
            tema().tinta,
        );
        let largura = medir(ui, d.nome(), fonte("legenda_m"), f32::INFINITY).x;
        if largura + 44.0 < dentro.width() {
            p.text(
                pos2(dentro.right(), g.top() + 17.0),
                Align2::RIGHT_CENTER,
                format!("{f}/{n}"),
                fonte("legenda"),
                tema().apagado,
            );
        }
        let trilho = Rect::from_min_size(
            pos2(dentro.left(), g.top() + 30.0),
            vec2(dentro.width(), 4.0),
        );
        p.rect_filled(trilho, 2.0, tema().marcado);
        if f > 0 {
            let cheio = vec2(trilho.width() * f as f32 / n as f32, 4.0);
            p.rect_filled(Rect::from_min_size(trilho.min, cheio), 2.0, tema().verde);
        }
        let limite = fechamento::prazo(d, dados.competencia()).limite;
        let (t, cor) = match limite {
            _ if f == n => ("tudo feito".to_string(), tema().apagado),
            Some(l) if l < hoje => (format!("venceu {}", ddmm(l)), tema().vermelho_tinta),
            Some(l) => (format!("até {}", ddmm(l)), tema().apagado),
            None => ("sem data fixa".to_string(), tema().apagado),
        };
        // no departamento de poucas colunas cabe só a data
        let cabe = medir(ui, &t, fonte("legenda"), f32::INFINITY).x <= dentro.width();
        let t = match limite {
            Some(l) if !cabe && f < n => ddmm(l),
            _ => t,
        };
        let canto = pos2(dentro.left(), g.top() + 38.0);
        texto(ui, canto, &t, fonte("legenda"), cor, dentro.width(), 1);
    }
}

/// Título da coluna em até duas linhas, no meio.
fn titulo_coluna(ui: &Ui, q: Rect, nome: &str) {
    let g = ui.fonts_mut(|fs| {
        let mut job = egui::text::LayoutJob::simple(
            nome.to_owned(),
            fonte("contagem"),
            tema().apagado,
            q.width() - 4.0,
        );
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        fs.layout_job(job)
    });
    let canto = pos2(q.center().x, q.center().y - g.size().y / 2.0);
    ui.painter().galley(canto, g, tema().apagado);
}

/// O ícone da situação: a feita sem cor, para o erro e a espera aparecerem primeiro.
fn marca(ui: &Ui, r: Rect, s: Situacao, forca: f32) {
    let cor = match s {
        Situacao::Feita => tema().sutil,
        s => cores_situacao(s).2,
    };
    let canto = r.center() - vec2(8.5, 8.5);
    icone(
        ui.painter(),
        icone_situacao(s),
        canto,
        17.0,
        cor.gamma_multiply(forca),
    );
}

fn celula(ui: &mut Ui, r: Rect, t: &Tarefa, on: bool, forca: f32) -> bool {
    let resp = ui
        .interact(r, ui.scope_id().with(("celula", &t.chave)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let mut dica = format!("{}, {}: {}", t.nome, t.empresa, t.situacao.nome());
    if !t.motivo.is_empty() {
        dica.push_str(&format!("\n{}", t.motivo));
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, on, dica.replace('\n', ". "))
    });
    let p = ui.painter();
    if travada(t.situacao) {
        let fundo = cores_situacao(t.situacao).0.gamma_multiply(forca);
        let q = Rect::from_center_size(r.center(), vec2(28.0, 28.0));
        p.rect_filled(q, 8.0, fundo);
    }
    if on || resp.has_focus() {
        p.rect_stroke(r, 10.0, Stroke::new(1.5, tema().acento), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(r, 10.0, tema().sobre);
    }
    marca(ui, r, t.situacao, forca);
    resp.on_hover_text(dica).clicked()
}

/// "Precisa de você": com erro primeiro, depois o que aguarda, com o motivo e o prazo.
fn travadas(
    ui: &mut Ui,
    dados: &Dados,
    hoje: NaiveDate,
    aberta: Option<&str>,
    acao: &mut Option<AcaoMes>,
) {
    let mut v: Vec<&Tarefa> = dados
        .tarefas()
        .iter()
        .filter(|t| travada(t.situacao))
        .collect();
    v.sort_by_key(|t| t.situacao != Situacao::Erro);
    visual::cartao(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            egui::RichText::new("Precisa de você")
                .font(fonte("nav"))
                .color(tema().tinta),
        );
        ui.add_space(6.0);
        if v.is_empty() {
            ui.label(
                egui::RichText::new("Nada travado neste mês.")
                    .font(fonte("corpo"))
                    .color(tema().apagado),
            );
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        let lista = |ui: &mut Ui| {
            for t in v {
                if linha_travada(ui, t, dados, hoje, aberta == Some(t.chave.as_str())) {
                    *acao = Some(AcaoMes::Abrir(t.chave.clone()));
                }
            }
        };
        if aberta.is_none() {
            lista(ui);
            return;
        }
        // ao lado da tarefa aberta, a lista fica na altura dela
        egui::ScrollArea::vertical()
            .id_salt("travadas")
            .max_height(PAINEL - 70.0)
            .auto_shrink([false, true])
            .show(ui, lista);
    });
}

fn linha_travada(ui: &mut Ui, t: &Tarefa, dados: &Dados, hoje: NaiveDate, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let titulo = format!("{}, {}", t.nome, t.empresa);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &titulo));
    if on || resp.hovered() {
        let cor = if on { tema().marcado } else { tema().sobre };
        ui.painter().rect_filled(r, 10.0, cor);
    }
    marca(
        ui,
        Rect::from_min_size(r.min, vec2(36.0, 48.0)),
        t.situacao,
        1.0,
    );
    let mut fim = r.right() - 10.0;
    if let Some(l) = fechamento::prazo(t.depto, dados.competencia()).limite {
        let cor = if atrasada(t, dados.competencia(), hoje) {
            tema().vermelho_tinta
        } else {
            tema().apagado
        };
        let q = ui.painter().text(
            pos2(fim, r.center().y),
            Align2::RIGHT_CENTER,
            ddmm(l),
            fonte("legenda_m"),
            cor,
        );
        fim = q.left() - 10.0;
    }
    let x = r.left() + 38.0;
    let w = (fim - x).max(40.0);
    let motivo = match (t.motivo.is_empty(), t.visto.is_empty()) {
        (false, _) => t.motivo.as_str(),
        (true, false) => t.visto.as_str(),
        _ => "Sem motivo anotado",
    };
    texto(
        ui,
        pos2(x, r.top() + 6.0),
        &titulo,
        fonte("corpo_m"),
        tema().tinta,
        w,
        1,
    );
    texto(
        ui,
        pos2(x, r.top() + 26.0),
        motivo,
        fonte("legenda"),
        tema().apagado,
        w,
        1,
    );
    resp.clicked()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::telas::mes::testes::tarefa;

    #[test]
    fn colunas_por_departamento_sem_repetir() {
        let v = [
            tarefa("Tecmobil", "efd_icms", Depto::Fiscal, Situacao::AFazer),
            tarefa("Tecmobil", "folha", Depto::Folha, Situacao::AFazer),
            tarefa("Gabardine", "folha", Depto::Folha, Situacao::Feita),
            tarefa("Gabardine", "estoque", Depto::Balancete, Situacao::Erro),
            tarefa(
                "Gabardine",
                "conciliacao_bancaria",
                Depto::Balancete,
                Situacao::Feita,
            ),
        ];
        let ids: Vec<String> = colunas(&v).into_iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            ["folha", "conciliacao_bancaria", "estoque", "efd_icms"]
        );
    }

    #[test]
    fn filtro_da_grade() {
        assert!(!Mostrar::Falta.vale(Situacao::Feita));
        assert!(Mostrar::Falta.vale(Situacao::AFazer));
        assert!(!Mostrar::Travadas.vale(Situacao::Andamento));
        assert!(Mostrar::Travadas.vale(Situacao::Aguardando));
    }
}
