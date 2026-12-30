//! Passo 1 da Importação de Extrato (design de 23/12/2026): os bancos numa lista na vertical, com busca, filtro
//! "Falta resolver" e a situação de cada um; ao lado, o banco escolhido com os arquivos e os totais. Lado a lado, os
//! bancos passavam da borda da janela.
//!
//! A situação dos outros bancos vem de uma leitura em segundo plano ([`Conferencia`]), que só lê: não escreve no
//! registro nem grava nada. O banco escolhido usa o que a tela já leu.

use super::*;
use eframe::egui::{Rect, ScrollArea, UiBuilder};
use std::collections::hash_map::Entry;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use visual::{icone, medir};

/// O que foi lido de um banco no mês, para contar de novo quando uma conta muda no cadastro.
#[derive(Default)]
pub(in crate::importacao_extrato) struct Lido {
    pub imp: Option<Importado>,
    pub ofx: Option<Ofx>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::importacao_extrato) enum Situacao {
    Lendo,
    FaltaArquivo,
    Pendentes(usize),
    /// dias em que o OFX e o que vai para o Domínio não batem
    Dias(usize),
    Pronto,
    /// o TXT deste mês já foi gravado e nada ficou pendente depois
    Gerado,
}

impl Situacao {
    pub(super) fn falta_resolver(self) -> bool {
        !matches!(self, Situacao::Lendo | Situacao::Pronto | Situacao::Gerado)
    }

    /// (texto, ícone, tom)
    fn mostra(self) -> (String, &'static str, Tom) {
        let s = |n: usize| if n == 1 { "" } else { "s" };
        match self {
            Situacao::Lendo => ("lendo".into(), "", Tom::Neutro),
            Situacao::FaltaArquivo => ("falta arquivo".into(), "relogio", Tom::Atencao),
            Situacao::Pendentes(n) => (format!("{n} pendente{}", s(n)), "alerta", Tom::Erro),
            Situacao::Dias(n) => (
                format!("{n} dia{} com diferença", s(n)),
                "relogio",
                Tom::Atencao,
            ),
            Situacao::Pronto => ("pronto".into(), "check", Tom::Neutro),
            Situacao::Gerado => ("TXT gerado".into(), "check", Tom::Ok),
        }
    }
}

/// Lê os arquivos do banco no mês, como o `carregar` da tela, sem escrever nada.
fn ler(cfg: &Config, banco: &Banco, comp: &str) -> Lido {
    let a = achar_arquivos(cfg, banco, comp);
    Lido {
        imp: a
            .sistema
            .and_then(|p| importar_arquivo(cfg, &p, Some(banco)).ok()),
        ofx: a
            .ofx
            .and_then(|p| ler_extrato_arquivo(&p).ok())
            .filter(|o| banco.conta_ofx.is_empty() || mesma_conta(&o.conta, &banco.conta_ofx)),
    }
}

/// A situação do banco com o que foi lido: o que falta primeiro é o que aparece.
pub(in crate::importacao_extrato) fn situacao(
    cfg: &Config,
    banco: &Banco,
    lido: &Lido,
    nao_lancar: &HashSet<String>,
    comp: &str,
) -> Situacao {
    if (lido.imp.is_none() && !so_extrato(banco)) || (lido.ofx.is_none() && !banco.sem_extrato) {
        return Situacao::FaltaArquivo;
    }
    let vazio = Importado::default();
    let r = processar(
        cfg,
        banco,
        lido.imp.as_ref().unwrap_or(&vazio),
        lido.ofx.as_ref(),
        nao_lancar,
        comp,
    );
    match (r.contagem().2, r.dias_com_diferenca()) {
        (0, 0) => Situacao::Pronto,
        (0, d) => Situacao::Dias(d),
        (p, _) => Situacao::Pendentes(p),
    }
}

