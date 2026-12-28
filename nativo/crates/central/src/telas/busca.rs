//! Ctrl+K: uma busca que leva a qualquer lugar da Central (telas, empresas, automações, tarefas do mês) e
//! responde números do mês. "folha" diz quantas tarefas da Folha estão feitas e o prazo; "perrone aguardando"
//! lista o que a Perrone está esperando; "atrasadas" lista o que passou do limite (redesenho de 04/12/2026).

use super::analise::Qual;
use super::mes::{atrasada, cores_situacao, ddmm, icone_situacao, nome_mes};
use crate::{Central, Tela};
use chrono::{Local, NaiveDate};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Frame, Id, Key, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui,
};
use nucleo::central::sem_acento;
use nucleo::fechamento::{self, Depto, Situacao, Tarefa};
use visual::{fonte, icone, tema};

/// A busca aberta (só existe enquanto a janela está na tela).
#[derive(Default)]
pub(crate) struct Paleta {
    texto: String,
    sel: usize,
    focado: bool,
    /// quem estava com o teclado antes; volta para ele se a busca fechar sem levar a lugar nenhum
    antes: Option<Id>,
}

impl Paleta {
    pub(crate) fn nova(ctx: &egui::Context) -> Self {
        Self {
            antes: ctx.memory(|m| m.focused()),
            ..Default::default()
        }
    }

    /// O primeiro Esc limpa o texto; devolve se é para fechar (já não havia texto).
    fn esc(&mut self) -> bool {
        self.sel = 0;
        std::mem::take(&mut self.texto).is_empty()
    }

    /// Escreve uma sugestão, com o cursor no fim para continuar digitando.
    fn escrever(&mut self, ctx: &egui::Context, texto: &str) {
        self.texto = texto.into();
        self.sel = 0;
        let id = id_campo();
        let mut estado = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        let fim = egui::text::CCursor::new(texto.chars().count());
        estado
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(fim)));
        estado.store(ctx, id);
    }
}

fn id_campo() -> Id {
    Id::unique("busca_global_campo")
}

/// O que mais se procura, à mostra enquanto não há texto.
const SUGESTOES: [(&str, Filtro); 3] = [
    ("Atrasadas", Filtro::Atrasadas),
    ("Aguardando", Filtro::Situacao(Situacao::Aguardando)),
    ("Com erro", Filtro::Situacao(Situacao::Erro)),
];

/// O recorte que a pessoa pediu sobre as tarefas do mês.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Filtro {
    Todas,
    Situacao(Situacao),
    /// tudo que não está feito
    Abertas,
    /// não feitas com o limite do departamento já passado
    Atrasadas,
}

impl Filtro {
    fn vale(self, t: &Tarefa, comp: &str, hoje: NaiveDate) -> bool {
        match self {
            Filtro::Todas => true,
            Filtro::Situacao(s) => t.situacao == s,
            Filtro::Abertas => t.situacao != Situacao::Feita,
            Filtro::Atrasadas => atrasada(t, comp, hoje),
        }
    }
}

/// O que se entendeu do texto: palavras-chave viram filtro, o resto procura em empresa e tarefa.
pub(crate) struct Consulta<'a> {
    pub(crate) depto: Option<Depto>,
    pub(crate) filtro: Filtro,
    /// palavras que sobraram (sem acento, minúsculas)
    pub(crate) resto: Vec<String>,
    /// empresa, quando as palavras que sobraram apontam para uma só
    pub(crate) empresa: Option<String>,
    pub(crate) tarefas: Vec<&'a Tarefa>,
}

