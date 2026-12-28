//! As telas da Central: Empresas (busca e cartões) e a da empresa (automações por área, "Abrir"), a grade
//! paginada dos cartões e as janelas por cima (avisos e "Validar cadastro"). Mesmos textos e medidas da
//! Central Python (`tela_empresas`, `tela_automacoes`, `Paginas`).

pub(crate) mod analise;
pub(crate) mod busca;
pub(crate) mod cadastro;
pub(crate) mod empresa;
mod grade;
pub(crate) mod mes;

use crate::paginas::{self, Celula, Secao, VAO};
use crate::{Acao, Central, Tela};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CursorIcon, Frame, Id, Key, Layout, Margin, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui,
};
use std::time::{Duration, Instant};
use visual::{bloco_elevado, fonte, icone, iniciais, medir, tema, Botao, Estilo};

const RODAPE: f32 = 46.0;

fn plural(n: usize, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

pub(crate) use visual::cabecalho;

fn texto_em(
    ui: &Ui,
    texto: &str,
    f: egui::FontId,
    cor: Color32,
    largura: f32,
) -> std::sync::Arc<egui::Galley> {
    ui.fonts_mut(|fs| fs.layout(texto.to_owned(), f, cor, largura))
}

/// O painel lateral está deslizando: a grade mantém as colunas e só muda a largura dos cartões (como os
/// cartões do Plick e a foto esticada do Python), e se rearruma uma vez no fim.
pub(crate) fn deslizando(ctx: &egui::Context, sim: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("deslizando"), sim));
}

