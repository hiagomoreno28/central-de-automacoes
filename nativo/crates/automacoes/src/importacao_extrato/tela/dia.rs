//! Aba Dias e a conciliação de um dia (pedido do escritório, 23/12/2026): duplo clique num dia abre só os
//! lançamentos dele, o valor do banco ao lado do que vai para o Domínio, com o que resolve a diferença ali mesmo:
//! tirar do TXT, mudar a conta (a regra do cadastro, como nas outras abas) ou escrever uma observação.
//!
//! A observação fica no histórico da automação e é só um texto: o dia continua contando como diferença.

use super::*;
use eframe::egui::{pos2, Align2, Label, Rect, ScrollArea, TextEdit, UiBuilder};

/// O dia aberto na aba Dias.
#[derive(Default)]
pub(super) struct Aberto {
    pub data: NaiveDate,
    /// chave do lançamento escolhido ([`ItemDia::id`])
    sel: String,
    /// o que acabou de ser tirado ou colocado de volta: (id, texto), para o Desfazer
    feito: Option<(String, String)>,
}

/// Uma linha do dia: o lançamento do banco e o que vai para o Domínio, juntos quando são o mesmo.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::importacao_extrato) struct ItemDia {
    /// o id do lançamento; se só o OFX tem a linha, "O:<FITID>"
    pub id: String,
    /// "O:<FITID>" da linha do OFX, quando tem
    pub id_ofx: Option<String>,
    pub lanc: Option<usize>,
    pub ofx: Option<usize>,
    pub banco: Option<f64>,
    pub dominio: Option<f64>,
    /// o valor do que ficou fora do TXT e da conferência
    pub fora: Option<f64>,
    pub aviso: String,
    /// é daqui que pode vir a diferença do dia
    pub difere: bool,
}

/// Os lançamentos do dia. A soma de `banco` e a de `dominio` são as colunas da aba Dias.
pub(in crate::importacao_extrato) fn itens_do_dia(
    r: &Resultado,
    o: &Ofx,
    dia: NaiveDate,
) -> Vec<ItemDia> {
    let curta = |d: NaiveDate| d.format("%d/%m").to_string();
    let mut v = Vec::new();
    for (j, x) in o.linhas.iter().enumerate().filter(|(_, x)| x.data == dia) {
        let (lanc, aviso, difere) = match r.ofx[j] {
            ConcOfx::Igual(i) => (Some(i), String::new(), false),
            ConcOfx::OutraData(i) => (
                None,
                format!(
                    "Só no banco. O sistema tem o mesmo valor em {}.",
                    r.lancs[i].data.map(curta).unwrap_or_default()
                ),
                true,
            ),
            ConcOfx::Agrupado => (None, "Bate com a soma do dia no sistema.".into(), false),
            ConcOfx::Gerado(i) if r.lancs[i].conferido() => (
                Some(i),
                if r.lancs[i].pendente() {
                    "Só no banco. Entra no TXT pelo OFX, mas falta a conta."
                } else {
                    "Só no banco. Entra no TXT pelo OFX."
                }
                .into(),
                false,
            ),
            ConcOfx::Gerado(i) => (Some(i), fora_por(&r.lancs[i]), true),
            ConcOfx::ForaDoMes => (
                None,
                "Fora do mês da competência: não entra no TXT.".into(),
                true,
            ),
        };
        let l = lanc.map(|i| &r.lancs[i]);
        let id_ofx = format!("O:{}", x.fitid);
        v.push(ItemDia {
            id: l.map_or_else(|| id_ofx.clone(), |l| l.id.clone()),
            id_ofx: Some(id_ofx),
            lanc,
            ofx: Some(j),
            banco: Some(x.valor),
            dominio: l.filter(|l| l.conferido()).map(Lanc::valor),
            fora: l.filter(|l| !l.conferido()).map(Lanc::valor),
            aviso,
            difere,
        });
    }
    for (i, l) in r.lancs.iter().enumerate() {
        // os do OFX e os que casaram no mesmo dia já estão na linha do banco
        if l.data != Some(dia)
            || matches!(l.origem, Origem::Ofx(_))
            || matches!(l.conc, Conc::Igual(_))
        {
            continue;
        }
        let (aviso, difere) = match l.conc {
            Conc::OutraData(j) => (
                format!(
                    "Só no sistema. O banco tem o mesmo valor em {}.",
                    curta(o.linhas[j].data)
                ),
                true,
            ),
            Conc::Agrupado => ("Bate com a soma do dia no banco.".into(), false),
            Conc::Fora => (fora_por(l), true),
            _ => {
                let repetido = r.lancs.iter().enumerate().any(|(k, x)| {
                    k != i
                        && x.conferido()
                        && x.data == l.data
                        && x.valor() == l.valor()
                        && x.historico == l.historico
                        && x.nome == l.nome
                });
                (
                    if repetido {
                        "Só no sistema. Parece repetido: há outro igual no mesmo dia."
                    } else {
                        "Só no sistema."
                    }
                    .into(),
                    true,
                )
            }
        };
        v.push(ItemDia {
            id: l.id.clone(),
            id_ofx: None,
            lanc: Some(i),
            ofx: None,
            banco: None,
            dominio: l.conferido().then(|| l.valor()),
            fora: (!l.conferido()).then(|| l.valor()),
            aviso,
            difere,
        });
    }
    v
}