fn palavras(texto: &str) -> Vec<String> {
    sem_acento(texto)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// Palavra de ligação que não deve filtrar nada ("o que falta na folha").
fn vazia(p: &str) -> bool {
    matches!(
        p,
        "o" | "a"
            | "os"
            | "as"
            | "que"
            | "de"
            | "da"
            | "do"
            | "na"
            | "no"
            | "em"
            | "e"
            | "com"
            | "quem"
            | "qual"
            | "quais"
            | "ta"
            | "esta"
            | "estao"
            | "tem"
            | "mes"
            | "tarefa"
            | "tarefas"
    )
}

fn filtro_da_palavra(p: &str) -> Option<Filtro> {
    let f = if p.starts_with("atras") || p.starts_with("venc") {
        Filtro::Atrasadas
    } else if p.starts_with("falt") || p.starts_with("abert") || p.starts_with("pendent") {
        Filtro::Abertas
    } else if p.starts_with("aguard") || p.starts_with("esper") {
        Filtro::Situacao(Situacao::Aguardando)
    } else if p.starts_with("erro") {
        Filtro::Situacao(Situacao::Erro)
    } else if p.starts_with("feit") || p.starts_with("pront") || p.starts_with("conclu") {
        Filtro::Situacao(Situacao::Feita)
    } else if p.starts_with("andamento") || p.starts_with("fazendo") {
        Filtro::Situacao(Situacao::Andamento)
    } else {
        return None;
    };
    Some(f)
}

fn depto_da_palavra(p: &str) -> Option<Depto> {
    Depto::TODOS
        .into_iter()
        .find(|d| p.len() >= 3 && sem_acento(d.nome()).to_lowercase().starts_with(p))
}

pub(crate) fn consultar<'a>(
    texto: &str,
    tarefas: &'a [Tarefa],
    comp: &str,
    hoje: NaiveDate,
) -> Consulta<'a> {
    let mut depto = None;
    let mut filtro = Filtro::Todas;
    let mut resto = Vec::new();
    for p in palavras(texto) {
        if let Some(f) = filtro_da_palavra(&p) {
            filtro = f;
        } else if let Some(d) = depto_da_palavra(&p) {
            depto = Some(d);
        } else if !vazia(&p) {
            resto.push(p);
        }
    }
    let combina = |t: &Tarefa| {
        let onde = sem_acento(&format!("{} {}", t.empresa, t.nome)).to_lowercase();
        resto.iter().all(|p| onde.contains(p.as_str()))
    };
    let lista: Vec<&Tarefa> = tarefas
        .iter()
        .filter(|t| depto.is_none_or(|d| t.depto == d))
        .filter(|t| combina(t))
        .filter(|t| filtro.vale(t, comp, hoje))
        .collect();
    // empresa: as palavras que sobraram estão todas no nome de uma só
    let mut empresas: Vec<&str> = Vec::new();
    for t in tarefas {
        let nome = sem_acento(&t.empresa).to_lowercase();
        if !resto.is_empty()
            && resto.iter().all(|p| nome.contains(p.as_str()))
            && !empresas.contains(&t.empresa.as_str())
        {
            empresas.push(&t.empresa);
        }
    }
    let empresa = match empresas.as_slice() {
        [uma] => Some(uma.to_string()),
        _ => None,
    };
    Consulta {
        depto,
        filtro,
        resto,
        empresa,
        tarefas: lista,
    }
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

