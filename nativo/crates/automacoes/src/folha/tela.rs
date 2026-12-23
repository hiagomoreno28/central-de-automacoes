//! Tela dos Relatórios da Folha, numa aba da Central nativa: à esquerda as empresas salvas (marcar as que vão
//! rodar), competência, pasta de destino, relatórios, "Simular" e os botões; à direita a receita do relatório
//! (duplo clique para editar o JSON) e o registro. "Iniciar", "Calibrar cliques" e "Testar posições" rodam em
//! segundo plano (o robô mexe no teclado e no mouse) e escrevem no registro.

use super::robo::{self, Robo};
use super::{
    carregar, carregar_empresas, gravar_json, nomes_receitas, relatorios_marcados, rodar,
    salvar_empresas, selecao_inicial, validar_inicio, CALIBRACAO, RECEITAS,
};
use crate::comum::tela::{
    campo, campo_rotulado, divisor, duas_colunas, editor_texto, modal, nota, registro, rotulo,
    secao, topo_robo,
};
use crate::Automacao;
use eframe::egui::{self, Align, Frame, Key, Layout, Margin, RichText, ScrollArea, Stroke, Ui};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;
use visual::{fonte, tema, Botao, Estilo};

/// O que a tarefa em segundo plano manda para a tela.
enum Recado {
    Log(String),
    /// terminou um alvo do "Calibrar cliques" (se o recorte ficou liso)
    Calibrado(bool),
    Erro(String),
    Fim,
}

/// Janela por cima da aba esperando resposta.
enum Pergunta {
    Aviso(String, String),
    Remover(Vec<usize>),
    Varias(String),
    /// "Calibrar cliques": o aviso do alvo `n` antes dos 5 s
    Calibrar(usize),
}

pub struct Folha {
    base: PathBuf,
    receitas: Value,
    emps: Vec<String>,
    marcadas: Vec<bool>,
    nova: String,
    comp: String,
    pasta: String,
    rels: Vec<bool>,
    simular: bool,
    /// relatório aberto no editor e o JSON dele
    atual: Option<String>,
    editor: String,
    registro: String,
    pergunta: Option<Pergunta>,
    /// tarefa em segundo plano (rodando, calibrando ou testando)
    tarefa: Option<Receiver<Recado>>,
    parar: Arc<AtomicBool>,
    /// alvo do "Calibrar cliques" em andamento
    calibrando: Option<usize>,
}