fn fora_por(l: &Lanc) -> String {
    if l.nao_lancar {
        "Tirado do TXT.".into()
    } else {
        format!("Conta {}: fora do TXT e da conferência.", l.situacao)
    }
}

/// O próximo dia com diferença (ou o anterior), dando a volta no mês.
pub(super) fn vizinho(dias: &[Dia], de: NaiveDate, adiante: bool) -> Option<NaiveDate> {
    let com: Vec<NaiveDate> = dias
        .iter()
        .filter(|d| tem_diferenca(d) && d.data != de)
        .map(|d| d.data)
        .collect();
    if adiante {
        com.iter().find(|d| **d > de).or(com.first()).copied()
    } else {
        com.iter().rev().find(|d| **d < de).or(com.last()).copied()
    }
}

fn tem_diferenca(d: &Dia) -> bool {
    d.diferenca().abs() > 0.004
}

impl ImportacaoExtrato {
    /// A chave em que a observação do item está (ou vai ficar): a do lançamento; se ele só casou com o banco
    /// depois de escrita, continua na da linha do OFX.
    fn chave_obs(&self, it: &ItemDia) -> String {
        match &it.id_ofx {
            Some(o) if !self.obs.contains_key(&it.id) && self.obs.contains_key(o) => o.clone(),
            _ => it.id.clone(),
        }
    }

    /// A primeira observação de cada dia.
    fn obs_por_dia(&self) -> HashMap<NaiveDate, &str> {
        let mut m = HashMap::new();
        let (Some(r), Some(o), false) = (&self.res, &self.ofx, self.obs.is_empty()) else {
            return m;
        };
        let ofx = o.linhas.iter().map(|x| (x.data, format!("O:{}", x.fitid)));
        let lancs = r.lancs.iter().filter_map(|l| Some((l.data?, l.id.clone())));
        for (d, id) in ofx.chain(lancs) {
            if let Some(t) = self.obs.get(&id).filter(|t| !t.trim().is_empty()) {
                m.entry(d).or_insert(t.as_str());
            }
        }
        m
    }

    /// Grava as observações quando a pessoa sai do campo.
    pub(super) fn gravar_obs(&mut self, ctx: &egui::Context) {
        let foco = self
            .dia
            .as_ref()
            .is_some_and(|d| ctx.memory(|m| m.has_focus(id_obs(&d.sel))));
        if self.obs_mudou && !foco {
            self.gravar_obs_ja();
        }
    }

    pub(super) fn gravar_obs_ja(&mut self) {
        if !std::mem::take(&mut self.obs_mudou) {
            return;
        }
        let obs = self.obs.clone();
        self.mudar_historico(|h, e, c, b| guardar_observacoes(h, e, c, b, &obs));
    }

    pub(super) fn abrir_dia(&mut self, data: NaiveDate) {
        self.editando = None;
        self.marcada = None;
        let mut a = Aberto {
            data,
            ..Default::default()
        };
        if let (Some(r), Some(o)) = (&self.res, &self.ofx) {
            let itens = itens_do_dia(r, o, data);
            a.sel = itens
                .iter()
                .find(|i| i.difere)
                .or(itens.first())
                .map(|i| i.id.clone())
                .unwrap_or_default();
        }
        self.dia = Some(a);
    }