/// A resposta em duas partes: o número grande e a frase embaixo. Sem nada para responder, `None`.
pub(crate) fn responder(
    c: &Consulta,
    tarefas: &[Tarefa],
    comp: &str,
    hoje: NaiveDate,
) -> Option<(String, String)> {
    // texto que não é nem filtro, nem departamento, nem empresa: é só busca, não pergunta
    if c.depto.is_none() && c.filtro == Filtro::Todas && c.empresa.is_none() && !c.resto.is_empty()
    {
        return None;
    }
    let mes = nome_mes(comp).to_lowercase();
    let mut assunto: Vec<String> = Vec::new();
    if let Some(d) = c.depto {
        assunto.push(d.nome().to_string());
    }
    if let Some(e) = &c.empresa {
        assunto.push(e.clone());
    }
    let de = if assunto.is_empty() {
        format!("em {mes}")
    } else {
        format!("{} em {mes}", assunto.join(", "))
    };
    // o universo (sem o filtro de situação), para "x de y"
    let universo: Vec<&Tarefa> = tarefas
        .iter()
        .filter(|t| c.depto.is_none_or(|d| t.depto == d))
        .filter(|t| {
            let onde = sem_acento(&format!("{} {}", t.empresa, t.nome)).to_lowercase();
            c.resto.iter().all(|p| onde.contains(p.as_str()))
        })
        .collect();
    let n = c.tarefas.len();
    let (grande, mut frase) = match c.filtro {
        Filtro::Todas => {
            let feitas = universo
                .iter()
                .filter(|t| t.situacao == Situacao::Feita)
                .count();
            let conta = |s| universo.iter().filter(|t| t.situacao == s).count();
            let mut partes = vec![de.clone()];
            let ag = conta(Situacao::Aguardando);
            if ag > 0 {
                partes.push(format!("{ag} aguardando"));
            }
            let er = conta(Situacao::Erro);
            if er > 0 {
                partes.push(plural(er, "com erro", "com erro"));
            }
            (
                format!("{feitas} de {} feitas", universo.len()),
                partes.join(" · "),
            )
        }
        Filtro::Abertas => (
            plural(n, "tarefa falta", "tarefas faltam"),
            format!("{de}, de {} no total", universo.len()),
        ),
        Filtro::Atrasadas => (
            plural(n, "tarefa atrasada", "tarefas atrasadas"),
            format!("{de}: passaram do limite e não estão feitas"),
        ),
        Filtro::Situacao(s) => {
            let nome = match s {
                Situacao::AFazer => "a fazer",
                Situacao::Andamento => "em andamento",
                Situacao::Aguardando => "aguardando",
                Situacao::Erro => "com erro",
                Situacao::Feita => "feitas",
            };
            (
                format!("{} {nome}", plural(n, "tarefa", "tarefas")),
                format!("{de}, de {} no total", universo.len()),
            )
        }
    };
    if let Some(d) = c.depto {
        let p = fechamento::prazo(d, comp);
        match (p.meta, p.limite) {
            (Some(m), Some(l)) if m != l => {
                frase.push_str(&format!(" · meta {}, limite {}", ddmm(m), ddmm(l)))
            }
            (_, Some(l)) => frase.push_str(&format!(" · prazo {}", ddmm(l))),
            _ => frase.push_str(" · sem prazo fixo (depende da apuração)"),
        }
        if p.limite.is_some_and(|l| l < hoje) {
            frase.push_str(", já passou");
        }
    }
    Some((grande, frase))
}

/// Para onde um resultado leva.
#[derive(Clone, PartialEq)]
enum Destino {
    Tela(Tela),
    Config,
    Balancete,
    Lote,
    Apontamentos,
    Tarefa { empresa: String, chave: String },
    Abrir { aut: String, emp: usize },
}

struct Item {
    grupo: &'static str,
    titulo: String,
    detalhe: String,
    icone: &'static str,
    /// o ícone é o da situação da tarefa, na cor dela
    situacao: bool,
    cor: Color32,
    destino: Destino,
}

const MAX_TAREFAS: usize = 8;