/// A leitura dos bancos do mês em segundo plano. Trocar de mês ou recarregar larga a anterior, que para no banco
/// em que está.
pub(super) struct Conferencia {
    rx: Receiver<(usize, Lido)>,
    parar: Arc<AtomicBool>,
}

impl Conferencia {
    fn iniciar(ctx: &egui::Context, cfg: Config, comp: String, fora: usize) -> Self {
        let (tx, rx) = channel();
        let parar = Arc::new(AtomicBool::new(false));
        let (p, ctx) = (parar.clone(), ctx.clone());
        std::thread::spawn(move || {
            for (i, b) in cfg.bancos.iter().enumerate().filter(|(i, _)| *i != fora) {
                if p.load(Ordering::Relaxed) {
                    return;
                }
                // um arquivo que derruba a leitura não pode deixar os outros bancos sem situação
                let lido =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ler(&cfg, b, &comp)))
                        .unwrap_or_default();
                if tx.send((i, lido)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { rx, parar }
    }
}

impl Drop for Conferencia {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Lista {
    busca: String,
    so_falta: bool,
    conferencia: Option<Conferencia>,
    /// o mês que a tela leu por último
    comp: String,
    /// pelo lugar do banco no cadastro
    lidos: HashMap<usize, Lido>,
    situacoes: HashMap<usize, Situacao>,
    /// a escolhida muda pelas setas: a lista rola até ela
    mostrar: bool,
}

impl Lista {
    /// Outro mês ou Recarregar: ler tudo de novo.
    pub(super) fn esquecer(&mut self) {
        self.conferencia = None;
        self.lidos.clear();
        self.situacoes.clear();
    }

    fn situacao(&self, i: usize) -> Situacao {
        self.situacoes.get(&i).copied().unwrap_or(Situacao::Lendo)
    }
}

/// Os bancos que a lista mostra: os que têm a busca no nome ou na conta e, com `so_falta`, só os que faltam resolver
/// (e o escolhido, para ele não sumir de baixo do clique).
pub(super) fn filtrar(
    bancos: &[Banco],
    busca: &str,
    falta: impl Fn(usize) -> bool,
    so_falta: bool,
    escolhido: usize,
) -> Vec<usize> {
    let busca = norm(busca);
    bancos
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            let texto = norm(&format!("{} {} {}", b.banco, b.contabil, b.conta_ofx));
            (busca.is_empty() || texto.contains(&busca))
                && (!so_falta || falta(*i) || *i == escolhido)
        })
        .map(|(i, _)| i)
        .collect()
}

impl ImportacaoExtrato {
    /// Começa a leitura dos outros bancos (uma vez por mês aberto) e recebe o que ela já leu.
    pub(super) fn conferir_bancos(&mut self, ctx: &egui::Context) {
        let Some(cfg) = &self.cfg else { return };
        if !self.comp_ok() || cfg.bancos.len() < 2 {
            return;
        }
        if self.lista.conferencia.is_none() {
            self.lista.conferencia = Some(Conferencia::iniciar(
                ctx,
                cfg.clone(),
                self.comp.trim().to_string(),
                self.banco,
            ));
        }
        let novos: Vec<_> = self
            .lista
            .conferencia
            .iter()
            .flat_map(|c| c.rx.try_iter())
            .collect();
        for (i, lido) in novos {
            // o banco aberto na tela enquanto isso vale mais (pode ter arquivo escolhido à mão)
            if let Entry::Vacant(v) = self.lista.lidos.entry(i) {
                v.insert(lido);
                self.contar(i);
            }
        }
    }

    /// Guarda o que a tela leu do banco escolhido.
    pub(super) fn guardar_lido(&mut self) {
        self.lista.comp = self.comp.trim().to_string();
        let lido = Lido {
            imp: self.imp.clone(),
            ofx: self.ofx.clone(),
        };
        self.lista.lidos.insert(self.banco, lido);
        self.contar(self.banco);
    }