impl Folha {
    /// `base` = pasta da automação (`Folha/`: receitas, empresas, calibração); `pedida` = empresa da Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let mut pergunta = None;
        let receitas = carregar(base).unwrap_or_else(|e| {
            pergunta = Some(Pergunta::Aviso("Relatórios da Folha".into(), e));
            Value::Object(Default::default())
        });
        let (emps, marcadas) = carregar_empresas(base);
        let (sel, do_cadastro, aviso) = selecao_inicial(base, &emps, &marcadas, pedida);
        if let Some(a) = aviso {
            pergunta = Some(Pergunta::Aviso("Relatórios da Folha".into(), a));
        }
        let nomes = nomes_receitas(&receitas);
        let marcados = relatorios_marcados(&receitas, do_cadastro.as_ref());
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_default();
        Self {
            base: base.to_path_buf(),
            marcadas: (0..emps.len()).map(|i| sel.contains(&i)).collect(),
            emps,
            nova: String::new(),
            comp: chrono::Local::now().format("%m/%Y").to_string(),
            pasta: home.join("Documents").join("Folha").display().to_string(),
            rels: (0..nomes.len()).map(|i| marcados.contains(&i)).collect(),
            receitas,
            simular: true,
            atual: None,
            editor: String::new(),
            registro: String::new(),
            pergunta,
            tarefa: None,
            parar: Arc::new(AtomicBool::new(false)),
            calibrando: None,
        }
    }

    fn log(&mut self, m: &str) {
        self.registro.push_str(m);
        self.registro.push('\n');
    }

    fn avisar(&mut self, titulo: &str, texto: impl Into<String>) {
        self.pergunta = Some(Pergunta::Aviso(titulo.into(), texto.into()));
    }

    fn salvar_empresas(&mut self) {
        let marcadas: Vec<String> = self
            .emps
            .iter()
            .zip(&self.marcadas)
            .filter(|(_, m)| **m)
            .map(|(n, _)| n.clone())
            .collect();
        if let Err(e) = salvar_empresas(&self.base, &self.emps, &marcadas) {
            self.avisar("Empresas", e);
        }
    }

    fn adicionar_empresas(&mut self, nomes: &[String]) {
        let mut novas = 0;
        for n in nomes {
            let n = n.trim();
            if !n.is_empty()
                && !self
                    .emps
                    .iter()
                    .any(|e| e.to_lowercase() == n.to_lowercase())
            {
                self.emps.push(n.to_string());
                self.marcadas.push(true);
                novas += 1;
            }
        }
        self.nova.clear();
        self.salvar_empresas();
        if novas > 0 {
            self.log(&format!("{novas} empresa(s) adicionada(s)."));
        }
    }

    fn remover(&mut self, sel: &[usize]) {
        for i in sel.iter().rev() {
            self.emps.remove(*i);
            self.marcadas.remove(*i);
        }
        self.salvar_empresas();
    }

    fn editar(&mut self, nome: &str) {
        self.atual = Some(nome.to_string());
        let r = self.receitas.get(nome).cloned().unwrap_or(Value::Null);
        self.editor = nucleo::json::texto(&r).trim_end_matches('\n').to_string();
    }

    fn salvar_receita(&mut self) {
        let Some(atual) = self.atual.clone() else {
            return;
        };
        match serde_json::from_str::<Value>(&self.editor) {
            Ok(v) => {
                self.receitas[&atual] = v;
                match gravar_json(&self.base.join(RECEITAS), &self.receitas) {
                    Ok(()) => self.log(&format!("Receita '{atual}' salva.")),
                    Err(e) => self.avisar("Receita", e),
                }
            }
            Err(e) => self.avisar("JSON inválido", e.to_string()),
        }
    }

    /// Começa uma tarefa em segundo plano: `f` recebe por onde escrever no registro.
    fn em_segundo_plano(
        &mut self,
        ctx: &egui::Context,
        f: impl FnOnce(&Sender<Recado>, &dyn Fn(String)) + Send + 'static,
    ) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let (tx2, ctx2) = (tx.clone(), ctx.clone());
            let log = move |m: String| {
                let _ = tx2.send(Recado::Log(m));
                ctx2.request_repaint();
            };
            f(&tx, &log);
            let _ = tx.send(Recado::Fim);
            ctx.request_repaint();
        });
        self.tarefa = Some(rx);
    }

    fn iniciar(&mut self, ctx: &egui::Context) {
        let emps: Vec<String> = self
            .emps
            .iter()
            .zip(&self.marcadas)
            .filter(|(_, m)| **m)
            .map(|(n, _)| n.clone())
            .collect();
        let rels: Vec<String> = nomes_receitas(&self.receitas)
            .into_iter()
            .zip(&self.rels)
            .filter(|(_, m)| **m)
            .map(|(n, _)| n)
            .collect();
        if let Some((titulo, texto)) = validar_inicio(&emps, &rels, &self.comp) {
            return self.avisar(titulo, texto);
        }
        self.parar.store(false, Ordering::SeqCst);
        let (receitas, comp, pasta, sim) = (
            self.receitas.clone(),
            self.comp.clone(),
            self.pasta.clone(),
            self.simular,
        );
        let (base, parar) = (self.base.clone(), self.parar.clone());
        self.em_segundo_plano(ctx, move |tx, log| {
            if !sim {
                for s in (1..=5).rev() {
                    log(format!("Deixe o Domínio em primeiro plano… {s}"));
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
            let tx_robo = tx.clone();
            let mut robo = Robo::new(
                &base,
                Box::new(move |m| {
                    let _ = tx_robo.send(Recado::Log(m));
                }),
            );
            let comeco = Instant::now();
            rodar(
                &receitas,
                &emps,
                &rels,
                &comp,
                &pasta,
                &mut |p, a, v| if sim { Ok(()) } else { robo.passo(p, a, v) },
                &mut |m| log(m),
                &|| parar.load(Ordering::SeqCst),
                &mut || comeco.elapsed().as_secs_f64(),
            );
        });
    }

    fn calibrar_alvo(&mut self, ctx: &egui::Context, n: usize) {
        let Some((nome, _)) = robo::alvos_calibrar().get(n) else {
            return;
        };
        self.calibrando = Some(n);
        let base = self.base.clone();
        self.em_segundo_plano(ctx, move |tx, log| {
            let mut escrever = |m: String| log(m);
            match robo::calibrar_alvo(&base, nome, &mut escrever) {
                Ok(lisa) => {
                    let _ = tx.send(Recado::Calibrado(lisa));
                }
                Err(e) => {
                    let _ = tx.send(Recado::Erro(e));
                }
            }
        });
    }

    fn testar(&mut self, ctx: &egui::Context) {
        if !self.base.join(CALIBRACAO).exists() {
            return self.avisar("Testar", "Ainda não há posição gravada.");
        }
        let base = self.base.clone();
        self.em_segundo_plano(ctx, move |tx, log| {
            let mut escrever = |m: String| log(m);
            if let Err(e) = robo::testar(&base, &mut escrever) {
                let _ = tx.send(Recado::Erro(e));
            }
        });
    }

    fn receber(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.tarefa else { return };
        let mut recados = Vec::new();
        while let Ok(r) = rx.try_recv() {
            recados.push(r);
        }
        for r in recados {
            match r {
                Recado::Log(m) => self.log(&m),
                Recado::Erro(e) => {
                    self.log(&format!("✖ ERRO: {e}"));
                    self.calibrando = None;
                }
                Recado::Calibrado(lisa) => {
                    if lisa {
                        self.avisar(
                            "Calibrar",
                            "A imagem gravada ficou lisa (sem o ícone). Confira se o relatório estava aberto e calibre de novo.",
                        );
                    }
                }
                Recado::Fim => {
                    self.tarefa = None;
                    if let Some(n) = self.calibrando.take() {
                        if n + 1 < robo::alvos_calibrar().len() {
                            self.pergunta = Some(Pergunta::Calibrar(n + 1));
                        } else {
                            self.log("Calibração salva.");
                        }
                    }
                }
            }
        }
        if self.tarefa.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    fn empresas_ui(&mut self, ui: &mut Ui) {
        nota(ui, "Marque as que vão rodar.");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let r = campo(ui, &mut self.nova, 220.0, false);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.add(Botao::new("+ Adicionar")).clicked() || enter {
                let n = vec![self.nova.clone()];
                self.adicionar_empresas(&n);
            }
        });
        ui.add_space(4.0);
        let mut mudou = false;
        Frame::NONE
            .fill(tema().afundado)
            .stroke(Stroke::new(1.0, tema().linha_campo))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt("empresas da folha")
                    .max_height(180.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (n, m) in self.emps.iter().zip(self.marcadas.iter_mut()) {
                            mudou |= ui
                                .checkbox(
                                    m,
                                    RichText::new(n).font(fonte("corpo")).color(tema().tinta),
                                )
                                .changed();
                        }
                    });
            });
        if mudou {
            self.salvar_empresas();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if ui.add(Botao::new("Adicionar várias…")).clicked() {
                self.pergunta = Some(Pergunta::Varias(String::new()));
            }
            if ui.add(Botao::new("Remover")).clicked() {
                let sel: Vec<usize> = (0..self.emps.len()).filter(|i| self.marcadas[*i]).collect();
                if sel.is_empty() {
                    self.avisar("Remover", "Selecione as empresas que quer remover.");
                } else {
                    self.pergunta = Some(Pergunta::Remover(sel));
                }
            }
            for (t, sim) in [("Todas", true), ("Nenhuma", false)] {
                if ui.add(Botao::new(t).estilo(Estilo::Contorno)).clicked() {
                    self.marcadas.iter_mut().for_each(|m| *m = sim);
                    self.salvar_empresas();
                }
            }
        });
    }

    fn esquerda(&mut self, ui: &mut Ui) {
        secao(ui, "Empresas", "", |_| {}, |ui| self.empresas_ui(ui));
        ui.add_space(16.0);
        secao(
            ui,
            "Mês e relatórios",
            "",
            |_| {},
            |ui| {
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    campo(ui, &mut self.comp, 90.0, false);
                });
                ui.add_space(12.0);
                campo_rotulado(
                    ui,
                    "Pasta de destino (a do último salvamento no Domínio)",
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let largura = (ui.available_width() - 100.0).max(160.0);
                            campo(ui, &mut self.pasta, largura, false);
                            #[cfg(windows)]
                            if ui.add(Botao::new("Escolher…")).clicked() {
                                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                    self.pasta = p.display().to_string();
                                }
                            }
                        });
                    },
                );
                divisor(ui);
                rotulo(ui, "Relatórios a gerar");
                nota(ui, "Duplo clique para editar a receita.");
                ui.add_space(6.0);
                let nomes = nomes_receitas(&self.receitas);
                let mut editar = None;
                for (n, m) in nomes.iter().zip(self.rels.iter_mut()) {
                    let r =
                        ui.checkbox(m, RichText::new(n).font(fonte("corpo")).color(tema().tinta));
                    if r.double_clicked() {
                        editar = Some(n.clone());
                    }
                }
                if let Some(n) = editar {
                    self.editar(&n);
                }
                divisor(ui);
                ui.checkbox(
                    &mut self.simular,
                    RichText::new("Simular (não envia teclas)")
                        .font(fonte("corpo"))
                        .color(tema().tinta),
                );
            },
        );
    }

    fn direita(&mut self, ui: &mut Ui) {
        let (titulo, nota_txt) = match &self.atual {
            Some(a) => (format!("Receita: {a}"), "JSON".to_string()),
            None => (
                "Receita".to_string(),
                "duplo clique num relatório à esquerda para editar".to_string(),
            ),
        };
        // receita e registro dividem a altura (cada cartão tem uns 70 px de título e margem)
        let alto = ((ui.available_height() - 16.0) * 0.5 - 70.0).max(100.0);
        let mut salvar = false;
        secao(
            ui,
            &titulo,
            &nota_txt,
            |ui| salvar = ui.add(Botao::new("Salvar receita")).clicked(),
            |ui| {
                editor_texto(
                    ui,
                    "receita da folha",
                    &mut self.editor,
                    alto - 8.0,
                    "Dê duplo clique num relatório à esquerda para ver e editar a receita.",
                )
            },
        );
        if salvar {
            self.salvar_receita();
        }
        ui.add_space(16.0);
        let texto = if self.registro.is_empty() {
            "O que o robô fizer aparece aqui depois do Iniciar (com Simular ligado, ele só escreve os passos)."
        } else {
            &self.registro
        };
        let h = (ui.available_height() - 90.0).max(100.0);
        secao(
            ui,
            "Registro",
            "",
            |_| {},
            |ui| registro(ui, "registro da folha", texto, h),
        );
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pergunta.take() else {
            return;
        };
        match p {
            Pergunta::Aviso(titulo, texto) => {
                if modal(ctx, "aviso da folha", &titulo, &texto, &["OK"]).is_none() {
                    self.pergunta = Some(Pergunta::Aviso(titulo, texto));
                }
            }
            Pergunta::Remover(sel) => {
                let nomes: Vec<&str> = sel.iter().map(|i| self.emps[*i].as_str()).collect();
                let texto = format!("Remover da lista salva?\n\n{}", nomes.join("\n"));
                match modal(
                    ctx,
                    "remover empresas da folha",
                    "Remover",
                    &texto,
                    &["Sim", "Não"],
                ) {
                    Some(0) => self.remover(&sel),
                    Some(_) => {}
                    None => self.pergunta = Some(Pergunta::Remover(sel)),
                }
            }
            Pergunta::Varias(mut texto) => {
                let mut fim = None;
                egui::Modal::new(egui::Id::unique("várias empresas da folha")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(
                        RichText::new("Cole os nomes, um por linha:")
                            .font(fonte("corpo"))
                            .color(tema().tinta),
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::multiline(&mut texto)
                            .font(fonte("corpo"))
                            .desired_width(f32::INFINITY)
                            .desired_rows(12),
                    );
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui
                            .add(Botao::new("Cancelar").estilo(Estilo::Contorno))
                            .clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            fim = Some(false);
                        }
                        if ui
                            .add(Botao::new("Adicionar").estilo(Estilo::Primario))
                            .clicked()
                        {
                            fim = Some(true);
                        }
                    });
                });
                match fim {
                    Some(true) => {
                        let nomes: Vec<String> = crate::comum::linhas_py(&texto)
                            .iter()
                            .map(|l| l.to_string())
                            .collect();
                        self.adicionar_empresas(&nomes);
                    }
                    Some(false) => {}
                    None => self.pergunta = Some(Pergunta::Varias(texto)),
                }
            }
            Pergunta::Calibrar(n) => {
                let Some((_, desc)) = robo::alvos_calibrar().get(n) else {
                    return;
                };
                let texto = format!(
                    "Deixe visível na tela {desc}.\n\nClique OK e, em 5 segundos, coloque o mouse SOBRE ele (sem clicar)."
                );
                match modal(
                    ctx,
                    "calibrar a folha",
                    "Calibrar",
                    &texto,
                    &["OK", "Cancelar"],
                ) {
                    Some(0) => self.calibrar_alvo(ctx, n),
                    Some(_) => {}
                    None => self.pergunta = Some(Pergunta::Calibrar(n)),
                }
            }
        }
    }
}

impl Automacao for Folha {
    fn ui(&mut self, ui: &mut Ui) {
        self.receber(ui.ctx());
        match topo_robo(ui, "Relatórios da Folha", self.tarefa.is_some()) {
            Some(0) => self.iniciar(ui.ctx()),
            Some(1) => self.parar.store(true, Ordering::SeqCst),
            Some(2) => self.pergunta = Some(Pergunta::Calibrar(0)),
            Some(3) => self.testar(ui.ctx()),
            _ => {}
        }
        ui.add_space(16.0);
        duas_colunas(
            ui,
            "lado esquerdo da folha",
            380.0,
            self,
            |ui, t| t.esquerda(ui),
            |ui, t| t.direita(ui),
        );
        self.janelas(ui.ctx());
    }
}