impl Central {
    /// Ctrl+K abre (ou fecha) a busca; desenha a janela quando aberta.
    pub(crate) fn busca_global(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::K)) {
            self.paleta = match self.paleta {
                Some(_) => None,
                None => Some(Paleta::nova(ctx)),
            };
        }
        if self.paleta.is_none() {
            return;
        }
        self.garantir_mes();
        let hoje = Local::now().date_naive();
        let comp = self.competencia.clone();
        let vazio: Vec<Tarefa> = Vec::new();
        let tarefas: &[Tarefa] = self.mes.as_ref().map(|d| d.tarefas()).unwrap_or(&vazio);
        let texto = self
            .paleta
            .as_ref()
            .map(|p| p.texto.clone())
            .unwrap_or_default();
        let c = consultar(&texto, tarefas, &comp, hoje);
        let resposta = responder(&c, tarefas, &comp, hoje);
        let itens = self.itens(&texto, &c, tarefas, &comp, hoje);
        let mut ir: Option<Destino> = None;
        let mut fechar = false;
        let Some(paleta) = self.paleta.as_mut() else {
            return;
        };
        // setas e Enter antes do campo de texto (ele não usa)
        let (baixo, cima, enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        if !itens.is_empty() {
            if baixo {
                paleta.sel = (paleta.sel + 1) % itens.len();
            }
            if cima {
                paleta.sel = (paleta.sel + itens.len() - 1) % itens.len();
            }
            paleta.sel = paleta.sel.min(itens.len() - 1);
            if enter {
                ir = Some(itens[paleta.sel].destino.clone());
            }
        }
        if esc {
            fechar = paleta.esc();
        }
        let id_modal = Id::unique("busca_global");
        let modal = egui::Modal::new(id_modal)
            // presa no alto: a janela não pula quando a lista muda de tamanho
            .area(egui::Modal::default_area(id_modal).anchor(Align2::CENTER_TOP, vec2(0.0, 90.0)))
            .backdrop_color(Color32::from_black_alpha(90))
            .frame(
                Frame::NONE
                    .fill(tema().elevado)
                    .stroke(Stroke::new(1.0, tema().linha))
                    .corner_radius(16)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                ui.set_width(640.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                campo(ui, paleta);
                // o campo é posto por cima da faixa dele e deixa o cursor 10 pontos antes do risco
                ui.add_space(10.0);
                if paleta.texto.is_empty() {
                    sugestoes(ui, paleta, tarefas, &comp, hoje);
                }
                ui.add_space(4.0);
                if let Some((grande, frase)) = &resposta {
                    resposta_ui(ui, grande, frase);
                }
                let altura = (ctx.content_rect().height() * 0.62 - 180.0).max(220.0);
                egui::ScrollArea::vertical()
                    .max_height(altura)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut grupo = "";
                        for (i, it) in itens.iter().enumerate() {
                            if it.grupo != grupo {
                                grupo = it.grupo;
                                cabecalho(ui, grupo);
                            }
                            let r = linha(ui, it, i == paleta.sel);
                            if r.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                                paleta.sel = i;
                            }
                            if i == paleta.sel && (baixo || cima) {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                ir = Some(it.destino.clone());
                            }
                        }
                        if itens.is_empty() {
                            ui.add_space(18.0);
                            ui.horizontal(|ui| {
                                ui.add_space(20.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Nada encontrado para \"{}\". Tente o nome da empresa ou da automação.",
                                        texto.trim()
                                    ))
                                        .font(fonte("corpo"))
                                        .color(tema().apagado),
                                );
                            });
                            ui.add_space(18.0);
                        }
                    });
                rodape(ui);
            });
        // o Esc já foi tratado acima (o `should_close` do egui fecharia na primeira vez)
        if modal.backdrop_response.clicked() {
            fechar = true;
        }
        if let Some(d) = ir {
            self.paleta = None;
            self.ir_para(d);
        } else if fechar {
            if let Some(id) = self.paleta.take().and_then(|p| p.antes) {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    fn ir_para(&mut self, d: Destino) {
        self.aba = None;
        match d {
            Destino::Tela(t) => self.ir(t),
            Destino::Config => self.ir(Tela::Config),
            Destino::Balancete => self.emitir_balancete(),
            Destino::Lote => self.fechar_mes(),
            Destino::Apontamentos => self.apontamentos(),
            Destino::Tarefa { empresa, chave } => {
                let comp = self.competencia.clone();
                self.abrir_no_mes(&comp, &empresa, &chave);
            }
            Destino::Abrir { aut, emp } => self.executar(&aut, emp),
        }
    }

    fn itens(
        &self,
        texto: &str,
        c: &Consulta,
        tarefas: &[Tarefa],
        comp: &str,
        hoje: NaiveDate,
    ) -> Vec<Item> {
        let todas = palavras(texto);
        let mut itens = Vec::new();
        let tem = |nome: &str| {
            let n = sem_acento(nome).to_lowercase();
            todas.iter().all(|p| n.contains(p.as_str()))
        };
        // tarefas: com texto, as que a consulta achou; sem texto, o que precisa de você primeiro
        let mut lista: Vec<&Tarefa> = if todas.is_empty() {
            tarefas
                .iter()
                .filter(|t| matches!(t.situacao, Situacao::Erro | Situacao::Aguardando))
                .chain(tarefas.iter().filter(|t| atrasada(t, comp, hoje)))
                .collect()
        } else if c.resto.is_empty() && c.depto.is_none() && c.filtro == Filtro::Todas {
            Vec::new()
        } else {
            c.tarefas.clone()
        };
        let mut vistas = Vec::new();
        lista.retain(|t| {
            let nova = !vistas.contains(&t.chave);
            vistas.push(t.chave.clone());
            nova
        });
        let sobra = lista.len().saturating_sub(MAX_TAREFAS);
        let grupo_t = if todas.is_empty() {
            "Precisa de você"
        } else {
            "Tarefas do mês"
        };
        for t in lista.into_iter().take(MAX_TAREFAS) {
            let (_, _, cor) = cores_situacao(t.situacao);
            let mut detalhe = format!("{} · {} · {}", t.empresa, t.depto.nome(), t.situacao.nome());
            if !t.motivo.is_empty() {
                detalhe.push_str(&format!(" · {}", t.motivo));
            }
            if atrasada(t, comp, hoje) {
                detalhe.push_str(" · atrasada");
            }
            itens.push(Item {
                grupo: grupo_t,
                titulo: t.nome.clone(),
                detalhe,
                icone: icone_situacao(t.situacao),
                situacao: true,
                cor,
                destino: Destino::Tarefa {
                    empresa: t.empresa.clone(),
                    chave: t.chave.clone(),
                },
            });
        }
        if sobra > 0 {
            itens.push(Item {
                grupo: grupo_t,
                titulo: format!("Ver as outras {sobra} no Mês"),
                detalhe: nome_mes(comp),
                icone: "mes",
                situacao: false,
                cor: tema().sutil,
                destino: Destino::Tela(Tela::Mes),
            });
        }
        // empresas
        for (i, e) in self.empresas.iter().enumerate() {
            if !todas.is_empty() && (c.resto.is_empty() || !tem(&e.nome)) {
                continue;
            }
            if todas.is_empty() {
                break;
            }
            let (f, t) = fechamento::contagem(
                &tarefas
                    .iter()
                    .filter(|t| t.empresa == e.nome)
                    .cloned()
                    .collect::<Vec<_>>(),
                None,
            );
            itens.push(Item {
                grupo: "Empresas",
                titulo: e.nome.clone(),
                detalhe: format!("{f} de {t} feitas em {}", nome_mes(comp).to_lowercase()),
                icone: "empresas",
                situacao: false,
                cor: tema().sutil,
                destino: Destino::Tela(Tela::Empresa(i)),
            });
        }
        // automações: "conciliação perrone" abre direto
        if !c.resto.is_empty() {
            let mut n = 0;
            'fora: for (i, e) in self.empresas.iter().enumerate() {
                for aut in &e.automacoes {
                    let Some(a) = self.cat.get(aut) else { continue };
                    let nome = a["nome"].as_str().unwrap_or(aut);
                    let onde = sem_acento(&format!("{nome} {}", e.nome)).to_lowercase();
                    if c.resto.iter().all(|p| onde.contains(p.as_str())) {
                        itens.push(Item {
                            grupo: "Abrir automação",
                            titulo: nome.to_string(),
                            detalhe: e.nome.clone(),
                            icone: "seta",
                            situacao: false,
                            cor: tema().sutil,
                            destino: Destino::Abrir {
                                aut: aut.clone(),
                                emp: i,
                            },
                        });
                        n += 1;
                        if n == 6 {
                            break 'fora;
                        }
                    }
                }
            }
        }
        // telas da Central
        let telas: [(&str, &str, &'static str, Destino); 11] = [
            ("Mês", "fechamento do mês", "mes", Destino::Tela(Tela::Mes)),
            (
                "Empresas",
                "todas as empresas",
                "empresas",
                Destino::Tela(Tela::Empresas),
            ),
            (
                "Gargalos",
                "análise: onde o tempo vai",
                "grafico",
                Destino::Tela(Tela::Analise(Qual::Gargalos)),
            ),
            (
                "Prazos",
                "análise: previsão do fechamento",
                "relogio",
                Destino::Tela(Tela::Analise(Qual::Prazos)),
            ),
            (
                "Comparar",
                "análise: empresas lado a lado",
                "barras",
                Destino::Tela(Tela::Analise(Qual::Comparar)),
            ),
            ("Apontamentos", "tela", "alerta", Destino::Apontamentos),
            ("Fechar o mês em lote", "ferramenta", "sino", Destino::Lote),
            (
                "Emitir balancete",
                "ferramenta",
                "arquivo",
                Destino::Balancete,
            ),
            (
                "Configurações",
                "tema, cadastro e cópia de segurança",
                "config",
                Destino::Config,
            ),
            (
                "Cópia de segurança",
                "em Configurações",
                "config",
                Destino::Config,
            ),
            ("Fechamento", "o Mês", "mes", Destino::Tela(Tela::Mes)),
        ];
        let mut ja: Vec<Destino> = Vec::new();
        for (nome, det, ic, d) in telas {
            if (todas.is_empty() && nome != "Fechamento")
                || (!todas.is_empty() && (tem(nome) || tem(det)) && !ja.contains(&d))
            {
                ja.push(d.clone());
                itens.push(Item {
                    grupo: "Ir para",
                    titulo: nome.to_string(),
                    detalhe: det.to_string(),
                    icone: ic,
                    situacao: false,
                    cor: tema().sutil,
                    destino: d,
                });
            }
        }
        // o texto é o nome de uma empresa: ela vem primeiro
        let ordem = |g: &str| match g {
            "Empresas" if c.empresa.is_some() => 0,
            "Empresas" => 2,
            "Abrir automação" => 3,
            "Ir para" => 4,
            _ => 1,
        };
        itens.sort_by_key(|it| ordem(it.grupo));
        itens
    }
}

fn campo(ui: &mut Ui, paleta: &mut Paleta) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
    let p = ui.painter();
    p.line_segment(
        [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
        Stroke::new(1.0, tema().linha),
    );
    icone(
        p,
        "busca",
        pos2(r.left() + 22.0, r.center().y - 10.0),
        20.0,
        tema().sutil,
    );
    // "Ctrl K" à direita
    let tecla = Rect::from_min_size(
        pos2(r.right() - 64.0, r.center().y - 12.0),
        vec2(44.0, 24.0),
    );
    p.rect_stroke(
        tecla,
        6.0,
        Stroke::new(1.0, tema().linha_campo),
        StrokeKind::Inside,
    );
    p.text(
        tecla.center(),
        Align2::CENTER_CENTER,
        "Esc",
        fonte("contagem"),
        tema().sutil,
    );
    let area = Rect::from_min_max(
        pos2(r.left() + 54.0, r.top() + 10.0),
        pos2(tecla.left() - 12.0, r.bottom() - 10.0),
    );
    let antes = paleta.texto.clone();
    let resp = ui.put(
        area,
        egui::TextEdit::singleline(&mut paleta.texto)
            .id(id_campo())
            .frame(Frame::NONE)
            .font(egui::FontId::proportional(18.0))
            .text_color(tema().tinta)
            .align(Align2::LEFT_CENTER)
            .hint_text(
                RichText::new("Buscar empresa, automação ou tarefa")
                    .color(tema().inativo)
                    .font(egui::FontId::proportional(18.0)),
            )
            .desired_width(area.width()),
    );
    if paleta.texto != antes {
        paleta.sel = 0;
    }
    if !paleta.focado || !resp.has_focus() {
        resp.request_focus();
        paleta.focado = true;
    }
}

/// Atalhos do que mais se procura, com quantas tarefas há em cada um.
fn sugestoes(ui: &mut Ui, paleta: &mut Paleta, tarefas: &[Tarefa], comp: &str, hoje: NaiveDate) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(18.0);
        for (nome, filtro) in SUGESTOES {
            let n = tarefas
                .iter()
                .filter(|t| filtro.vale(t, comp, hoje))
                .count();
            if visual::chip(ui, &format!("{nome} {n}"), false, None).clicked() {
                paleta.escrever(ui.ctx(), &nome.to_lowercase());
            }
        }
    });
}

