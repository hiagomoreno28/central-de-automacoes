//! Pedaços de tela iguais nas automações em Rust, no mesmo visual das telas principais da Central (ESTILO.md,
//! "Telas das automações"): cabeçalho, cartão de entrada, linha de arquivo com selo, abas em cápsula, tabela
//! em cartão, o registro (o `ScrolledText` do Python), as cores de situação e a caixa de mensagem por cima
//! da aba.

use eframe::egui::{
    self, pos2, vec2, Align, Color32, Frame, Key, Layout, Margin, Rect, RichText, ScrollArea,
    Shadow, Stroke, TextEdit, Ui,
};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
pub use visual::{cabecalho, cartao, chip, secao, selo, tema};
use visual::{fonte, Botao, Estilo};

/// Leitura em segundo plano (PDFs da pasta do mês, razão, extrato): a tarefa roda numa thread e a tela continua
/// respondendo; quando ela termina, a tela é redesenhada e [`SegundoPlano::terminou`] devolve o resultado (uma
/// vez só). Dentro da tarefa só ler e calcular: o que mostra fica na tela, depois de `terminou`. Enquanto lê, a
/// tela desliga os botões e os campos que mudariam a leitura e mostra [`selo_lendo`] com `o_que`.
pub struct SegundoPlano<T> {
    rx: Receiver<Result<T, String>>,
    /// "Lendo os PDFs do mês...": o que aparece no selo
    pub o_que: String,
}

/// Mensagem de quando a leitura para no meio (um erro do programa, não do arquivo).
pub const LEITURA_PAROU: &str =
    "A leitura parou com um erro inesperado. Tente de novo; se repetir, me mande os arquivos.";

impl<T: Send + 'static> SegundoPlano<T> {
    pub fn iniciar(
        ctx: &egui::Context,
        o_que: impl Into<String>,
        tarefa: impl FnOnce() -> T + Send + 'static,
    ) -> Self {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(tarefa)).map_err(|e| {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                if msg.is_empty() {
                    LEITURA_PAROU.to_string()
                } else {
                    format!("{LEITURA_PAROU}\n{msg}")
                }
            });
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        Self {
            rx,
            o_que: o_que.into(),
        }
    }

    /// `Some` quando a tarefa acabou: `Ok` com o que ela devolveu, `Err` se ela parou no meio.
    pub fn terminou(&self) -> Option<Result<T, String>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(LEITURA_PAROU.to_string())),
        }
    }
}

/// Selo "Lendo..." com a rodinha, nas ações do cabeçalho enquanto um [`SegundoPlano`] roda.
pub fn selo_lendo(ui: &mut Ui, texto: &str) {
    selo_tom(ui, texto, Tom::Info);
    ui.add(egui::Spinner::new().size(14.0).color(tema().info_tinta));
}

/// Tom de um selo ou aviso: as cores de situação da tela do Mês.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tom {
    Ok,
    Atencao,
    Erro,
    Info,
    Neutro,
}

impl Tom {
    /// (fundo claro, tinta escura) do selo.
    pub fn cores(self) -> (Color32, Color32) {
        match self {
            Tom::Ok => (visual::tema().positivo_fundo, visual::tema().positivo),
            Tom::Atencao => (visual::tema().ambar_fundo, visual::tema().ambar_tinta),
            Tom::Erro => (visual::tema().vermelho_fundo, visual::tema().vermelho_tinta),
            Tom::Info => (visual::tema().info_fundo, visual::tema().info_tinta),
            Tom::Neutro => (tema().painel, tema().apagado),
        }
    }
    /// Cor forte (pontinho do chip, barra).
    pub fn forte(self) -> Color32 {
        match self {
            Tom::Ok => visual::tema().verde,
            Tom::Atencao => visual::tema().ambar,
            Tom::Erro => visual::tema().vermelho,
            Tom::Info => visual::tema().acento,
            Tom::Neutro => visual::tema().sutil,
        }
    }
}

/// Selo no tom (fundo claro, tinta escura).
pub fn selo_tom(ui: &mut Ui, texto: &str, tom: Tom) -> egui::Response {
    let (f, c) = tom.cores();
    selo(ui, texto, f, c)
}

/// Uma frase em corpo na cor do tom (`Neutro` = apagado): lista vazia, "sem OFX", "tudo certo".
pub fn aviso(ui: &mut Ui, texto: &str, tom: Tom) {
    let cor = match tom {
        Tom::Neutro => tema().apagado,
        t => t.cores().1,
    };
    ui.label(RichText::new(texto).font(fonte("corpo")).color(cor));
}

