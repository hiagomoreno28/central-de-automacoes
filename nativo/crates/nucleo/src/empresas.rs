//! Empresas do cadastro (`cadastro/empresas/*/empresa.json`), como `cadastro.empresas()` do Python.

use crate::json;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Empresa {
    pub id: String,
    pub nome: String,
    pub pasta: String,
    pub automacoes: Vec<String>,
    /// `empresa.json` inteiro, para o que ainda não tem campo próprio aqui
    pub dados: Value,
    pub pasta_cadastro: PathBuf,
}

/// Em ordem de pasta; pastas começando com `_` são modelos e ficam de fora. Um `empresa.json` com erro
/// vai para a segunda lista (pasta, erro), para a tela avisar em vez de sumir com a empresa.
pub fn listar(raiz: &Path) -> (Vec<Empresa>, Vec<(PathBuf, json::Erro)>) {
    let pasta = raiz.join("cadastro").join("empresas");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&pasta)
        .map(|it| it.flatten().map(|d| d.path()).collect())
        .unwrap_or_default();
    dirs.sort();
    let (mut lista, mut erros) = (Vec::new(), Vec::new());
    for d in dirs {
        let nome_pasta = d
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let arq = d.join("empresa.json");
        if !d.is_dir() || nome_pasta.starts_with('_') || !arq.exists() {
            continue;
        }
        match json::ler(&arq) {
            Ok(dados) => {
                let texto = |k: &str| dados.get(k).and_then(Value::as_str).map(str::to_owned);
                let automacoes = dados.get("automacoes").and_then(Value::as_array).map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                });
                lista.push(Empresa {
                    id: texto("id").unwrap_or_else(|| nome_pasta.clone()),
                    nome: texto("nome").unwrap_or_else(|| nome_pasta.clone()),
                    pasta: texto("pasta").unwrap_or_default(),
                    automacoes: automacoes.unwrap_or_default(),
                    dados,
                    pasta_cadastro: d,
                });
            }
            Err(e) => erros.push((d, e)),
        }
    }
    (lista, erros)
}