fn resposta_ui(ui: &mut Ui, grande: &str, frase: &str) {
    let w = ui.available_width();
    Frame::NONE
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(w - 28.0, 78.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 14.0, tema().painel);
            p.circle_filled(pos2(r.left() + 22.0, r.top() + 27.0), 4.0, tema().acento);
            p.text(
                pos2(r.left() + 36.0, r.top() + 27.0),
                Align2::LEFT_CENTER,
                grande,
                egui::FontId::proportional(22.0),
                tema().tinta,
            );
            p.text(
                pos2(r.left() + 36.0, r.top() + 56.0),
                Align2::LEFT_CENTER,
                frase,
                fonte("legenda"),
                tema().apagado,
            );
        });
}

fn cabecalho(ui: &mut Ui, grupo: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    ui.painter().text(
        pos2(r.left() + 22.0, r.bottom() - 9.0),
        Align2::LEFT_CENTER,
        grupo,
        fonte("legenda"),
        tema().apagado,
    );
}

fn linha(ui: &mut Ui, it: &Item, sel: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    let p = ui.painter();
    let caixa = r.shrink2(vec2(10.0, 2.0));
    if sel {
        p.rect_filled(caixa, 10.0, tema().sobre);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bola = Rect::from_center_size(
        pos2(caixa.left() + 22.0, caixa.center().y),
        vec2(28.0, 28.0),
    );
    p.rect_filled(
        bola,
        8.0,
        if it.situacao {
            it.cor.gamma_multiply(0.16)
        } else {
            tema().sobre
        },
    );
    icone(p, it.icone, bola.center() - vec2(8.0, 8.0), 16.0, it.cor);
    let x = bola.right() + 12.0;
    let galeria =
        ui.fonts_mut(|f| f.layout_no_wrap(it.titulo.clone(), fonte("corpo_m"), tema().tinta));
    let tw = galeria.size().x.min(caixa.width() * 0.45);
    p.text(
        pos2(x, caixa.center().y),
        Align2::LEFT_CENTER,
        &it.titulo,
        fonte("corpo_m"),
        tema().tinta,
    );
    let det = pos2(x + tw + 12.0, caixa.center().y);
    let resto = caixa.right() - det.x - if sel { 64.0 } else { 16.0 };
    let mut d = it.detalhe.clone();
    let largura = |t: &str, ui: &Ui| {
        ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), fonte("legenda"), tema().apagado))
            .size()
            .x
    };
    while d.chars().count() > 4 && largura(&d, ui) > resto {
        d.pop();
        while d.ends_with(' ') {
            d.pop();
        }
    }
    if d != it.detalhe {
        d.push_str("...");
    }
    p.text(
        det,
        Align2::LEFT_CENTER,
        d,
        fonte("legenda"),
        tema().apagado,
    );
    if sel {
        p.text(
            pos2(caixa.right() - 14.0, caixa.center().y),
            Align2::RIGHT_CENTER,
            "Enter",
            fonte("contagem"),
            tema().sutil,
        );
    }
    resp
}