/// Explicação curta em legenda apagada (debaixo de um título, em cima de uma tabela), quebrando a linha.
pub fn nota(ui: &mut Ui, texto: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(texto)
                .font(fonte("legenda"))
                .color(tema().apagado),
        )
        .wrap(),
    );
}

/// Linha fina (`LINHA`) separando partes de um cartão, com 12 px em cima e embaixo.
pub fn divisor(ui: &mut Ui) {
    ui.add_space(12.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, visual::tema().linha);
    ui.add_space(12.0);
}

/// Rótulo em cima, o campo (ou o que `conteudo` desenhar) embaixo: os campos do cartão de entrada.
pub fn campo_rotulado<R>(ui: &mut Ui, texto: &str, conteudo: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        rotulo(ui, texto);
        conteudo(ui)
    })
    .inner
}

/// Cartão de entrada: os campos da tela (empresa, competência, arquivos) num cartão branco, lado a lado
/// e quebrando a linha quando não cabem.
pub fn entrada<R>(ui: &mut Ui, conteudo: impl FnOnce(&mut Ui) -> R) -> R {
    cartao(ui, |ui| {
        ui.set_min_width(ui.available_width());
        conteudo(ui)
    })
}

/// Linha de um arquivo de entrada: rótulo (largura fixa), selo `ok` ("encontrado") e o nome, ou só o selo
/// `falta` no tom `tom_falta` quando `nome = None`; os botões à direita.
#[allow(clippy::too_many_arguments)]
pub fn linha_arquivo(
    ui: &mut Ui,
    texto: &str,
    largura_rotulo: f32,
    nome: Option<&str>,
    ok: &str,
    falta: &str,
    tom_falta: Tom,
    botoes: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.set_min_height(36.0);
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.allocate_ui_with_layout(
            vec2(largura_rotulo, 36.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(largura_rotulo);
                rotulo(ui, texto);
            },
        );
        match nome {
            Some(n) => {
                selo_tom(ui, ok, Tom::Ok);
                ui.add(
                    egui::Label::new(RichText::new(n).font(fonte("corpo")).color(tema().tinta))
                        .truncate(),
                );
            }
            None => {
                selo_tom(ui, falta, tom_falta);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            botoes(ui);
        });
    });
}

/// Abas em cápsula (os chips dos filtros do Mês): a atual escura. Devolve `true` se trocou.
pub fn abas<T: PartialEq + Copy>(ui: &mut Ui, itens: &[(T, String)], atual: &mut T) -> bool {
    let mut trocou = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (v, t) in itens {
            if chip(ui, t, *atual == *v, None).clicked() && *atual != *v {
                *atual = *v;
                trocou = true;
            }
        }
    });
    trocou
}

/// Sombra curta dos cartões (a do `visual::cartao`).
pub fn sombra() -> Shadow {
    Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(14),
    }
}

/// O registro: texto em fonte mono, sem quebrar as linhas (as do TXT são compridas), sempre no fim.
pub fn registro(ui: &mut Ui, id: &str, texto: &str, altura: f32) {
    registro_ui(ui, id, texto, altura, false);
}

/// [`registro`] quebrando as linhas compridas: o de frases (avisos, caminhos), que não cabem na largura.
pub fn registro_quebrado(ui: &mut Ui, id: &str, texto: &str, altura: f32) {
    registro_ui(ui, id, texto, altura, true);
}

fn registro_ui(ui: &mut Ui, id: &str, texto: &str, altura: f32, quebra: bool) {
    Frame::NONE
        .fill(tema().afundado)
        .stroke(Stroke::new(1.0, tema().linha_campo))
        .corner_radius(10)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_size(vec2(ui.available_width(), altura));
            ScrollArea::new([!quebra, true])
                .id_salt(id)
                .max_height(altura)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    let l = egui::Label::new(
                        RichText::new(texto)
                            .font(fonte("texto"))
                            .color(tema().tinta),
                    );
                    ui.add(if quebra { l.wrap() } else { l.extend() });
                });
        });
}

pub fn rotulo(ui: &mut Ui, texto: &str) {
    ui.label(
        RichText::new(texto)
            .font(fonte("legenda_m"))
            .color(tema().apagado),
    );
}

