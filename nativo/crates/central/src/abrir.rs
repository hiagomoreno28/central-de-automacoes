//! Abrir uma automação: cada uma é uma tela da Central (`em_rust`). Desde a saída do Python (etapa 7.2, parte 2)
//! não há mais versão Python para abrir numa janela própria. Também abre pastas e o `central.json` no Windows.

use nucleo::central::{self, Empresa};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// Abre a pasta ou o arquivo no programa padrão (Explorador, Bloco de Notas...), como o `os.startfile`.
pub fn no_sistema(caminho: &Path) -> std::io::Result<()> {
    if !caminho.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Não encontrado:\n{}", caminho.display()),
        ));
    }
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("explorer");
        c.arg(caminho);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(caminho);
        c
    };
    cmd.spawn().map(|_| ())
}

/// Abre a automação numa página da Central.
pub fn em_rust(
    base: &Path,
    aut_id: &str,
    aut: &Value,
    emp: &Empresa,
) -> Result<Box<dyn automacoes::Automacao>, String> {
    let pasta = central::pasta_da(base, aut);
    match aut_id {
        "estoque" => Ok(Box::new(automacoes::estoque::tela::Estoque::new(
            &pasta,
            Some(&emp.nome),
        ))),
        "rj" => Ok(Box::new(automacoes::rj::tela::Rj::new(
            &pasta,
            Some(&emp.nome),
        ))),
        "efd_contribuicoes" => Ok(Box::new(
            automacoes::efd_contribuicoes::tela::EfdContribuicoes::new(&pasta, Some(&emp.nome)),
        )),
        "efd_icms" => Ok(Box::new(automacoes::efd_icms::tela::EfdIcms::new(
            &pasta,
            Some(&emp.nome),
        ))),
        "conciliacao_bancaria" => Ok(Box::new(automacoes::conciliacao::tela::Conciliacao::new(
            &pasta,
            Some(&emp.nome),
        ))),
        "conferencia_folha" => Ok(Box::new(
            automacoes::conferencia_folha::tela::Conferencia::new(&pasta, Some(&emp.nome)),
        )),
        "folha" => Ok(Box::new(automacoes::folha::tela::Folha::new(
            &pasta,
            Some(&emp.nome),
        ))),
        "revisao_balancete" => Ok(Box::new(automacoes::balancete::tela::Revisao::new(
            &pasta,
            Some(&emp.nome),
        ))),
        "servicos_tomados" => Ok(Box::new(automacoes::servicos_tomados::tela::Servicos::new(
            &pasta,
            Some(&emp.nome),
        ))),
        "importacao_extrato" => Ok(Box::new(
            automacoes::importacao_extrato::tela::ImportacaoExtrato::new(&pasta, Some(&emp.nome)),
        )),
        "revisao_fiscal" => Ok(Box::new(
            automacoes::revisao_fiscal::tela::RevisaoFiscal::new(&pasta, Some(&emp.nome)),
        )),
        "conciliacao_fornecedores" => Ok(Box::new(
            automacoes::conciliacao_fornecedores::tela::ConciliacaoFornecedores::new(
                &pasta,
                Some(&emp.nome),
            ),
        )),
        "conferencia_xml" => Ok(Box::new(
            automacoes::conferencia_xml::tela::ConferenciaXml::new(&pasta, Some(&emp.nome)),
        )),
        "conciliacao_cartoes" => Ok(Box::new(
            automacoes::conciliacao_cartoes::tela::ConciliacaoCartoes::new(&pasta, Some(&emp.nome)),
        )),
        _ => Err(format!(
            "{} não existe na Central nativa (falta o `match` em `abrir::em_rust`).",
            aut.get("nome").and_then(Value::as_str).unwrap_or(aut_id)
        )),
    }
}