    fn contar(&mut self, i: usize) {
        let Some(cfg) = &self.cfg else { return };
        let comp = self.comp.trim();
        let (Some(b), Some(l)) = (cfg.bancos.get(i), self.lista.lidos.get(&i)) else {
            return;
        };
        let fora = decisoes(&self.hist, &cfg.empresa, comp, &b.id);
        let mut s = situacao(cfg, b, l, &fora, comp);
        let gerado = &self.hist[&cfg.empresa][comp][&b.id]["gerado_em"];
        if gerado.is_string() && !matches!(s, Situacao::Pendentes(_)) {
            s = Situacao::Gerado;
        }
        self.lista.situacoes.insert(i, s);
    }

    /// Uma conta gravada pode valer para todos os bancos: conta de novo os que já foram lidos.
    pub(super) fn contar_todos(&mut self) {
        let lidos: Vec<usize> = self.lista.lidos.keys().copied().collect();
        for i in lidos {
            self.contar(i);
        }
    }

    fn escolher_banco(&mut self, i: usize) {
        if i != self.banco {
            self.banco = i;
            self.trocou_banco();
        }
    }

    /// O passo 1 inteiro: a lista à esquerda e o banco à direita; na janela estreita, um embaixo do outro.
    pub(super) fn passo_arquivos(&mut self, ui: &mut Ui) {
        let livre = ui.available_size();
        const VAO: f32 = 16.0;
        if self.cfg.as_ref().is_none_or(|c| c.bancos.len() < 2) {
            self.banco_ui(ui, livre.y);
        } else if livre.x >= 760.0 {
            let w = (livre.x * 0.36).clamp(280.0, 380.0);
            let r = Rect::from_min_size(ui.cursor().min, livre);
            let esq = Rect::from_min_size(r.min, vec2(w, r.height()));
            let dir = Rect::from_min_max(egui::pos2(esq.right() + VAO, r.top()), r.max);
            ui.scope_builder(UiBuilder::new().max_rect(esq), |ui| {
                self.lista_ui(ui, livre.y)
            });
            ui.scope_builder(UiBuilder::new().max_rect(dir), |ui| {
                // na janela baixa, o registro continua alcançável
                ScrollArea::vertical()
                    .id_salt("banco escolhido")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.banco_ui(ui, livre.y));
            });
        } else {
            ScrollArea::vertical()
                .id_salt("passo arquivos")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.lista_ui(ui, 330.0);
                    ui.add_space(VAO);
                    self.banco_ui(ui, 520.0);
                });
        }
    }

    fn lista_ui(&mut self, ui: &mut Ui, altura: f32) {
        let Some(cfg) = self.cfg.clone() else { return };
        let falta = (0..cfg.bancos.len())
            .filter(|i| self.lista.situacao(*i).falta_resolver())
            .count();
        let mut novo = None;
        cartao(ui, |ui| {
            ui.set_width(ui.available_width());
            let topo = ui.cursor().top();
            let w = ui.available_width();
            ui.add(
                egui::TextEdit::singleline(&mut self.lista.busca)
                    .hint_text("Buscar banco ou conta")
                    .font(fonte("corpo"))
                    .desired_width(w)
                    .min_size(vec2(w, 36.0))
                    .align(egui::Align2::LEFT_CENTER)
                    .margin(Margin::symmetric(10, 5)),
            );
            ui.add_space(10.0);
            abas(
                ui,
                &[
                    (false, format!("Todos {}", cfg.bancos.len())),
                    (true, format!("Falta resolver {falta}")),
                ],
                &mut self.lista.so_falta,
            );
            ui.add_space(8.0);
            let vistos = filtrar(
                &cfg.bancos,
                &self.lista.busca,
                |i| self.lista.situacao(i).falta_resolver(),
                self.lista.so_falta,
                self.banco,
            );
            if vistos.is_empty() {
                nota(ui, "Nenhum banco com esse nome ou conta.");
            }
            // 36 = as margens do cartão, em cima e embaixo
            let alto = (altura - 36.0 - (ui.cursor().top() - topo)).max(120.0);
            ScrollArea::vertical()
                .id_salt("lista de bancos")
                .max_height(alto)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for i in vistos {
                        let b = &cfg.bancos[i];
                        let sel = i == self.banco;
                        let r = linha_banco(ui, b, self.lista.situacao(i), sel);
                        if sel && std::mem::take(&mut self.lista.mostrar) {
                            r.scroll_to_me(None);
                        }
                        if r.clicked() {
                            novo = Some(i);
                        }
                    }
                });
        });
        if let Some(i) = novo {
            self.escolher_banco(i);
        }
    }

    /// O banco escolhido: competência, arquivos, totais e o registro, na altura que tem.
    fn banco_ui(&mut self, ui: &mut Ui, altura: f32) {
        let topo = ui.cursor().top();
        let n = self.cfg.as_ref().map_or(0, |c| c.bancos.len());
        let mut ir = None;
        entrada(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 330.0).max(140.0));
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if let Some(b) = self.banco_atual() {
                        let nome = RichText::new(&b.banco).font(fonte("secao"));
                        ui.add(egui::Label::new(nome.color(tema().tinta)).truncate())
                            .on_hover_text(&b.banco);
                        nota(ui, &detalhe(&b));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if n > 1 {
                        if ui
                            .add(Botao::new("›"))
                            .on_hover_text("Próximo banco")
                            .clicked()
                        {
                            ir = Some((self.banco + 1) % n);
                        }
                        if ui
                            .add(Botao::new("‹"))
                            .on_hover_text("Banco anterior")
                            .clicked()
                        {
                            ir = Some((self.banco + n - 1) % n);
                        }
                        rotulo(ui, &format!("{} de {n}", self.banco + 1));
                    }
                    let r = campo(ui, &mut self.comp, 84.0, false)
                        .on_hover_text("Competência (MM/AAAA)");
                    if r.lost_focus() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        self.trocou_mes();
                    }
                    rotulo(ui, "Mês");
                });
            });
            if self.banco_atual().is_some() {
                divisor(ui);
                self.arquivos(ui);
            }
            let resumo = self.resumo();
            if !resumo.is_empty() {
                divisor(ui);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (t, tom) in &resumo {
                        selo_tom(ui, t, *tom);
                    }
                });
            }
        });
        ui.add_space(12.0);
        let alto = (altura - (ui.cursor().top() - topo) - 95.0).max(90.0);
        secao(
            ui,
            "Registro",
            "",
            |_| {},
            |ui| registro_quebrado(ui, "registro da importação", &self.registro, alto),
        );
        if let Some(i) = ir {
            self.lista.mostrar = true;
            self.escolher_banco(i);
        }
    }

    /// O campo do mês perdeu o foco: lê de novo só se o mês mudou.
    fn trocou_mes(&mut self) {
        if self.comp.trim() == self.lista.comp {
            return;
        }
        // também o mês inválido, que não chega a ler: voltar ao certo tem de ler de novo
        self.lista.comp = self.comp.trim().to_string();
        self.escolhido_sistema = None;
        self.escolhido_ofx = None;
        self.lista.esquecer();
        self.carregar();
    }
}