    fn fechar_dia(&mut self) {
        self.dia = None;
        self.editando = None;
        self.marcada = None;
    }

    pub(super) fn dias(&mut self, ui: &mut Ui) {
        if self.ofx.is_none() {
            aviso(ui, "Sem OFX.", Tom::Atencao);
            return;
        }
        let Some(r) = self.res.clone() else { return };
        match self.dia.as_ref().map(|d| d.data) {
            None => self.lista_dias(ui, &r),
            Some(data) => self.dia_aberto(ui, &r, data),
        }
    }

    fn lista_dias(&mut self, ui: &mut Ui, r: &Resultado) {
        let mut dias: Vec<&Dia> = r
            .dias
            .iter()
            .filter(|d| !self.so_diferenca || tem_diferenca(d))
            .collect();
        ordenar_dias(&mut dias, self.ordem_dias);
        let mut abrir = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if abas(
                ui,
                &[
                    (false, format!("Todos os dias {}", r.dias.len())),
                    (true, format!("Com diferença {}", r.dias_com_diferenca())),
                ],
                &mut self.so_diferenca,
            ) {
                self.marcada = None;
            }
            match self.marcada.and_then(|k| dias.get(k)) {
                Some(d) => {
                    let t = format!("Abrir {}", d.data.format("%d/%m"));
                    if ui.add(Botao::new(&t)).clicked() {
                        abrir = Some(d.data);
                    }
                }
                None => nota(ui, "Dê dois cliques no dia para abrir a conciliação dele."),
            }
        });
        ui.add_space(6.0);
        let obs = self.obs_por_dia();
        let linhas: Vec<(Color32, [String; 6])> = dias
            .iter()
            .map(|d| {
                let dif = tem_diferenca(d);
                (
                    if dif {
                        tema().vermelho_tinta
                    } else {
                        tema().tinta
                    },
                    [
                        data_br(d.data),
                        dinheiro(d.ofx),
                        dinheiro(d.sistema),
                        dinheiro(d.diferenca()),
                        String::new(),
                        match obs.get(&d.data) {
                            Some(t) => format!("Obs.: {t}"),
                            None if dif => "Banco e sistema não batem".into(),
                            None => "Confere".into(),
                        },
                    ],
                )
            })
            .collect();
        let vis: Vec<(Color32, bool, &[String])> = linhas
            .iter()
            .map(|(c, l)| (*c, false, l.as_slice()))
            .collect();
        let id = self.id_tabela("dias da importação");
        let ordem = self.ordem_dias;
        let clique = tabela_ordenavel(
            ui,
            &id,
            &[
                ("Data", 100.0, false),
                ("OFX do banco", 130.0, true),
                ("Vai para o Domínio", 150.0, true),
                ("Diferença", 120.0, true),
                ("", 12.0, false),
                ("Situação", 340.0, false),
            ],
            &vis,
            self.marcada,
            (ui.available_height() - 95.0).max(80.0),
            &[0, 1, 2, 3],
            &mut self.ordem_dias,
        );
        if ordem != self.ordem_dias {
            self.marcada = None;
        }
        if let Some((k, duplo)) = clique {
            self.marcada = Some(k);
            if duplo {
                abrir = Some(dias[k].data);
            }
        }
        ui.add_space(4.0);
        nota(ui, "Vai para o Domínio = o sistema mais o que só o OFX tem. Data trocada entre o sistema e o banco aparece nos dois dias. Clique no título da coluna para ordenar.");
        if let Some(d) = abrir {
            self.abrir_dia(d);
        }
    }

    /// Os dias à esquerda (some na janela estreita: as setas levam aos outros) e o dia aberto à direita.
    fn dia_aberto(&mut self, ui: &mut Ui, r: &Resultado, data: NaiveDate) {
        let livre = ui.available_size();
        let area = Rect::from_min_size(ui.cursor().min, livre);
        let mut abrir = None;
        let mut dir = area;
        if livre.x >= 760.0 {
            let esq = Rect::from_min_size(area.min, vec2(212.0, livre.y));
            dir.min.x = esq.right() + 16.0;
            ui.scope_builder(UiBuilder::new().max_rect(esq), |ui| {
                cartao(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ScrollArea::vertical()
                        .id_salt("dias ao lado")
                        .max_height((livre.y - 36.0).max(120.0))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for d in &r.dias {
                                let aberto = d.data == data;
                                if self.so_diferenca && !tem_diferenca(d) && !aberto {
                                    continue;
                                }
                                if linha_dia(ui, d, aberto).clicked() {
                                    abrir = Some(d.data);
                                }
                            }
                        });
                });
            });
        }
        ui.scope_builder(UiBuilder::new().max_rect(dir), |ui| {
            ScrollArea::vertical()
                .id_salt(("dia aberto", data))
                .auto_shrink([false, false])
                .show(ui, |ui| self.dia_ui(ui, r, data, &mut abrir));
        });
        if let Some(d) = abrir {
            self.abrir_dia(d);
        }
    }

    fn dia_ui(
        &mut self,
        ui: &mut Ui,
        r: &Resultado,
        data: NaiveDate,
        abrir: &mut Option<NaiveDate>,
    ) {
        let Some(o) = self.ofx.clone() else { return };
        let itens = itens_do_dia(r, &o, data);
        let total = r
            .dias
            .iter()
            .find(|d| d.data == data)
            .cloned()
            .unwrap_or(Dia {
                data,
                ofx: 0.0,
                sistema: 0.0,
            });
        let (mut fechar, mut novo, mut trocar) = (false, None, None);
        let sel = self.dia.as_ref().map(|d| d.sel.clone()).unwrap_or_default();
        cartao(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Conciliação de {}", data.format("%d/%m")))
                        .font(fonte("secao"))
                        .color(tema().tinta),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let todos = ui.add(Botao::new("Todos os dias"));
                    fechar = visual::dica(todos, "Voltar para a lista", Some("Esc")).clicked()
                        || visual::tecla(ui.ctx(), Key::Escape);
                    for (t, dica, atalho, tecla, adiante) in [
                        ("›", "Próximo dia com diferença", "→", Key::ArrowRight, true),
                        (
                            "‹",
                            "Dia anterior com diferença",
                            "←",
                            Key::ArrowLeft,
                            false,
                        ),
                    ] {
                        let para = vizinho(&r.dias, data, adiante);
                        let b = ui.add(Botao::new(t).ativo(para.is_some()));
                        let clicou = visual::dica(b, dica, Some(atalho)).clicked();
                        if para.is_some() && (clicou || visual::tecla(ui.ctx(), tecla)) {
                            *abrir = para;
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(28.0, 8.0);
                let cor = if tem_diferenca(&total) {
                    tema().vermelho_tinta
                } else {
                    tema().tinta
                };
                for (t, v, cor) in [
                    ("OFX do banco", total.ofx, tema().tinta),
                    ("Vai para o Domínio", total.sistema, tema().tinta),
                    ("Diferença", total.diferenca(), cor),
                ] {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        rotulo(ui, t);
                        ui.label(RichText::new(dinheiro(v)).font(fonte("secao")).color(cor));
                    });
                }
            });
            if let Some((id, t)) = self.dia.as_ref().and_then(|d| d.feito.clone()) {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    rotulo(ui, &t);
                    if ui
                        .add(Botao::new("Desfazer").estilo(Estilo::Fantasma))
                        .clicked()
                    {
                        trocar = Some((id, false));
                    }
                });
            }
            divisor(ui);
            titulos(ui);
            ui.spacing_mut().item_spacing.y = 2.0;
            for it in &itens {
                let obs = self.obs.get(&self.chave_obs(it)).map_or("", |t| t.trim());
                if linha_item(ui, it, r, &o, obs, it.id == sel).clicked() {
                    novo = Some(it.id.clone());
                }
            }
        });
        let Some(it) = itens.iter().find(|i| i.id == sel).or(itens.first()) else {
            if fechar {
                self.fechar_dia();
            }
            return;
        };
        ui.add_space(12.0);
        let chave = self.chave_obs(it);
        cartao(ui, |ui| {
            ui.set_width(ui.available_width());
            let valor = it.banco.or(it.dominio).or(it.fora).unwrap_or(0.0);
            ui.add(
                Label::new(
                    RichText::new(format!("{}, {}", nome_item(it, r, &o), dinheiro(valor)))
                        .font(fonte("corpo_m"))
                        .color(tema().tinta),
                )
                .truncate(),
            );
            ui.add_space(8.0);
            let tirar = it.lanc.map(|i| r.lancs[i].nao_lancar);
            ui.horizontal(|ui| {
                ui.set_min_height(34.0);
                let w = if tirar.is_some() { 200.0 } else { 0.0 };
                rotulo(ui, "Observação");
                let mut t = self.obs.get(&chave).cloned().unwrap_or_default();
                let resp = ui.add(
                    TextEdit::singleline(&mut t)
                        .id(id_obs(&sel))
                        .hint_text("Ex.: o banco debitou no dia seguinte")
                        .font(fonte("corpo"))
                        .desired_width((ui.available_width() - w - 20.0).max(120.0))
                        .min_size(vec2(120.0, 34.0))
                        .align(Align2::LEFT_CENTER)
                        .margin(Margin::symmetric(10, 5)),
                );
                if resp.changed() {
                    if t.trim().is_empty() {
                        self.obs.remove(&chave);
                    } else {
                        self.obs.insert(chave.clone(), t);
                    }
                    self.obs_mudou = true;
                }
                if let Some(fora) = tirar {
                    let t = if fora {
                        "Colocar de volta no TXT"
                    } else {
                        "Tirar do TXT"
                    };
                    let dica = "Só este TXT muda: no sistema de origem o lançamento continua.";
                    if ui.add(Botao::new(t)).on_hover_text(dica).clicked() {
                        trocar = Some((it.id.clone(), true));
                    }
                }
            });
        });
        // a conta do escolhido: o mesmo painel das outras abas
        match it.lanc {
            Some(i) if !r.lancs[i].nao_lancar => {
                let ed = editando_de(self.cfg.as_ref(), &r.lancs[i]);
                self.marcar(0, ed);
                self.editor(ui);
            }
            _ => self.editando = None,
        }
        if let Some(id) = novo {
            if let Some(d) = &mut self.dia {
                d.sel = id;
            }
        }
        if let Some((id, com_aviso)) = trocar {
            let volta = self.nao_lancar.contains(&id);
            self.alternar_nao_lancar(&id);
            if let Some(d) = &mut self.dia {
                d.feito = com_aviso.then(|| {
                    let t = if volta {
                        "De volta no TXT."
                    } else {
                        "Tirado do TXT."
                    };
                    (id.clone(), t.to_string())
                });
                d.sel = id;
            }
        }
        if fechar {
            self.fechar_dia();
        }
    }
}

