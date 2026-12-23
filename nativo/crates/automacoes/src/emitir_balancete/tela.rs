//! Tela do Emitir balancete, numa aba da Central nativa: à esquerda as empresas (digitadas como no F8, uma por
//! linha), a competência, "Simular" e os botões; à direita a receita (JSON) e o registro. "Iniciar", "Calibrar
//! cliques" e "Testar posições" rodam em segundo plano com o robô dos Relatórios da Folha.

use super::{base_do_robo, carregar, empresas, rodar, validar_inicio, NOME, RECEITA};
use crate::comum::tela::{
    campo, campo_rotulado, divisor, duas_colunas, editor_texto, modal, nota, registro, secao,
    topo_robo,
};
use crate::folha::robo::{self, Robo};
use crate::folha::{gravar_json, CALIBRACAO};
use crate::Automacao;
use eframe::egui::{self, Margin, RichText, Ui};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;
use visual::{fonte, tema, Botao};

/// O que a tarefa em segundo plano manda para a tela.
enum Recado {
    Log(String),
    /// terminou o "Calibrar cliques" (se o recorte ficou liso)
    Calibrado(bool),
    Erro(String),
    Fim,
}

/// Janela por cima da aba esperando resposta.
enum Pergunta {
    Aviso(String, String),
    /// "Calibrar cliques": o aviso antes dos 5 s
    Calibrar,
}

pub struct EmitirBalancete {
    base: PathBuf,
    /// pasta dos Relatórios da Folha (a calibração dela vale enquanto esta não tiver a própria)
    pasta_folha: Option<PathBuf>,
    receita: Value,
    emps: String,
    comp: String,
    simular: bool,
    editor: String,
    registro: String,
    pergunta: Option<Pergunta>,
    tarefa: Option<Receiver<Recado>>,
    parar: Arc<AtomicBool>,
}

impl EmitirBalancete {
    /// `base` = pasta da automação (`Emitir Balancete/`); `pasta_folha` = a dos Relatórios da Folha.
    pub fn new(base: &Path, pasta_folha: Option<&Path>) -> Self {
        let mut pergunta = None;
        let receita = carregar(base).unwrap_or_else(|e| {
            pergunta = Some(Pergunta::Aviso(NOME.into(), e));
            super::padrao()
        });
        let editor = nucleo::json::texto(&receita)
            .trim_end_matches('\n')
            .to_string();
        let comp = crate::comum::mes_anterior(&chrono::Local::now().format("%m/%Y").to_string());
        Self {
            base: base.to_path_buf(),
            pasta_folha: pasta_folha.map(Path::to_path_buf),
            receita,
            emps: String::new(),
            comp,
            simular: true,
            editor,
            registro: String::new(),
            pergunta,
            tarefa: None,
            parar: Arc::new(AtomicBool::new(false)),
        }
    }

    fn log(&mut self, m: &str) {
        self.registro.push_str(m);
        self.registro.push('\n');
    }

    fn avisar(&mut self, titulo: &str, texto: impl Into<String>) {
        self.pergunta = Some(Pergunta::Aviso(titulo.into(), texto.into()));
    }

    fn base_do_robo(&self) -> PathBuf {
        base_do_robo(&self.base, self.pasta_folha.as_deref())
    }

    fn salvar_receita(&mut self) {
        match serde_json::from_str::<Value>(&self.editor) {
            Ok(v) if v.is_array() => match gravar_json(&self.base.join(RECEITA), &v) {
                Ok(()) => {
                    self.receita = v;
                    self.log("Receita salva.");
                }
                Err(e) => self.avisar("Receita", e),
            },
            Ok(_) => self.avisar(
                "Receita",
                "A receita tem de ser uma lista de passos [ ... ].",
            ),
            Err(e) => self.avisar("JSON inválido", e.to_string()),
        }
    }