/// Grade de cartões em páginas (sem rolagem), com os números das páginas no rodapé e a roda do mouse
/// trocando de página. `altura(secao, item, largura)` mede um cartão; `cab` e `cartao` desenham.
#[allow(clippy::too_many_arguments)]
fn grade(
    ui: &mut Ui,
    pagina: &mut usize,
    ultima_roda: &mut Option<Instant>,
    minimo: f32,
    titulos: &[(Option<String>, usize)],
    altura: &dyn Fn(&Ui, usize, usize, f32) -> f32,
    cab: &mut dyn FnMut(&mut Ui, Rect, usize, usize),
    cartao: &mut dyn FnMut(&mut Ui, Rect, usize, usize),
) {
    let livre = ui.available_rect_before_wrap();
    let area = Rect::from_min_max(livre.min, pos2(livre.max.x, livre.max.y - RODAPE));
    let rodape = Rect::from_min_max(pos2(livre.min.x, area.max.y), livre.max);
    ui.allocate_rect(livre, Sense::hover());
    if area.width() < 50.0 || area.height() < 50.0 {
        return;
    }
    let ctx = ui.ctx().clone();
    let id_cols = Id::unique("colunas da grade");
    let fixas = ctx
        .data(|d| d.get_temp::<bool>(Id::unique("deslizando")))
        .unwrap_or(false)
        .then(|| ctx.data(|d| d.get_temp::<usize>(id_cols)))
        .flatten();
    let (cols, larg) = match fixas {
        Some(c) => (c, (area.width() - VAO * (c as f32 - 1.0)) / c as f32),
        None => paginas::colunas(area.width(), minimo),
    };
    ctx.data_mut(|d| d.insert_temp(id_cols, cols));
    let secoes: Vec<Secao> = titulos
        .iter()
        .enumerate()
        .map(|(s, (t, n))| Secao {
            titulo: t.clone(),
            alturas: (0..*n).map(|i| altura(ui, s, i, larg)).collect(),
        })
        .collect();
    let alt_cab = 12.0
        + medir(ui, "Área", fonte("legenda_m"), f32::INFINITY)
            .y
            .max(20.0)
        + 12.0;
    let pags = paginas::paginar(&secoes, cols, alt_cab, area.height());
    *pagina = (*pagina).min(pags.len().saturating_sub(1));

    // roda do mouse: uma página por giro (no touchpad, no máximo uma a cada 0,3 s)
    if ui.rect_contains_pointer(livre) {
        let roda: f32 = ui.input(|i| {
            i.raw
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                    _ => None,
                })
                .sum()
        });
        let pode = ultima_roda.is_none_or(|t| t.elapsed() > Duration::from_millis(300));
        if roda != 0.0 && pode {
            *ultima_roda = Some(Instant::now());
            if roda < 0.0 && *pagina + 1 < pags.len() {
                *pagina += 1;
            } else if roda > 0.0 && *pagina > 0 {
                *pagina -= 1;
            }
        }
    }

    let x_col = |c: usize| area.left() + c as f32 * (larg + VAO);
    let mut y = area.top();
    for linha in pags.get(*pagina).map(Vec::as_slice).unwrap_or(&[]) {
        for &(celula, col, span) in &linha.celulas {
            let w = span as f32 * larg + (span as f32 - 1.0) * VAO;
            match celula {
                Celula::Cab { secao, total } => {
                    let r = Rect::from_min_size(pos2(x_col(col), y), vec2(w, linha.altura));
                    cab(ui, r, secao, total);
                }
                Celula::Cartao { secao, item } => {
                    let r = Rect::from_min_size(pos2(x_col(col), y), vec2(w, linha.altura - VAO));
                    cartao(ui, r, secao, item);
                }
            }
        }
        y += linha.altura;
    }

    // rodapé: ‹ 1 2 3 › (a atual em primário)
    let n = pags.len();
    if n < 2 {
        return;
    }
    let rotulos: Vec<String> = std::iter::once("‹".to_string())
        .chain((1..=n).map(|p| p.to_string()))
        .chain(std::iter::once("›".to_string()))
        .collect();
    let larguras: Vec<f32> = rotulos
        .iter()
        .map(|t| 24.0 + medir(ui, t, fonte("corpo_m"), f32::INFINITY).x)
        .collect();
    let total: f32 = larguras.iter().sum::<f32>() + 4.0 * (rotulos.len() as f32 - 1.0);
    let mut x = rodape.center().x - total / 2.0;
    for (i, (t, w)) in rotulos.iter().zip(&larguras).enumerate() {
        let r = Rect::from_min_size(pos2(x, rodape.top() + 6.0), vec2(*w, 36.0));
        let (estilo, ativo) = match i {
            0 => (Estilo::Fantasma, *pagina > 0),
            _ if i == n + 1 => (Estilo::Fantasma, *pagina + 1 < n),
            _ if i - 1 == *pagina => (Estilo::Primario, true),
            _ => (Estilo::Fantasma, true),
        };
        if ui
            .put(r, Botao::new(t).estilo(estilo).ativo(ativo))
            .clicked()
        {
            *pagina = match i {
                0 => *pagina - 1,
                _ if i == n + 1 => *pagina + 1,
                _ => i - 1,
            };
        }
        x += w + 4.0;
    }
}

/// Mensagem no topo da área dos cartões (lista vazia).
fn vazio(ui: &mut Ui, texto: &str) {
    ui.label(
        RichText::new(texto)
            .font(fonte("corpo"))
            .color(tema().apagado),
    );
}

