//! A rodada: o [`simular`] de todos os alvos numa competência, em segundo plano, uma automação de cada vez. É a
//! mesma no "Fechar o mês em lote" e nos "Apontamentos".

use super::*;
use crate::comum::tela::{campo, campo_rotulado, entrada, nota, selo_lendo};
use eframe::egui::{self, Key, Ui};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use visual::Botao;

enum Recado {
    Comecou(usize),
    Um(Box<Resultado>),
    Fim,
}

pub struct Rodada {
    pub alvos: Vec<Alvo>,
    /// o campo da tela
    comp: String,
    pub resultados: Vec<Resultado>,
    /// competência dos resultados
    pub comp_feita: String,
    recados: Option<Receiver<Recado>>,
    parar: Arc<AtomicBool>,
    /// alvo rodando agora
    atual: Option<usize>,
}

impl Rodada {
    /// `alvos` = empresas × automações ligadas (a Central monta, na ordem das empresas).
    pub fn new(mut alvos: Vec<Alvo>) -> Self {
        // estável: as empresas na ordem da Central, as automações na ordem do fechamento
        let mut ordem_emp: Vec<String> = Vec::new();
        for a in &alvos {
            if !ordem_emp.contains(&a.empresa) {
                ordem_emp.push(a.empresa.clone());
            }
        }
        alvos.sort_by_key(|a| {
            (
                ordem_emp.iter().position(|e| *e == a.empresa),
                posicao(&a.automacao),
            )
        });
        Self {
            alvos,
            comp: crate::conciliacao::competencia_padrao(chrono::Local::now().date_naive()),
            resultados: Vec::new(),
            comp_feita: String::new(),
            recados: None,
            parar: Arc::new(AtomicBool::new(false)),
            atual: None,
        }
    }

    pub fn rodando(&self) -> bool {
        self.recados.is_some()
    }

    /// Para depois da automação que estiver rodando.
    pub fn parar(&self) {
        self.parar.store(true, Ordering::SeqCst);
    }

    /// Começa a rodada na competência do campo. Falso se já há uma rodando ou a competência não vale.
    pub fn iniciar(&mut self, ctx: &egui::Context) -> bool {
        if self.rodando() || !crate::comum::comp_valida(self.comp.trim()) {
            return false;
        }
        self.resultados.clear();
        self.comp_feita = self.comp.trim().to_string();
        self.parar.store(false, Ordering::SeqCst);
        let (tx, rx) = channel();
        let (alvos, comp, parar, ctx) = (
            self.alvos.clone(),
            self.comp_feita.clone(),
            self.parar.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            for (i, a) in alvos.iter().enumerate() {
                if parar.load(Ordering::SeqCst) {
                    break;
                }
                let _ = tx.send(Recado::Comecou(i));
                ctx.request_repaint();
                let r = simular(a, &comp);
                let _ = tx.send(Recado::Um(Box::new(r)));
                ctx.request_repaint();
            }
            let _ = tx.send(Recado::Fim);
            ctx.request_repaint();
        });
        self.recados = Some(rx);
        true
    }

    /// Recebe o que já ficou pronto (a cada quadro).
    pub fn receber(&mut self) {
        let Some(rx) = &self.recados else { return };
        let mut fim = false;
        while let Ok(r) = rx.try_recv() {
            match r {
                Recado::Comecou(i) => self.atual = Some(i),
                Recado::Um(r) => self.resultados.push(*r),
                Recado::Fim => {
                    fim = true;
                    break;
                }
            }
        }
        if fim {
            self.recados = None;
            self.atual = None;
        }
    }

    /// O cartão com a competência e o andamento. Verdadeiro se a pessoa deu Enter no campo.
    pub fn entrada_ui(&mut self, ui: &mut Ui) -> bool {
        let rodando = self.rodando();
        let mut enter = false;
        entrada(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                campo_rotulado(ui, "Competência (MM/AAAA)", |ui| {
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!rodando, |ui| {
                            if ui.add(Botao::new("‹")).clicked() {
                                self.comp =
                                    nucleo::central::mudar_competencia(self.comp.trim(), -1);
                            }
                            let r = campo(ui, &mut self.comp, 80.0, false);
                            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                enter = true;
                            }
                            if ui.add(Botao::new("›")).clicked() {
                                self.comp = nucleo::central::mudar_competencia(self.comp.trim(), 1);
                            }
                        });
                    });
                });
                if rodando {
                    campo_rotulado(ui, "Andamento", |ui| {
                        let t = match self.atual.and_then(|i| self.alvos.get(i)) {
                            Some(a) => format!(
                                "{} de {} · {} · {}",
                                self.resultados.len() + 1,
                                self.alvos.len(),
                                nucleo::central::nome_curto(&a.empresa),
                                a.nome
                            ),
                            None => "Começando...".into(),
                        };
                        ui.horizontal(|ui| selo_lendo(ui, &t));
                    });
                }
            });
        });
        if !crate::comum::comp_valida(self.comp.trim()) {
            ui.add_space(6.0);
            nota(ui, "Competência inválida: use MM/AAAA (ex.: 11/2026).");
        }
        enter
    }
}