    fn receita_de_fabrica(&mut self) {
        self.editor = nucleo::json::texto(&super::padrao())
            .trim_end_matches('\n')
            .to_string();
        self.salvar_receita();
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
        let emps = empresas(&self.emps);
        let comp = self.comp.trim().to_string();
        if let Some((titulo, texto)) = validar_inicio(&emps, &comp) {
            return self.avisar(titulo, texto);
        }
        self.parar.store(false, Ordering::SeqCst);
        let (receita, sim, parar) = (self.receita.clone(), self.simular, self.parar.clone());
        let base = self.base_do_robo();
        if !sim && base != self.base {
            self.log(&format!(
                "Usando a posição do ícone PDF calibrada nos Relatórios da Folha ({}).",
                base.display()
            ));
        }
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
                &receita,
                &emps,
                &comp,
                &mut |p, a, v| if sim { Ok(()) } else { robo.passo(p, a, v) },
                &mut |m| log(m),
                &|| parar.load(Ordering::SeqCst),
                &mut || comeco.elapsed().as_secs_f64(),
            );
        });
    }

    fn calibrar(&mut self, ctx: &egui::Context) {
        let base = self.base.clone();
        self.em_segundo_plano(ctx, move |tx, log| {
            let mut escrever = |m: String| log(m);
            for (nome, _) in robo::alvos_calibrar() {
                match robo::calibrar_alvo(&base, nome, &mut escrever) {
                    Ok(lisa) => {
                        let _ = tx.send(Recado::Calibrado(lisa));
                    }
                    Err(e) => {
                        let _ = tx.send(Recado::Erro(e));
                        return;
                    }
                }
            }
        });
    }

    fn testar(&mut self, ctx: &egui::Context) {
        let base = self.base_do_robo();
        if !base.join(CALIBRACAO).exists() {
            return self.avisar(
                "Testar",
                "Ainda não há posição gravada: use \"Calibrar cliques\".",
            );
        }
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
                Recado::Erro(e) => self.log(&format!("✖ ERRO: {e}")),
                Recado::Calibrado(lisa) => {
                    if lisa {
                        self.avisar(
                            "Calibrar",
                            "A imagem gravada ficou lisa (sem o ícone). Confira se o balancete estava aberto e calibre de novo.",
                        );
                    } else {
                        self.log("Calibração salva.");
                    }
                }
                Recado::Fim => self.tarefa = None,
            }
        }
        if self.tarefa.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    fn esquerda(&mut self, ui: &mut Ui) {
        secao(
            ui,
            "Empresas e mês",
            "",
            |_| {},
            |ui| {
                campo_rotulado(ui, "Empresa", |ui| {
                    nota(ui, "Como no F8 do Domínio; várias, uma por linha.");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.emps)
                            .font(fonte("corpo"))
                            .desired_width(f32::INFINITY)
                            .desired_rows(5)
                            .margin(Margin::symmetric(10, 8)),
                    );
                });
                ui.add_space(12.0);
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    campo(ui, &mut self.comp, 90.0, false);
                    nota(
                        ui,
                        &format!(
                            "Salva como \"{}.pdf\" na pasta do último salvamento no Domínio.",
                            super::nome_arquivo("Empresa", self.comp.trim())
                        ),
                    );
                });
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
        let alto = ((ui.available_height() - 16.0) * 0.5 - 70.0).max(100.0);
        let (mut salvar, mut fabrica) = (false, false);
        secao(
            ui,
            "Receita",
            RECEITA,
            |ui| {
                salvar = ui.add(Botao::new("Salvar receita")).clicked();
                fabrica = ui.add(Botao::new("Receita de fábrica")).clicked();
            },
            |ui| editor_texto(ui, "receita do balancete", &mut self.editor, alto - 8.0, ""),
        );
        if salvar {
            self.salvar_receita();
        }
        if fabrica {
            self.receita_de_fabrica();
        }
        ui.add_space(16.0);
        let h = (ui.available_height() - 90.0).max(100.0);
        secao(
            ui,
            "Registro",
            "",
            |_| {},
            |ui| registro(ui, "registro do balancete", &self.registro, h),
        );
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pergunta.take() else {
            return;
        };
        match p {
            Pergunta::Aviso(titulo, texto) => {
                if modal(ctx, "aviso do balancete", &titulo, &texto, &["OK"]).is_none() {
                    self.pergunta = Some(Pergunta::Aviso(titulo, texto));
                }
            }
            Pergunta::Calibrar => {
                let desc = robo::alvos_calibrar()
                    .first()
                    .map(|(_, d)| *d)
                    .unwrap_or_default();
                let texto = format!(
                    "Abra um balancete no Domínio e deixe visível na tela {desc}.\n\nClique OK e, em 5 segundos, coloque o mouse SOBRE ele (sem clicar)."
                );
                match modal(
                    ctx,
                    "calibrar o balancete",
                    "Calibrar",
                    &texto,
                    &["OK", "Cancelar"],
                ) {
                    Some(0) => self.calibrar(ctx),
                    Some(_) => {}
                    None => self.pergunta = Some(Pergunta::Calibrar),
                }
            }
        }
    }
}

impl Automacao for EmitirBalancete {
    fn ui(&mut self, ui: &mut Ui) {
        self.receber(ui.ctx());
        match topo_robo(ui, NOME, self.tarefa.is_some()) {
            Some(0) => self.iniciar(ui.ctx()),
            Some(1) => self.parar.store(true, Ordering::SeqCst),
            Some(2) => self.pergunta = Some(Pergunta::Calibrar),
            Some(3) => self.testar(ui.ctx()),
            _ => {}
        }
        ui.add_space(16.0);
        duas_colunas(
            ui,
            "lado esquerdo do balancete",
            360.0,
            self,
            |ui, t| t.esquerda(ui),
            |ui, t| t.direita(ui),
        );
        self.janelas(ui.ctx());
    }
}