pub fn campo(ui: &mut Ui, texto: &mut String, largura: f32, direita: bool) -> egui::Response {
    // 36 px de altura, como os botões (`Botao`), para ficarem alinhados na mesma linha
    let t = TextEdit::singleline(texto)
        .font(fonte("corpo"))
        .desired_width(largura)
        .min_size(vec2(largura, 36.0))
        .align(if direita {
            egui::Align2::RIGHT_CENTER
        } else {
            egui::Align2::LEFT_CENTER
        })
        .margin(Margin::symmetric(10, 5));
    ui.add(t)
}

/// Caixa de mensagem por cima da aba (o `messagebox` do Python): devolve o botão clicado (Esc = o último).
pub fn modal(
    ctx: &egui::Context,
    id: &str,
    titulo: &str,
    texto: &str,
    botoes: &[&str],
) -> Option<usize> {
    let mut escolha = None;
    let moldura = Frame::NONE
        .fill(tema().elevado)
        .stroke(Stroke::new(1.0, tema().linha))
        .corner_radius(16)
        .inner_margin(Margin::same(20));
    let janela = egui::Modal::new(egui::Id::unique(id)).frame(moldura);
    janela.show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.label(RichText::new(titulo).font(fonte("nav")).color(tema().tinta));
        ui.add_space(10.0);
        ui.label(
            RichText::new(texto)
                .font(fonte("corpo"))
                .color(tema().tinta),
        );
        ui.add_space(16.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (i, b) in botoes.iter().enumerate().rev() {
                let estilo = if i == 0 {
                    Estilo::Primario
                } else {
                    Estilo::Contorno
                };
                if ui.add(Botao::new(b).estilo(estilo)).clicked() {
                    escolha = Some(i);
                }
            }
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            escolha = Some(botoes.len() - 1);
        }
    });
    escolha
}

/// Altura de uma linha das tabelas.
pub const ALTURA_LINHA: f32 = 28.0;

/// Uma linha de [`tabela`]: cor do texto, negrito e os valores das colunas.
pub type LinhaTabela<'a> = (egui::Color32, bool, &'a [String]);

/// Tabela com cabeçalho e rolagem (o `Treeview` do Python; só desenha as linhas visíveis). Cada coluna é
/// (título, largura, alinhada à direita). Devolve a linha clicada e se foi duplo clique.
pub fn tabela(
    ui: &mut Ui,
    id: &str,
    colunas: &[(&str, f32, bool)],
    linhas: &[LinhaTabela],
    marcada: Option<usize>,
    altura: f32,
) -> Option<(usize, bool)> {
    tabela_ordenavel(ui, id, colunas, linhas, marcada, altura, &[], &mut None)
}

/// Ordem de uma tabela: a coluna e se é crescente.
pub type Ordem = Option<(usize, bool)>;

/// Troca a ordem ao clicar no cabeçalho da coluna `c`: a 1ª vez crescente, a 2ª decrescente, e assim por diante.
pub fn alternar_ordem(ordem: &mut Ordem, c: usize) {
    *ordem = match *ordem {
        Some((atual, crescente)) if atual == c => Some((c, !crescente)),
        _ => Some((c, true)),
    };
}

