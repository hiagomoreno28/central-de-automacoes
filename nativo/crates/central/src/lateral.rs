//! Menu lateral, no fundo da janela e separado por uma linha: marca, grupos Trabalho (Mês,
//! Empresas), Análise (Gargalos, Prazos, Comparar), Ferramentas (Fechar o mês em lote, Emitir balancete)
//! e, no pé, o tema, Configurações, o andamento da competência e o usuário. O botão do topo fecha o menu (52 px, só os
//! ícones) e abre de novo, deslizando, como antes. As automações abertas ficam no grupo "Abertas", logo acima
//! do pé (05/12/2026): o menu não sai da tela quando uma delas está na frente, e trocar de uma para o Mês e
//! voltar é um clique, como entre as outras telas.

use crate::telas::analise::Qual;
use eframe::egui::{
    pos2, vec2, Align2, CursorIcon, Rect, Sense, Stroke, ThemePreference, Ui, UiBuilder,
};
use visual::{dica, fonte, icone, iniciais, medir, tema};

pub const LARGURA: f32 = 232.0;
pub const LARGURA_FECHADA: f32 = 52.0;
/// abaixo disso o menu mostra só os ícones (fechado)
const ESTREITO: f32 = 120.0;
/// ícones centrados nos 52 px do menu fechado (e no mesmo lugar com ele aberto)
const ICONE_X: f32 = 17.0;

/// O que foi clicado no menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ir {
    Mes,
    Empresas,
    Analise(Qual),
    Configuracoes,
    /// "Emitir balancete" (Domínio): automação sem cadastro, abre numa aba
    EmitirBalancete,
    /// "Fechar o mês em lote": o Simular de todas as automações de todas as empresas, numa aba
    FecharMes,
    /// os erros e avisos de todas as empresas, numa aba
    Apontamentos,
    /// abre a busca (o mesmo que Ctrl+K)
    Buscar,
    /// troca o tema: o do Windows, claro, escuro
    Tema,
    /// o botão do topo: fechar ou abrir o menu
    Alternar,
    /// a automação aberta `i` (na ordem de `abertas`) vem para a frente
    Aberta(usize),
    /// o "×" da automação aberta `i`
    FecharAberta(usize),
}

/// Qual item fica marcado.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Atual {
    Mes,
    Empresas,
    Analise(Qual),
    Config,
    /// a automação aberta `i`, na frente
    Aberta(usize),
}

/// Uma automação aberta no grupo "Abertas": o nome dela e a empresa (curta; vazia no Emitir balancete).
pub struct Aberta<'a> {
    pub nome: &'a str,
    pub empresa: &'a str,
}

pub struct Usuario<'a> {
    pub nome: &'a str,
    pub linha2: &'a str,
}

/// Andamento da competência no pé do menu.
pub struct Andamento<'a> {
    pub competencia: &'a str,
    pub feitas: usize,
    pub total: usize,
}

/// Item do menu: ícone, rótulo e contagem (ou "em breve" quando ainda não existe).
fn item(ui: &mut Ui, ic: &str, texto: &str, ativo: bool, atual: bool, canto: Option<&str>) -> bool {
    item_com_tecla(ui, ic, texto, ativo, atual, canto, None)
}