fn id_obs(sel: &str) -> egui::Id {
    egui::Id::unique(("observação do dia", sel))
}

fn nome_item(it: &ItemDia, r: &Resultado, o: &Ofx) -> String {
    match (it.lanc.map(|i| &r.lancs[i]), it.ofx) {
        (Some(l), _) if !l.nome.is_empty() => format!("{} · {}", l.nome, l.historico),
        (_, Some(j)) => o.linhas[j].memo.clone(),
        (Some(l), None) if l.texto.is_empty() => l.historico.clone(),
        (Some(l), None) => l.texto.clone(),
        (None, None) => String::new(),
    }
}

/// Largura das colunas de valor do dia.
const VALOR: f32 = 112.0;

fn titulos(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let (p, f, cor) = (ui.painter(), fonte("legenda_m"), tema().apagado);
    let y = r.center().y;
    p.text(
        pos2(r.left() + 10.0, y),
        Align2::LEFT_CENTER,
        "Lançamento",
        f.clone(),
        cor,
    );
    let fim = r.right() - 10.0;
    p.text(
        pos2(fim - VALOR, y),
        Align2::RIGHT_CENTER,
        "Banco",
        f.clone(),
        cor,
    );
    p.text(pos2(fim, y), Align2::RIGHT_CENTER, "Domínio", f, cor);
}