/// "conta 101 · data de lançamento".
fn detalhe(b: &Banco) -> String {
    let conta = if b.contabil.is_empty() {
        "sem conta contábil".to_string()
    } else {
        format!("conta {}", b.contabil)
    };
    let data = if b.desconto {
        "desconto de duplicatas"
    } else if b.vendas.is_some() {
        "planilha de vendas"
    } else if b.profrotas {
        "planilhas do ProFrotas"
    } else if b.compensacao {
        "data de compensação"
    } else if b.dt_lanc {
        "data da coluna DtLanc"
    } else {
        "data de lançamento"
    };
    let falta = if b.conta_ofx.is_empty() && !b.sem_extrato {
        " · falta a conta do OFX"
    } else {
        ""
    };
    format!("{conta} · {data}{falta}")
}

fn linha_banco(ui: &mut Ui, b: &Banco, s: Situacao, sel: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (texto, ic, tom) = s.mostra();
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            sel,
            format!("{} {texto}", b.banco),
        )
    });
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    if sel || resp.hovered() {
        p.rect_filled(r, 10.0, if sel { tema().marcado } else { tema().sobre });
    }
    if resp.has_focus() {
        p.rect_stroke(
            r,
            10.0,
            Stroke::new(1.5, tema().acento),
            egui::StrokeKind::Inside,
        );
    }
    let cor = tom.cores().1;
    let mut fim = r.right() - 10.0;
    if !ic.is_empty() {
        icone(p, ic, egui::pos2(fim - 16.0, r.top() + 9.0), 16.0, cor);
        fim -= 22.0;
    }
    if !texto.is_empty() {
        let w = medir(ui, &texto, fonte("legenda"), f32::INFINITY).x;
        p.text(
            egui::pos2(fim, r.top() + 17.0),
            egui::Align2::RIGHT_CENTER,
            &texto,
            fonte("legenda"),
            cor,
        );
        fim -= w + 8.0;
    }
    let mut linha = |texto: String, y: f32, f: &str, cor: Color32, ate: f32| {
        let w = (ate - r.left() - 10.0).max(20.0);
        let area = Rect::from_min_size(egui::pos2(r.left() + 10.0, y), vec2(w, 18.0));
        let l = egui::Label::new(RichText::new(texto).font(fonte(f)).color(cor))
            .truncate()
            .selectable(false)
            .sense(Sense::hover());
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| ui.add(l));
    };
    linha(b.banco.clone(), r.top() + 7.0, "corpo_m", tema().tinta, fim);
    linha(
        detalhe(b),
        r.top() + 26.0,
        "legenda",
        tema().apagado,
        r.right() - 10.0,
    );
    resp
}