/// [`tabela`] com as colunas de `ordenaveis` clicáveis no cabeçalho (pedido do escritório, 15/12/2026): o clique
/// troca `ordem` (crescente/decrescente) e o cabeçalho mostra a seta. Quem chama ordena as linhas pela `ordem`.
#[allow(clippy::too_many_arguments)]
pub fn tabela_ordenavel(
    ui: &mut Ui,
    id: &str,
    colunas: &[(&str, f32, bool)],
    linhas: &[LinhaTabela],
    marcada: Option<usize>,
    altura: f32,
    ordenaveis: &[usize],
    ordem: &mut Ordem,
) -> Option<(usize, bool)> {
    use egui::{Label, Sense};
    let mut clicada = None;
    let total_w: f32 = colunas.iter().map(|c| c.1).sum::<f32>()
        + ui.spacing().item_spacing.x * colunas.len().saturating_sub(1) as f32;
    Frame::NONE
        .fill(tema().elevado)
        .stroke(Stroke::new(1.0, tema().linha))
        .corner_radius(16)
        .inner_margin(Margin::symmetric(12, 10))
        .shadow(sombra())
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ScrollArea::horizontal()
                .id_salt(format!("{id} horizontal"))
                .show(ui, |ui| {
                    // faixa do cabeçalho em `painel`
                    let larg = total_w.max(ui.available_width());
                    let faixa = Rect::from_min_size(
                        ui.cursor().min - vec2(4.0, 2.0),
                        vec2(larg + 8.0, ALTURA_LINHA + 4.0),
                    );
                    ui.painter().rect_filled(faixa, 8.0, tema().painel);
                    let mut ordenar = None;
                    ui.horizontal(|ui| {
                        for (c, (t, w, direita)) in colunas.iter().enumerate() {
                            let lay = if *direita {
                                Layout::right_to_left(Align::Center)
                            } else {
                                Layout::left_to_right(Align::Center)
                            };
                            let clicavel = ordenaveis.contains(&c);
                            let titulo = match *ordem {
                                Some((oc, crescente)) if oc == c && clicavel => {
                                    format!("{t} {}", if crescente { "▲" } else { "▼" })
                                }
                                _ => t.to_string(),
                            };
                            ui.allocate_ui_with_layout(vec2(*w, ALTURA_LINHA), lay, |ui| {
                                ui.set_min_width(*w);
                                let cor = if clicavel && ordem.is_some_and(|(oc, _)| oc == c) {
                                    tema().tinta
                                } else {
                                    tema().apagado
                                };
                                let mut l = Label::new(
                                    RichText::new(titulo).font(fonte("legenda_m")).color(cor),
                                )
                                .truncate();
                                if clicavel {
                                    l = l.sense(Sense::click());
                                }
                                let r = ui.add(l);
                                if clicavel {
                                    let r = r
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(
                                            "Clique para ordenar (crescente/decrescente)",
                                        );
                                    if r.clicked() {
                                        ordenar = Some(c);
                                    }
                                }
                            });
                        }
                    });
                    if let Some(c) = ordenar {
                        alternar_ordem(ordem, c);
                    }
                    ScrollArea::vertical()
                        .id_salt(id)
                        .max_height(altura)
                        .auto_shrink([false, false])
                        .show_rows(ui, ALTURA_LINHA, linhas.len(), |ui, faixa| {
                            let larg = total_w.max(ui.available_width());
                            for k in faixa {
                                let (cor, negrito, valores) = linhas[k];
                                // fundo da linha: marcada em `marcado`, sob o mouse em `sobre`
                                let r_linha = Rect::from_min_size(
                                    pos2(ui.cursor().min.x - 4.0, ui.cursor().min.y),
                                    vec2(larg + 8.0, ALTURA_LINHA),
                                );
                                if marcada == Some(k) {
                                    ui.painter().rect_filled(r_linha, 6.0, tema().marcado);
                                } else if ui.rect_contains_pointer(r_linha) {
                                    ui.painter().rect_filled(r_linha, 6.0, tema().sobre);
                                }
                                let resp = ui
                                    .horizontal(|ui| {
                                        for (v, (_, w, direita)) in valores.iter().zip(colunas) {
                                            let t = RichText::new(v)
                                                .font(fonte(if negrito {
                                                    "corpo_m"
                                                } else {
                                                    "corpo"
                                                }))
                                                .color(cor);
                                            let lay = if *direita {
                                                Layout::right_to_left(Align::Center)
                                            } else {
                                                Layout::left_to_right(Align::Center)
                                            };
                                            let r = ui
                                                .allocate_ui_with_layout(
                                                    vec2(*w, ALTURA_LINHA),
                                                    lay,
                                                    |ui| {
                                                        ui.set_min_width(*w);
                                                        ui.add(
                                                            Label::new(t)
                                                                .truncate()
                                                                .sense(Sense::click()),
                                                        )
                                                    },
                                                )
                                                .inner;
                                            if r.double_clicked() {
                                                clicada = Some((k, true));
                                            } else if r.clicked() && clicada.is_none() {
                                                clicada = Some((k, false));
                                            }
                                        }
                                    })
                                    .response
                                    .interact(Sense::click());
                                if resp.double_clicked() {
                                    clicada = Some((k, true));
                                } else if resp.clicked() && clicada.is_none() {
                                    clicada = Some((k, false));
                                }
                            }
                        });
                });
        });
    clicada
}

/// Subtítulo do cabeçalho das automações que escolhem a empresa: o nome dela, ou quantas estão ligadas.
pub fn sub_empresas(nomes: &[String], automacao: &str) -> String {
    match nomes.len() {
        0 => format!("Nenhuma empresa com {automacao} ligado"),
        1 => nomes[0].clone(),
        n => format!("{n} empresas com {automacao} ligado"),
    }
}