/// Linha clicável: o fundo de escolhida e sob o mouse, e o foco do teclado.
fn fundo(ui: &mut Ui, altura: f32, sel: bool, texto: &str) -> (Rect, egui::Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), altura), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, sel, texto));
    if sel || resp.hovered() {
        let cor = if sel { tema().marcado } else { tema().sobre };
        ui.painter().rect_filled(r, 10.0, cor);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            r,
            10.0,
            Stroke::new(1.5, tema().acento),
            egui::StrokeKind::Inside,
        );
    }
    (r, resp)
}

fn linha_dia(ui: &mut Ui, d: &Dia, sel: bool) -> egui::Response {
    let (dia, dif) = (d.data.format("%d/%m").to_string(), dinheiro(d.diferenca()));
    let (r, resp) = fundo(ui, 34.0, sel, &format!("{dia}, diferença {dif}"));
    let p = ui.painter();
    p.text(
        pos2(r.left() + 10.0, r.center().y),
        Align2::LEFT_CENTER,
        dia,
        fonte("corpo"),
        tema().tinta,
    );
    let cor = if tem_diferenca(d) {
        tema().vermelho_tinta
    } else {
        tema().apagado
    };
    p.text(
        pos2(r.right() - 10.0, r.center().y),
        Align2::RIGHT_CENTER,
        dif,
        fonte("corpo"),
        cor,
    );
    resp
}