fn rodape(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let p = ui.painter();
    p.line_segment(
        [pos2(r.left(), r.top()), pos2(r.right(), r.top())],
        Stroke::new(1.0, tema().linha),
    );
    p.text(
        pos2(r.left() + 22.0, r.center().y),
        Align2::LEFT_CENTER,
        "Setas escolhem · Enter abre · Esc limpa e depois fecha",
        fonte("contagem"),
        tema().sutil,
    );
    p.text(
        pos2(r.right() - 22.0, r.center().y),
        Align2::RIGHT_CENTER,
        "Pergunte: o que falta na folha?",
        fonte("contagem"),
        tema().inativo,
    );
}

#[cfg(test)]
mod testes {
    use super::*;
    use nucleo::fechamento::Tipo;

    fn t(empresa: &str, nome: &str, depto: Depto, s: Situacao) -> Tarefa {
        Tarefa {
            chave: format!("{empresa}|{nome}"),
            empresa: empresa.into(),
            id: nome.into(),
            nome: nome.into(),
            depto,
            tipo: Tipo::Checklist,
            situacao: s,
            automatica: false,
            visto: String::new(),
            visto_em: None,
            motivo: String::new(),
            itens: Vec::new(),
            quando: String::new(),
            eventos: Vec::new(),
        }
    }