/// Cabeçalho das automações de simular e gerar (Estoque, RJ, EFDs): "Gerar TXT" é o principal, "Simular"
/// em contorno. Devolve (gerar, simular).
pub fn topo_gerar(ui: &mut Ui, titulo: &str, sub: &str, lendo: Option<&str>) -> (bool, bool) {
    let (mut gerar, mut simular) = (false, false);
    let livre = lendo.is_none();
    cabecalho(ui, titulo, sub, |ui| {
        gerar = ui
            .add(
                Botao::new("Gerar TXT")
                    .estilo(Estilo::Primario)
                    .ativo(livre),
            )
            .clicked();
        simular = ui.add(Botao::new("Simular").ativo(livre)).clicked();
        if let Some(t) = lendo {
            selo_lendo(ui, t);
        }
    });
    (gerar, simular)
}

/// Combo "Empresa" do cartão de entrada (só quando há mais de uma empresa; com uma, ela já está no
/// subtítulo).
pub fn escolha_empresa(ui: &mut Ui, id: &str, nomes: &[String], escolhida: &mut usize) {
    if nomes.len() < 2 {
        return;
    }
    campo_rotulado(ui, "Empresa", |ui| {
        let atual = nomes[*escolhida].clone();
        combo(ui, id, &atual, 260.0, |ui| {
            for (i, n) in nomes.iter().enumerate() {
                ui.selectable_value(escolhida, i, n);
            }
        });
    });
}

/// Cartão "Histórico" (os TXT já gerados): grade com rótulos em legenda e os valores em corpo, rolando
/// dentro de `altura`. `direita(i)` = a coluna `i` alinha à direita (valores).
pub fn historico<L: AsRef<[String]>>(
    ui: &mut Ui,
    id: &str,
    nota_txt: &str,
    colunas: &[&str],
    direita: impl Fn(usize) -> bool,
    linhas: &[L],
    altura: f32,
) {
    secao(
        ui,
        "Histórico",
        nota_txt,
        |_| {},
        |ui| {
            if linhas.is_empty() {
                aviso(ui, "Nenhum TXT gerado ainda.", Tom::Neutro);
                ui.add_space((altura - 20.0).max(0.0));
                return;
            }
            // rola para o lado também: com o menu lateral do lado, a metade da aba pode ser mais estreita que a grade
            ScrollArea::both()
                .id_salt(id)
                .max_height(altura)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new(format!("{id} grade"))
                        .num_columns(colunas.len())
                        .min_col_width(60.0)
                        .spacing(vec2(24.0, 8.0))
                        .show(ui, |ui| {
                            for t in colunas {
                                rotulo(ui, t);
                            }
                            ui.end_row();
                            for l in linhas {
                                for (i, v) in l.as_ref().iter().enumerate() {
                                    let t =
                                        RichText::new(v).font(fonte("corpo")).color(tema().tinta);
                                    if direita(i) {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| ui.label(t),
                                        );
                                    } else {
                                        ui.label(t);
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
        },
    );
}

/// O registro e o histórico lado a lado, no espaço que sobra da aba (um embaixo do outro se ela for
/// estreita). `hist(ui, altura)` desenha o histórico (normalmente [`historico`]).
pub fn registro_e_historico(ui: &mut Ui, id: &str, texto: &str, hist: impl FnOnce(&mut Ui, f32)) {
    let livre = ui.available_height();
    if ui.available_width() >= 900.0 {
        let alto = (livre - 90.0).max(120.0);
        ui.columns(2, |cols| {
            secao(
                &mut cols[0],
                "Registro",
                "",
                |_| {},
                |ui| registro(ui, id, texto, alto - 20.0),
            );
            hist(&mut cols[1], alto + 2.0);
        });
    } else {
        let hist_h = (livre * 0.3).clamp(90.0, 220.0);
        let reg_h = (livre - hist_h - 180.0).max(120.0);
        secao(
            ui,
            "Registro",
            "",
            |_| {},
            |ui| registro(ui, id, texto, reg_h),
        );
        ui.add_space(16.0);
        hist(ui, hist_h);
    }
}

/// Cabeçalho das automações com robô (Relatórios da Folha, Emitir balancete): "Iniciar" é o principal (só
/// com o robô parado), "Parar", "Calibrar cliques" e "Testar posições"; enquanto roda, o selo "Rodando".
/// Devolve o botão clicado: 0 Iniciar, 1 Parar, 2 Calibrar, 3 Testar.
pub fn topo_robo(ui: &mut Ui, titulo: &str, rodando: bool) -> Option<usize> {
    let mut clicado = None;
    cabecalho(
        ui,
        titulo,
        "Mova o mouse para um canto da tela para interromper o robô.",
        |ui| {
            if ui
                .add(
                    Botao::new("Iniciar")
                        .estilo(Estilo::Primario)
                        .ativo(!rodando),
                )
                .clicked()
            {
                clicado = Some(0);
            }
            if ui.add(Botao::new("Parar").ativo(rodando)).clicked() {
                clicado = Some(1);
            }
            if ui
                .add(Botao::new("Testar posições").ativo(!rodando))
                .clicked()
            {
                clicado = Some(3);
            }
            if ui
                .add(Botao::new("Calibrar cliques").ativo(!rodando))
                .clicked()
            {
                clicado = Some(2);
            }
            if rodando {
                selo_tom(ui, "Rodando", Tom::Info);
            }
        },
    );
    clicado
}

/// Duas colunas no espaço que sobra: a esquerda com largura fixa (rola se não couber), a direita com o
/// resto. As telas com robô (configuração à esquerda, receita e registro à direita).
pub fn duas_colunas<T>(
    ui: &mut Ui,
    id: &str,
    largura_esq: f32,
    estado: &mut T,
    esq: impl FnOnce(&mut Ui, &mut T),
    dir: impl FnOnce(&mut Ui, &mut T),
) {
    let altura = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.allocate_ui_with_layout(
            vec2(largura_esq, altura),
            Layout::top_down(Align::Min),
            |ui| {
                ScrollArea::vertical()
                    .id_salt(id)
                    .auto_shrink([false, false])
                    .show(ui, |ui| esq(ui, estado));
            },
        );
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), altura),
            Layout::top_down(Align::Min),
            |ui| dir(ui, estado),
        );
    });
}

