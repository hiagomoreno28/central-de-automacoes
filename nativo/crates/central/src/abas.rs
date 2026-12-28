//! As automações abertas, sem faixa de abas (redesenho de 05/12/2026, pedido do escritório: "é como se eu abrisse
//! uma janela dentro da central"). Elas ficam no grupo "Abertas" do menu lateral, que não sai da tela, e a
//! automação na frente ganha em cima o caminho até ela ("Empresas › Cd Produtos › Relatórios da Folha"), como
//! as outras telas da Central. Cada automação é uma página: o item do menu mostra a página e o "×" fecha.

use crate::{lateral, Central, Tela};
use eframe::egui::{pos2, vec2, Align2, CursorIcon, Sense, Ui};
use nucleo::central::nome_curto;
use visual::{fonte, icone, medir, tema};

/// Parte do caminho em cima da automação.
enum Passo {
    Empresas,
    Empresa(usize),
}

impl Central {
    /// Nome da automação aberta `i` e a empresa curta (vazia no Emitir balancete).
    fn nomes_aberta(&self, i: usize) -> (String, String) {
        let chave = &self.abertas[i].chave;
        let nome = match self.cat.get(&chave.0) {
            Some(aut) => aut["nome"].as_str().unwrap_or(&chave.0).to_string(),
            None if chave.0 == crate::ID_BALANCETE => automacoes::emitir_balancete::NOME.into(),
            None if chave.0 == crate::ID_LOTE => automacoes::fechar_mes::tela::NOME.into(),
            None if chave.0 == crate::ID_APONTAMENTOS => {
                automacoes::apontamentos::tela::NOME.into()
            }
            None => chave.0.clone(),
        };
        let empresa = if chave.1.is_empty() {
            String::new()
        } else {
            nome_curto(&chave.1).to_string()
        };
        (nome, empresa)
    }

    /// Os itens do grupo "Abertas" do menu, na ordem em que foram abertas.
    pub(crate) fn itens_abertas(&self) -> Vec<(String, String)> {
        (0..self.abertas.len())
            .map(|i| self.nomes_aberta(i))
            .collect()
    }

    /// Item do menu marcado com a automação `aba` na frente.
    pub(crate) fn aberta_na_frente(&self) -> Option<lateral::Atual> {
        let c = self.aba.as_ref()?;
        self.abertas
            .iter()
            .position(|a| &a.chave == c)
            .map(lateral::Atual::Aberta)
    }

    /// Clique numa automação do menu: a página vem para a frente.
    pub(crate) fn mostrar_aberta(&mut self, i: usize) {
        self.aba = Some(self.abertas[i].chave.clone());
    }

    /// O "×" de uma automação aberta.
    pub(crate) fn fechar_aberta(&mut self, i: usize) {
        let a = self.abertas.remove(i);
        // fechou a da frente: volta para a tela da Central em que se estava (o caminho continua certo)
        if self.aba.as_ref() == Some(&a.chave) {
            self.aba = None;
        }
    }

    /// O caminho em cima da automação na frente: "Empresas › Cd Produtos › Relatórios da Folha" (ou
    /// "Ferramentas › Emitir balancete"), as partes de antes clicáveis, e "Fechar" à direita.
    pub(crate) fn caminho_aberta(&mut self, ui: &mut Ui) {
        let Some(chave) = self.aba.clone() else {
            return;
        };
        let Some(i) = self.abertas.iter().position(|a| a.chave == chave) else {
            return;
        };
        let (nome, empresa) = self.nomes_aberta(i);
        let emp = self.empresas.iter().position(|e| e.nome == chave.1);
        let mut pedido: Option<Passo> = None;
        let mut fechar = false;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
        let f = fonte("legenda");
        let fm = fonte("legenda_m");
        let y = r.center().y;
        let mut x = r.left();
        // uma parte clicável: escurece no hover, como o "← Empresas"
        let parte = |ui: &mut Ui, x: &mut f32, texto: &str, id: &str| -> bool {
            let w = medir(ui, texto, f.clone(), f32::INFINITY).x;
            let ret = eframe::egui::Rect::from_min_size(pos2(*x, r.top()), vec2(w, r.height()));
            let resp = ui
                .interact(ret, ui.scope_id().with(("caminho", id)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let cor = if resp.hovered() {
                tema().tinta
            } else {
                tema().apagado
            };
            ui.painter()
                .text(pos2(*x, y), Align2::LEFT_CENTER, texto, f.clone(), cor);
            *x += w;
            resp.clicked()
        };
        let seta = |ui: &mut Ui, x: &mut f32| {
            ui.painter().text(
                pos2(*x + 8.0, y),
                Align2::CENTER_CENTER,
                "›",
                fonte("legenda"),
                tema().sutil,
            );
            *x += 16.0;
        };
        if chave.1.is_empty() {
            let t = if chave.0 == crate::ID_APONTAMENTOS {
                "Análise"
            } else {
                "Ferramentas"
            };
            ui.painter().text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                t,
                f.clone(),
                tema().apagado,
            );
            x += medir(ui, t, f.clone(), f32::INFINITY).x;
        } else {
            if parte(ui, &mut x, "Empresas", "empresas") {
                pedido = Some(Passo::Empresas);
            }
            seta(ui, &mut x);
            match emp {
                Some(e) => {
                    if parte(ui, &mut x, &empresa, "empresa") {
                        pedido = Some(Passo::Empresa(e));
                    }
                }
                None => {
                    ui.painter().text(
                        pos2(x, y),
                        Align2::LEFT_CENTER,
                        &empresa,
                        f.clone(),
                        tema().apagado,
                    );
                    x += medir(ui, &empresa, f.clone(), f32::INFINITY).x;
                }
            }
        }
        seta(ui, &mut x);
        ui.painter().text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            &nome,
            fm.clone(),
            tema().tinta,
        );
        // à direita: Fechar (o mesmo que o "×" do menu)
        let txt = "Fechar";
        let w = 18.0 + medir(ui, txt, f.clone(), f32::INFINITY).x;
        let rf = eframe::egui::Rect::from_min_max(pos2(r.right() - w, r.top()), r.right_bottom());
        let resp = ui
            .interact(rf, ui.scope_id().with("caminho_fechar"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let cor = if resp.hovered() {
            tema().tinta
        } else {
            tema().apagado
        };
        icone(ui.painter(), "x", pos2(rf.left(), y - 7.0), 14.0, cor);
        ui.painter()
            .text(pos2(rf.left() + 18.0, y), Align2::LEFT_CENTER, txt, f, cor);
        if resp.clicked() {
            fechar = true;
        }
        ui.add_space(14.0);
        if fechar {
            self.fechar_aberta(i);
            return;
        }
        match pedido {
            Some(Passo::Empresas) => self.ir(Tela::Empresas),
            Some(Passo::Empresa(e)) => self.ir(Tela::Empresa(e)),
            None => {}
        }
    }
}