    fn base() -> Vec<Tarefa> {
        vec![
            t("Perrone Móveis", "Folha", Depto::Folha, Situacao::Feita),
            t(
                "Perrone Móveis",
                "Conciliação",
                Depto::Balancete,
                Situacao::Aguardando,
            ),
            t("Tecmobil", "Folha", Depto::Folha, Situacao::AFazer),
            t("Tecmobil", "EFD ICMS", Depto::Fiscal, Situacao::Erro),
        ]
    }

    #[test]
    fn entende_o_texto() {
        let ts = base();
        let hoje = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        let c = consultar("o que falta na Folha?", &ts, "11/2026", hoje);
        assert_eq!(c.depto, Some(Depto::Folha));
        assert_eq!(c.filtro, Filtro::Abertas);
        assert_eq!(c.tarefas.len(), 1);
        let (g, f) = responder(&c, &ts, "11/2026", hoje).unwrap();
        assert_eq!(g, "1 tarefa falta");
        assert!(f.contains("meta 04/12, limite 10/12"), "{f}");

        let c = consultar("perrone", &ts, "11/2026", hoje);
        assert_eq!(c.empresa.as_deref(), Some("Perrone Móveis"));
        let (g, f) = responder(&c, &ts, "11/2026", hoje).unwrap();
        assert_eq!(g, "1 de 2 feitas");
        assert!(f.contains("1 aguardando"), "{f}");

        let c = consultar("erros", &ts, "11/2026", hoje);
        assert_eq!(c.tarefas.len(), 1);

        // texto solto não vira pergunta
        let c = consultar("conciliacao", &ts, "11/2026", hoje);
        assert_eq!(c.tarefas.len(), 1);
        assert!(responder(&c, &ts, "11/2026", hoje).is_none());
    }

    #[test]
    fn esc_limpa_e_depois_fecha() {
        let mut p = Paleta {
            texto: "folha".into(),
            sel: 3,
            ..Default::default()
        };
        assert!(!p.esc());
        assert_eq!((p.texto.as_str(), p.sel), ("", 0));
        assert!(p.esc());
    }

    /// Cada sugestão, escrita no campo, chega no filtro que ela conta.
    #[test]
    fn sugestoes_viram_o_filtro() {
        let hoje = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        for (nome, filtro) in SUGESTOES {
            let c = consultar(&nome.to_lowercase(), &[], "11/2026", hoje);
            assert!(c.filtro == filtro && c.resto.is_empty(), "{nome}");
        }
    }

    #[test]
    fn atrasadas_pelo_limite() {
        let ts = base();
        // 11/12: passou o limite da Folha (10/12) e o Balancete (07/12); o Fiscal (24/12) não
        let hoje = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        let c = consultar("atrasadas", &ts, "11/2026", hoje);
        let nomes: Vec<&str> = c.tarefas.iter().map(|t| t.chave.as_str()).collect();
        assert_eq!(nomes, ["Perrone Móveis|Conciliação", "Tecmobil|Folha"]);
    }
}