/// Editor de texto longo (receita em JSON, regras) no fundo `AFUNDADO` com a borda dos campos, enchendo
/// `altura`.
pub fn editor_texto(ui: &mut Ui, id: &str, texto: &mut String, altura: f32, dica: &str) {
    Frame::NONE
        .fill(tema().afundado)
        .stroke(Stroke::new(1.0, tema().linha_campo))
        .corner_radius(10)
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt(id)
                .max_height(altura)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(texto)
                            .font(fonte("texto"))
                            .frame(Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .min_size(vec2(0.0, altura))
                            .hint_text(dica),
                    );
                });
        });
}

/// Combo com 36 px de altura (a dos campos e botões), para ficar alinhado na mesma linha.
pub fn combo<R>(
    ui: &mut Ui,
    id: &str,
    escolhido: &str,
    largura: f32,
    itens: impl FnOnce(&mut Ui) -> R,
) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 36.0;
        ui.spacing_mut().button_padding = vec2(10.0, 8.0);
        egui::ComboBox::from_id_salt(id)
            .selected_text(RichText::new(escolhido).font(fonte("corpo")))
            .width(largura)
            .height(320.0)
            .show_ui(ui, itens)
            .response
    })
    .inner
}

#[cfg(test)]
mod testes {
    use super::*;

    fn esperar<T: Send + 'static>(t: &SegundoPlano<T>) -> Result<T, String> {
        for _ in 0..500 {
            if let Some(r) = t.terminou() {
                return r;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("a tarefa não terminou");
    }

    #[test]
    fn segundo_plano_devolve_o_resultado_uma_vez() {
        let ctx = egui::Context::default();
        let (tx, rx) = channel::<()>();
        let t = SegundoPlano::iniciar(&ctx, "Lendo...", move || {
            // só termina quando o teste deixa: enquanto isso, `terminou` não espera
            rx.recv().unwrap();
            42
        });
        assert_eq!(t.o_que, "Lendo...");
        assert!(t.terminou().is_none());
        tx.send(()).unwrap();
        assert_eq!(esperar(&t), Ok(42));
    }

    #[test]
    fn segundo_plano_que_para_no_meio_vira_erro() {
        let ctx = egui::Context::default();
        let t = SegundoPlano::<u8>::iniciar(&ctx, "Lendo...", || panic!("índice fora"));
        let e = esperar(&t).unwrap_err();
        assert!(
            e.starts_with(LEITURA_PAROU) && e.ends_with("índice fora"),
            "{e}"
        );
    }
}