fn linha_item(
    ui: &mut Ui,
    it: &ItemDia,
    r: &Resultado,
    o: &Ofx,
    obs: &str,
    sel: bool,
) -> egui::Response {
    let nome = nome_item(it, r, o);
    let conta = match it.lanc.map(|i| r.lancs[i].conta.as_str()) {
        Some("") => "Sem conta".to_string(),
        Some(c) => format!("Conta {c}"),
        None => String::new(),
    };
    let apagado = tema().apagado;
    let mut linhas = vec![(nome.clone(), "corpo_m", tema().tinta)];
    if it.fora.is_some() {
        linhas[0].2 = apagado;
    }
    if !conta.is_empty() {
        linhas.push((conta, "legenda", apagado));
    }
    if !it.aviso.is_empty() {
        let cor = if it.difere {
            tema().ambar_tinta
        } else {
            apagado
        };
        linhas.push((it.aviso.clone(), "legenda", cor));
    }
    if !obs.is_empty() {
        linhas.push((format!("Obs.: {obs}"), "legenda", apagado));
    }
    let (area, resp) = fundo(ui, 14.0 + 18.0 * linhas.len() as f32, sel, &nome);
    if !ui.is_rect_visible(area) {
        return resp;
    }
    let fim = area.right() - 10.0;
    let y = area.top() + 16.0;
    let valor = |x: f32, v: Option<f64>, cor: Color32| {
        let (t, cor) = v.map_or(("não tem".into(), apagado), |v| (dinheiro(v), cor));
        ui.painter()
            .text(pos2(x, y), Align2::RIGHT_CENTER, t, fonte("corpo"), cor)
    };
    valor(fim - VALOR, it.banco, tema().tinta);
    match it.fora {
        Some(v) => {
            let t = valor(fim, Some(v), apagado);
            ui.painter()
                .hline(t.x_range(), t.center().y, Stroke::new(1.0, apagado));
        }
        None => {
            valor(fim, it.dominio, tema().tinta);
        }
    }
    let w = (area.width() - 2.0 * VALOR - 20.0).max(60.0);
    for (k, (t, f, cor)) in linhas.into_iter().enumerate() {
        let canto = pos2(area.left() + 10.0, area.top() + 7.0 + 18.0 * k as f32);
        let l = Label::new(RichText::new(t).font(fonte(f)).color(cor))
            .truncate()
            .selectable(false)
            .sense(Sense::hover());
        let ret = Rect::from_min_size(canto, vec2(w, 18.0));
        ui.scope_builder(UiBuilder::new().max_rect(ret), |ui| ui.add(l));
    }
    resp
}

#[cfg(test)]
mod testes {
    use super::*;

    fn dia(d: u32, dif: f64) -> Dia {
        Dia {
            data: NaiveDate::from_ymd_opt(2026, 9, d).unwrap(),
            ofx: 0.0,
            sistema: dif,
        }
    }

    #[test]
    fn setas_pulam_para_os_dias_com_diferenca() {
        let v = [dia(1, 5.0), dia(2, 0.0), dia(3, -1.0), dia(4, 0.0)];
        let d = |n: u32| NaiveDate::from_ymd_opt(2026, 9, n).unwrap();
        assert_eq!(vizinho(&v, d(1), true), Some(d(3)));
        assert_eq!(vizinho(&v, d(3), true), Some(d(1)), "dá a volta");
        assert_eq!(vizinho(&v, d(1), false), Some(d(3)));
        assert_eq!(vizinho(&v, d(4), false), Some(d(3)));
        assert_eq!(vizinho(&v[..2], d(1), true), None, "só ele tem diferença");
    }
}