/// `item` com o atalho na dica do mouse.
fn item_com_tecla(
    ui: &mut Ui,
    ic: &str,
    texto: &str,
    ativo: bool,
    atual: bool,
    canto: Option<&str>,
    tecla: Option<&str>,
) -> bool {
    let (ret, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let p = ui.painter();
    let compacto = ret.width() < ESTREITO;
    let (x1, x2) = if compacto {
        (
            ret.left() + ICONE_X - 9.0,
            ret.left() + ICONE_X + 18.0 + 9.0,
        )
    } else {
        (ret.left() + 8.0, ret.right() - 8.0)
    };
    let caixa = Rect::from_min_max(pos2(x1, ret.top() + 1.0), pos2(x2, ret.bottom() - 1.0));
    if atual {
        p.rect_filled(caixa, 10.0, tema().marcado);
    } else if ativo && resp.hovered() {
        p.rect_filled(caixa, 10.0, tema().sobre);
    }
    let cor = if atual {
        tema().tinta
    } else if ativo {
        tema().apagado
    } else {
        tema().sutil
    };
    let meio = ret.center().y;
    let ix = if compacto { ICONE_X } else { 20.0 };
    let cor_ic = if atual { tema().acento } else { cor };
    icone(p, ic, pos2(ret.left() + ix, meio - 9.0), 18.0, cor_ic);
    let resp = match (compacto, tecla) {
        (true, _) => dica(resp, texto, tecla.or(canto)),
        (false, Some(t)) => dica(resp, texto, Some(t)),
        (false, None) => resp,
    };
    let clicou = ativo && resp.on_hover_cursor(CursorIcon::PointingHand).clicked();
    if compacto {
        return clicou;
    }
    let mut direita = ret.right() - 18.0;
    if let Some(t) = canto {
        let f = fonte("contagem");
        let w = medir(ui, t, f.clone(), f32::INFINITY).x;
        if ativo {
            let pil = Rect::from_min_max(
                pos2(direita - w - 12.0, meio - 9.0),
                pos2(direita, meio + 9.0),
            );
            p.rect_filled(pil, 9.0, tema().contagem);
            p.text(pil.center(), Align2::CENTER_CENTER, t, f, tema().apagado);
            direita = pil.left() - 8.0;
        } else {
            p.text(
                pos2(direita, meio),
                Align2::RIGHT_CENTER,
                t,
                f,
                tema().sutil,
            );
            direita -= w + 8.0;
        }
    }
    let x = ret.left() + 48.0;
    let galeria = ui.fonts_mut(|fs| {
        let f = if atual {
            fonte("corpo_m")
        } else {
            fonte("corpo")
        };
        let mut job = eframe::egui::text::LayoutJob::simple_singleline(texto.to_owned(), f, cor);
        job.wrap.max_width = (direita - x).max(10.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        fs.layout_job(job)
    });
    let h = galeria.size().y;
    ui.painter().galley(pos2(x, meio - h / 2.0), galeria, cor);
    clicou
}

/// Automação aberta no menu: o nome, a empresa mais apagada e o "×" (no hover ou na da frente).
/// `Some(true)` = fechar, `Some(false)` = trazer para a frente. Fechado o menu, só o ícone (o nome no hover).
fn item_aberta(ui: &mut Ui, a: &Aberta, atual: bool) -> Option<bool> {
    let (ret, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let compacto = ret.width() < ESTREITO;
    let (x1, x2) = if compacto {
        (
            ret.left() + ICONE_X - 9.0,
            ret.left() + ICONE_X + 18.0 + 9.0,
        )
    } else {
        (ret.left() + 8.0, ret.right() - 8.0)
    };
    let caixa = Rect::from_min_max(pos2(x1, ret.top() + 1.0), pos2(x2, ret.bottom() - 1.0));
    let sobre = resp.hovered();
    let p = ui.painter().clone();
    if atual {
        p.rect_filled(caixa, 10.0, tema().marcado);
    } else if sobre {
        p.rect_filled(caixa, 10.0, tema().sobre);
    }
    let cor = if atual { tema().tinta } else { tema().apagado };
    let meio = ret.center().y;
    let ix = if compacto { ICONE_X } else { 20.0 };
    let cor_ic = if atual { tema().acento } else { cor };
    icone(
        &p,
        "arquivo",
        pos2(ret.left() + ix, meio - 9.0),
        18.0,
        cor_ic,
    );
    let rotulo = if a.empresa.is_empty() {
        a.nome.to_string()
    } else {
        format!("{} · {}", a.nome, a.empresa)
    };
    if compacto {
        let resp = resp
            .on_hover_text(rotulo)
            .on_hover_cursor(CursorIcon::PointingHand);
        return resp.clicked().then_some(false);
    }
    // o "×": na da frente sempre, nas outras só no hover
    let fx = Rect::from_min_max(
        pos2(caixa.right() - 28.0, meio - 11.0),
        pos2(caixa.right() - 6.0, meio + 11.0),
    );
    let no_x = resp.hover_pos().is_some_and(|q| fx.contains(q));
    let com_x = atual || sobre;
    if com_x {
        if no_x {
            p.rect_filled(fx, 6.0, tema().contagem);
        }
        icone(
            &p,
            "x",
            fx.center() - vec2(6.5, 6.5),
            13.0,
            if no_x { tema().tinta } else { tema().sutil },
        );
    }
    let x = ret.left() + 48.0;
    let direita = if com_x {
        fx.left() - 4.0
    } else {
        caixa.right() - 10.0
    };
    let galeria = ui.fonts_mut(|fs| {
        let mut job = eframe::egui::text::LayoutJob::default();
        let f = if atual {
            fonte("corpo_m")
        } else {
            fonte("corpo")
        };
        job.append(a.nome, 0.0, eframe::egui::TextFormat::simple(f, cor));
        if !a.empresa.is_empty() {
            job.append(
                &format!(" · {}", a.empresa),
                0.0,
                eframe::egui::TextFormat::simple(fonte("legenda"), tema().sutil),
            );
        }
        job.wrap.max_width = (direita - x).max(10.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        fs.layout_job(job)
    });
    let h = galeria.size().y;
    p.galley(pos2(x, meio - h / 2.0), galeria, cor);
    let resp = resp
        .on_hover_text(rotulo)
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.clicked().then_some(no_x && com_x)
}

/// Título de grupo em letra pequena; fechado fica vazio (a altura continua).
fn secao(ui: &mut Ui, texto: &str) {
    ui.add_space(18.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
    if r.width() >= ESTREITO {
        ui.painter().text(
            pos2(r.left() + 20.0, r.center().y),
            Align2::LEFT_CENTER,
            texto,
            fonte("contagem"),
            tema().sutil,
        );
    }
    ui.add_space(6.0);
}

/// Nome curto da escolha de tema, no canto do item.
fn nome_tema(p: ThemePreference) -> &'static str {
    match p {
        ThemePreference::System => "do Windows",
        ThemePreference::Light => "claro",
        ThemePreference::Dark => "escuro",
    }
}

/// A escolha seguinte do item Tema.
pub fn proximo_tema(p: ThemePreference) -> ThemePreference {
    match p {
        ThemePreference::System => ThemePreference::Light,
        ThemePreference::Light => ThemePreference::Dark,
        ThemePreference::Dark => ThemePreference::System,
    }
}

/// Desenha o menu em `ui` e devolve o que foi clicado. `largura` é a do conteúdo: aberto ou deslizando
/// (só corta, nada se rearruma) e 52 fechado.
pub fn painel(
    ui: &mut Ui,
    largura: f32,
    usuario: &Usuario,
    empresas: usize,
    atual: Option<Atual>,
    andamento: Option<&Andamento>,
    abertas: &[Aberta],
) -> Option<Ir> {
    let corte = ui.max_rect();
    ui.painter().rect_filled(corte, 0.0, tema().principal);
    ui.painter().line_segment(
        [
            pos2(corte.right() - 0.5, corte.top()),
            pos2(corte.right() - 0.5, corte.bottom()),
        ],
        Stroke::new(1.0, tema().linha),
    );
    let dentro = Rect::from_min_size(corte.min, vec2(largura, corte.height()));
    let mut filho = ui.new_child(UiBuilder::new().max_rect(dentro));
    filho.set_clip_rect(ui.clip_rect().intersect(corte));
    let ir = conteudo(&mut filho, usuario, empresas, atual, andamento, abertas);
    ui.allocate_rect(corte, Sense::hover());
    ir
}

fn conteudo(
    ui: &mut Ui,
    usuario: &Usuario,
    empresas: usize,
    atual: Option<Atual>,
    andamento: Option<&Andamento>,
    abertas: &[Aberta],
) -> Option<Ir> {
    let mut ir = None;
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    // topo: a marca (quadrado jade com o asterisco) e o botão de fechar e abrir o menu
    ui.add_space(18.0);
    let (topo, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let compacto = topo.width() < ESTREITO;
    if !compacto {
        let marca = Rect::from_min_size(pos2(topo.left() + 16.0, topo.top()), vec2(30.0, 30.0));
        ui.painter().rect_filled(marca, 9.0, tema().acento);
        ui.painter().text(
            marca.center(),
            Align2::CENTER_CENTER,
            "✳",
            fonte("nav"),
            tema().primaria_tinta,
        );
        ui.painter().text(
            pos2(marca.right() + 10.0, marca.center().y),
            Align2::LEFT_CENTER,
            "Central",
            fonte("nav"),
            tema().tinta,
        );
    }
    let x = if compacto {
        topo.left() + ICONE_X + 1.0
    } else {
        topo.right() - 34.0
    };
    let botao = Rect::from_min_max(
        pos2(x - 5.0, topo.top() + 2.0),
        pos2(x + 21.0, topo.bottom() - 2.0),
    );
    let resp = ui.interact(botao, ui.scope_id().with("alternar"), Sense::click());
    let sobre = resp.hovered();
    if sobre {
        ui.painter().rect_filled(botao, 6.0, tema().sobre);
    }
    icone(
        ui.painter(),
        "lateral",
        pos2(x, botao.center().y - 8.0),
        16.0,
        if sobre { tema().tinta } else { tema().sutil },
    );
    let texto = if compacto {
        "Abrir o menu"
    } else {
        "Fechar o menu"
    };
    let resp = dica(resp, texto, None);
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        ir = Some(Ir::Alternar);
    }
    ui.add_space(14.0);
    if item(ui, "busca", "Buscar", true, false, Some("Ctrl K")) {
        ir = Some(Ir::Buscar);
    }

    secao(ui, "Trabalho");
    if item_com_tecla(
        ui,
        "mes",
        "Mês",
        true,
        atual == Some(Atual::Mes),
        None,
        Some("Ctrl 1"),
    ) {
        ir = Some(Ir::Mes);
    }
    ui.add_space(2.0);
    let n = empresas.to_string();
    if item_com_tecla(
        ui,
        "empresas",
        "Empresas",
        true,
        atual == Some(Atual::Empresas),
        Some(&n),
        Some("Ctrl 2"),
    ) {
        ir = Some(Ir::Empresas);
    }

    secao(ui, "Análise");
    for (ic, texto, q, tecla) in [
        ("grafico", "Gargalos", Qual::Gargalos, "Ctrl 3"),
        ("relogio", "Prazos", Qual::Prazos, "Ctrl 4"),
        ("barras", "Comparar", Qual::Comparar, "Ctrl 5"),
    ] {
        if item_com_tecla(
            ui,
            ic,
            texto,
            true,
            atual == Some(Atual::Analise(q)),
            None,
            Some(tecla),
        ) {
            ir = Some(Ir::Analise(q));
        }
        ui.add_space(2.0);
    }

    if item(ui, "alerta", "Apontamentos", true, false, None) {
        ir = Some(Ir::Apontamentos);
    }

    // automações do Domínio que não dependem do cadastro (a empresa é digitada nelas)
    secao(ui, "Ferramentas");
    if item(ui, "sino", "Fechar o mês em lote", true, false, None) {
        ir = Some(Ir::FecharMes);
    }
    ui.add_space(2.0);
    if item(ui, "arquivo", "Emitir balancete", true, false, None) {
        ir = Some(Ir::EmitirBalancete);
    }

    // pé: tema, Configurações, andamento da competência e usuário
    let pe = 36.0 + 36.0 + 14.0 + if andamento.is_some() { 44.0 } else { 0.0 } + 52.0;
    // as automações abertas, no espaço que sobra até o pé (rolando, se forem muitas)
    if !abertas.is_empty() {
        secao(ui, "Abertas");
        let altura = (ui.available_height() - pe - 8.0).max(36.0);
        eframe::egui::ScrollArea::vertical()
            .id_salt("abertas")
            .max_height(altura)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                // a que acabou de vir para a frente aparece, mesmo se a lista estiver rolada
                let id = eframe::egui::Id::unique("abertas_frente");
                let frente = match atual {
                    Some(Atual::Aberta(i)) => Some(i),
                    _ => None,
                };
                let antes = ui.data(|d| d.get_temp::<Option<usize>>(id)).flatten();
                ui.data_mut(|d| d.insert_temp(id, frente));
                for (i, a) in abertas.iter().enumerate() {
                    let na_frente = frente == Some(i);
                    if na_frente && antes != frente {
                        let r = ui.cursor();
                        ui.scroll_to_rect(Rect::from_min_size(r.min, vec2(r.width(), 36.0)), None);
                    }
                    match item_aberta(ui, a, na_frente) {
                        Some(true) => ir = Some(Ir::FecharAberta(i)),
                        Some(false) => ir = Some(Ir::Aberta(i)),
                        None => {}
                    }
                }
            });
    }
    let resto = ui.available_height();
    ui.add_space((resto - pe).max(8.0));
    let preferencia = ui.ctx().options(|o| o.theme_preference);
    if item(
        ui,
        "tema",
        "Tema",
        true,
        false,
        Some(nome_tema(preferencia)),
    ) {
        ir = Some(Ir::Tema);
    }
    if item_com_tecla(
        ui,
        "config",
        "Configurações",
        true,
        atual == Some(Atual::Config),
        None,
        Some("Ctrl ,"),
    ) {
        ir = Some(Ir::Configuracoes);
    }
    ui.add_space(8.0);
    let (l, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            pos2(l.left() + 12.0, l.top()),
            pos2(l.right() - 12.0, l.top()),
        ],
        Stroke::new(1.0, tema().contagem),
    );
    ui.add_space(5.0);
    if let Some(a) = andamento {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        if r.width() >= ESTREITO {
            let p = ui.painter();
            p.text(
                pos2(r.left() + 20.0, r.top() + 12.0),
                Align2::LEFT_CENTER,
                format!("Competência {}", a.competencia),
                fonte("legenda"),
                tema().apagado,
            );
            p.text(
                pos2(r.right() - 20.0, r.top() + 12.0),
                Align2::RIGHT_CENTER,
                format!("{}/{}", a.feitas, a.total),
                fonte("legenda_m"),
                tema().tinta,
            );
            let barra = Rect::from_min_max(
                pos2(r.left() + 20.0, r.top() + 26.0),
                pos2(r.right() - 20.0, r.top() + 32.0),
            );
            p.rect_filled(barra, 3.0, tema().contagem);
            if a.total > 0 {
                let w = barra.width() * a.feitas as f32 / a.total as f32;
                p.rect_filled(
                    Rect::from_min_size(barra.min, vec2(w, barra.height())),
                    3.0,
                    tema().acento,
                );
            }
        }
    }
    let (u, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let p = ui.painter();
    let centro = pos2(u.left() + ICONE_X + 9.0, u.center().y);
    p.circle_filled(centro, 15.0, tema().contagem);
    p.text(
        centro,
        Align2::CENTER_CENTER,
        iniciais(usuario.nome),
        fonte("contagem"),
        tema().tinta,
    );
    if u.width() >= ESTREITO {
        let x = centro.x + 25.0;
        p.text(
            pos2(x, u.center().y - 1.0),
            Align2::LEFT_BOTTOM,
            usuario.nome,
            fonte("corpo_m"),
            tema().tinta,
        );
        p.text(
            pos2(x, u.center().y + 1.0),
            Align2::LEFT_TOP,
            usuario.linha2,
            fonte("contagem"),
            tema().sutil,
        );
    }
    ir
}
