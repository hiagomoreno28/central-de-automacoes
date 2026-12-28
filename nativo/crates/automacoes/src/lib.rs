//! As automações que já passaram para Rust (`"motor": "rust"` no catálogo). Cada uma tem a `regra` (sem tela,
//! com teste de paridade contra o `.py` dela) e a `tela`, que abre numa aba da Central nativa.

pub mod apontamentos;
pub mod balancete;
pub mod caminho;
pub mod comum;
pub mod conciliacao;
pub mod conciliacao_cartoes;
pub mod conciliacao_fornecedores;
pub mod conferencia_folha;
pub mod conferencia_xml;
pub mod efd_contribuicoes;
pub mod efd_icms;
pub mod emitir_balancete;
pub mod estoque;
pub mod fechar_mes;
pub mod folha;
pub mod importacao_extrato;
pub mod revisao_fiscal;
pub mod rj;
pub mod servicos_tomados;

/// Uma automação aberta numa aba da Central nativa.
pub trait Automacao {
    /// Desenha a página da aba (a área principal inteira).
    fn ui(&mut self, ui: &mut eframe::egui::Ui);

    /// Pedido para a Central abrir outra automação: (empresa, id da automação). Só o "Fechar o mês em lote" pede
    /// (o "Abrir" de cada linha); a Central pergunta a cada quadro e o pedido sai daqui na hora.
    fn pedido_abrir(&mut self) -> Option<(String, String)> {
        None
    }
}