impl Central {
    // ---------- tela 1: Empresas ----------
    pub(crate) fn tela_empresas(&mut self, ui: &mut Ui) {
        let n = self.empresas.len();
        let sub = format!(
            "{} · {} automações",
            plural(n, "empresa", "empresas"),
            self.cat.len()
        );
        let (mut validar, mut recarregar, mut cfg, mut nova) = (false, false, false, false);
        cabecalho(ui, "Empresas", &sub, |ui| {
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
            self.carregar();
        }
        if cfg {
            self.abrir_cfg();
        }

        ui.add_space(24.0);
        let enter = self.busca_ui(ui);
        ui.add_space(24.0);

        let termo = central_sem_acento(self.busca.trim());
        let visiveis: Vec<usize> = (0..n)
            .filter(|&i| central_sem_acento(&self.empresas[i].nome).contains(&termo))
            .collect();
        if enter {
            if let Some(&i) = visiveis.first() {
                self.ir(Tela::Empresa(i));
                return;
            }
        }
        if visiveis.is_empty() {
            vazio(
                ui,
                if n > 0 {
                    "Nenhuma empresa com esse nome."
                } else {
                    "Nenhuma empresa cadastrada."
                },
            );
            return;
        }
        let empresas = &self.empresas;
        let cat = &self.cat;
        let mut abrir = None;
        let altura = |ui: &Ui, _s: usize, i: usize, w: f32| {
            let e = &empresas[visiveis[i]];
            let nome = medir(ui, &e.nome, fonte("nav"), (w - 32.0).max(80.0)).y;
            let leg = medir(ui, "1 automação", fonte("legenda"), f32::INFINITY).y;
            16.0 + 36.0 + 24.0 + nome + 2.0 + leg + 16.0 + 3.0
        };
        let mut cartao = |ui: &mut Ui, r: Rect, _s: usize, i: usize| {
            let e = &empresas[visiveis[i]];
            let resp = ui.interact(
                r,
                ui.scope_id().with(("empresa", visiveis[i])),
                Sense::click(),
            );
            let p = ui.painter();
            let borda = resp.hovered().then(|| Stroke::new(2.0, tema().linha_campo));
            bloco_elevado(p, r, 14.0, tema().elevado, borda);
            let d = r.shrink(16.0);
            let marca = Rect::from_min_size(d.min, vec2(36.0, 36.0));
            p.rect_filled(marca, 10.0, tema().contagem);
            p.text(
                marca.center(),
                Align2::CENTER_CENTER,
                iniciais(&e.nome),
                fonte("legenda_m"),
                tema().tinta,
            );
            icone(
                p,
                "seta",
                pos2(d.right() - 16.0, d.top()),
                16.0,
                tema().sutil,
            );
            let nome = texto_em(ui, &e.nome, fonte("nav"), tema().tinta, d.width().max(80.0));
            let y = d.top() + 36.0 + 24.0;
            let h = nome.size().y;
            p.galley(pos2(d.left(), y), nome, tema().tinta);
            let n = e.automacoes.iter().filter(|a| cat.contains_key(*a)).count();
            p.text(
                pos2(d.left(), y + h + 2.0),
                Align2::LEFT_TOP,
                plural(n, "automação", "automações"),
                fonte("legenda"),
                tema().apagado,
            );
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                abrir = Some(visiveis[i]);
            }
        };
        grade(
            ui,
            &mut self.pagina,
            &mut self.ultima_roda,
            220.0,
            &[(None, visiveis.len())],
            &altura,
            &mut |_, _, _, _| {},
            &mut cartao,
        );
        if let Some(i) = abrir {
            self.ir(Tela::Empresa(i));
        }
    }

    /// Campo de busca (360 x 38, lupa e "Buscar empresa"); devolve se apertou Enter nele.
    fn busca_ui(&mut self, ui: &mut Ui) -> bool {
        let id = Id::unique("busca");
        let (r, _) = ui.allocate_exact_size(vec2(360.0, 38.0), Sense::hover());
        let foco = ui.memory(|m| m.has_focus(id));
        let p = ui.painter();
        p.rect_filled(r, 10.0, tema().afundado);
        p.rect_stroke(
            r.shrink(0.5),
            10.0,
            Stroke::new(
                1.0,
                if foco {
                    tema().tinta
                } else {
                    tema().linha_campo
                },
            ),
            StrokeKind::Inside,
        );
        icone(
            p,
            "busca",
            pos2(r.left() + 12.0, r.center().y - 9.0),
            18.0,
            tema().sutil,
        );
        let campo = Rect::from_min_max(
            pos2(r.left() + 38.0, r.top() + 4.0),
            pos2(r.right() - 12.0, r.bottom() - 4.0),
        );
        let resp = ui.put(
            campo,
            egui::TextEdit::singleline(&mut self.busca)
                .id(id)
                .frame(egui::Frame::NONE)
                .font(fonte("corpo"))
                .text_color(tema().tinta)
                .align(Align2::LEFT_CENTER)
                .hint_text(RichText::new("Buscar empresa").color(tema().apagado))
                .desired_width(campo.width()),
        );
        if resp.changed() {
            self.pagina = 0;
        }
        if self.focar_busca {
            resp.request_focus();
            self.focar_busca = false;
        }
        resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    }