#[cfg(test)]
mod testes {
    use super::*;

    fn banco(nome: &str, conta: &str) -> Banco {
        Banco {
            id: nome.to_lowercase(),
            banco: nome.into(),
            conta_ofx: String::new(),
            contabil: conta.into(),
            sistema: String::new(),
            nome_txt: nome.into(),
            compensacao: false,
            dt_lanc: false,
            ofx_nome: false,
            filial: String::new(),
            stone: false,
            sem_extrato: false,
            vendas: None,
            vendas_taxa: false,
            vendas_codigo: String::new(),
            vendas_banco: String::new(),
            profrotas: false,
            pasta_planilhas: String::new(),
            contas: Vec::new(),
            proprio: None,
            desconto: false,
        }
    }

    #[test]
    fn busca_por_nome_sem_acento_e_por_conta() {
        let b = [
            banco("SICOOB", "101"),
            banco("ITAÚ", "106"),
            banco("CAIXA", "210"),
        ];
        let acha = |t: &str| filtrar(&b, t, |_| false, false, 0);
        assert_eq!(acha(""), [0, 1, 2]);
        assert_eq!(acha("itau"), [1]);
        assert_eq!(acha("10"), [0, 1, 2]);
        assert_eq!(acha("106"), [1]);
        assert!(acha("bradesco").is_empty());
    }

    #[test]
    fn falta_resolver_mantem_o_escolhido() {
        let b = [
            banco("SICOOB", "1"),
            banco("ITAÚ", "2"),
            banco("CAIXA", "3"),
        ];
        assert_eq!(filtrar(&b, "", |i| i == 2, true, 0), [0, 2]);
        assert!(!Situacao::Lendo.falta_resolver());
        assert!(!Situacao::Pronto.falta_resolver());
        assert!(Situacao::Dias(1).falta_resolver());
    }
}