    // ---------- tela 2: automações da empresa ----------
    /// "← Empresas" (ou Esc), em legenda; escurece no hover.
    fn voltar_ui(&mut self, ui: &mut Ui) -> bool {
        let f = fonte("legenda");
        let w = 18.0 + medir(ui, "Empresas", f.clone(), f32::INFINITY).x;
        let (r, resp) = ui.allocate_exact_size(vec2(w, 18.0), Sense::click());
        let cor = if resp.hovered() {
            tema().tinta
        } else {
            tema().apagado
        };
        let p = ui.painter();
        icone(p, "voltar", pos2(r.left(), r.center().y - 7.0), 14.0, cor);
        p.text(
            pos2(r.left() + 18.0, r.center().y),
            Align2::LEFT_CENTER,
            "Empresas",
            f,
            cor,
        );
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    // ---------- janelas por cima ----------
    pub(crate) fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(v) = &self.validacao {
            let mut aberta = true;
            egui::Window::new(RichText::new(v.titulo.as_str()).font(fonte("nav")))
                .id(Id::unique("validacao"))
                .open(&mut aberta)
                .default_size([820.0, 480.0])
                .collapsible(false)
                .frame(
                    Frame::window(&ctx.global_style())
                        .fill(tema().principal)
                        .inner_margin(Margin::same(12)),
                )
                .show(ctx, |ui| {
                    let (texto, fundo, cor) = if v.erro {
                        (
                            "Há pendências (!!): veja o que falta abaixo.",
                            tema().vermelho_fundo,
                            tema().vermelho_tinta,
                        )
                    } else {
                        ("Tudo certo.", tema().positivo_fundo, tema().positivo)
                    };
                    Frame::NONE
                        .fill(fundo)
                        .corner_radius(10)
                        .inner_margin(Margin::symmetric(14, 6))
                        .show(ui, |ui| {
                            ui.label(RichText::new(texto).font(fonte("corpo_m")).color(cor));
                        });
                    ui.add_space(12.0);
                    Frame::NONE
                        .fill(tema().elevado)
                        .corner_radius(14)
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let mut t = v.texto.as_str();
                                ui.add(
                                    egui::TextEdit::multiline(&mut t)
                                        .font(fonte("texto"))
                                        .frame(Frame::NONE)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        });
                });
            if !aberta {
                self.validacao = None;
            }
        }

        let Some(aviso) = self.avisos.first() else {
            return;
        };
        let mut resposta = None;
        egui::Modal::new(Id::unique("aviso"))
            .frame(
                Frame::NONE
                    .fill(tema().elevado)
                    .stroke(Stroke::new(1.0, tema().linha))
                    .corner_radius(16)
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(
                    RichText::new(&aviso.titulo)
                        .font(fonte("nav"))
                        .color(if aviso.erro {
                            tema().vermelho_tinta
                        } else {
                            tema().tinta
                        }),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(&aviso.texto)
                        .font(fonte("corpo"))
                        .color(tema().tinta),
                );
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if aviso.acao.is_some() {
                        if ui.add(Botao::new("Sim").estilo(Estilo::Primario)).clicked() {
                            resposta = Some(true);
                        }
                        if ui.add(Botao::new("Não")).clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            resposta = Some(false);
                        }
                    } else if ui.add(Botao::new("OK").estilo(Estilo::Primario)).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                    {
                        resposta = Some(false);
                    }
                });
            });
        if let Some(sim) = resposta {
            let aviso = self.avisos.remove(0);
            if let (true, Some(Acao::AbrirCfg)) = (sim, aviso.acao) {
                self.abrir_cfg();
            }
        }
    }
}

fn central_sem_acento(t: &str) -> String {
    nucleo::central::sem_acento(t)
}
