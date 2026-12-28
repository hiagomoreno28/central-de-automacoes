//! Apontamentos: os erros e avisos que as automações acharam numa competência, de todas as empresas, numa lista só.
//! A conferência é a do "Fechar o mês em lote" ([`crate::fechar_mes::simular`]) e não grava nada.
//!
//! O que a pessoa decide sobre cada um fica no `apontamentos.json`, na pasta dos dados da Central:
//! - **descartado**, com o motivo: não volta a aparecer naquela competência;
//! - **corrigido**: sai da lista e volta se a próxima conferência ainda achar o mesmo.
//!
//! O apontamento é reconhecido pela empresa, pela automação e pelo texto: se um valor mudar, ele é outro e aparece
//! de novo.

pub mod tela;

use crate::fechar_mes::{Nivel, Resultado};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const ARQUIVO: &str = "apontamentos.json";

/// Um erro ou aviso de uma automação de uma empresa.
#[derive(Debug, Clone, PartialEq)]
pub struct Apontamento {
    pub empresa: String,
    /// id no catálogo ("efd_icms")
    pub automacao: String,
    /// nome para mostrar ("EFD ICMS")
    pub nome: String,
    pub nivel: Nivel,
    pub texto: String,
}

impl Apontamento {
    pub fn chave(&self) -> Chave {
        (
            self.empresa.clone(),
            self.automacao.clone(),
            self.texto.clone(),
        )
    }
}

/// (empresa, automação, texto)
pub type Chave = (String, String, String);

/// Os erros primeiro e depois os avisos, na ordem das empresas. O mesmo texto repetido conta uma vez.
pub fn juntar(rs: &[Resultado]) -> Vec<Apontamento> {
    let mut saida: Vec<Apontamento> = Vec::new();
    for r in rs {
        for a in &r.achados {
            if !matches!(a.nivel, Nivel::Erro | Nivel::Aviso) {
                continue;
            }
            let novo = Apontamento {
                empresa: r.alvo.empresa.clone(),
                automacao: r.alvo.automacao.clone(),
                nome: r.alvo.nome.clone(),
                nivel: a.nivel,
                texto: a.texto.clone(),
            };
            if !saida.contains(&novo) {
                saida.push(novo);
            }
        }
    }
    saida.sort_by_key(|a| a.nivel);
    saida
}

/// Automações que ficaram sem algum arquivo e por isso podem não ter sido conferidas inteiras.
pub fn com_falta(rs: &[Resultado]) -> usize {
    rs.iter()
        .filter(|r| r.achados.iter().any(|a| a.nivel == Nivel::Falta))
        .count()
}

/// O que a pessoa decidiu.
#[derive(Debug, Clone, PartialEq)]
pub enum Situacao {
    Corrigido,
    Descartado(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marca {
    pub situacao: Situacao,
    /// dd/mm/aaaa
    pub data: String,
}

/// As decisões gravadas de uma competência.
pub struct Marcas {
    arq: PathBuf,
    comp: String,
    pub todas: BTreeMap<Chave, Marca>,
}

impl Marcas {
    /// Sem o arquivo, começa vazio. Arquivo que não abre é erro, para não ser gravado por cima.
    pub fn ler(base: &Path, comp: &str) -> Result<Self, String> {
        let arq = base.join(ARQUIVO);
        let dados = ler_arquivo(&arq)?;
        let mut todas = BTreeMap::new();
        for v in dados
            .get(comp)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let t = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let situacao = match t("situacao").as_str() {
                "corrigido" => Situacao::Corrigido,
                "descartado" => Situacao::Descartado(t("motivo")),
                _ => continue,
            };
            todas.insert(
                (t("empresa"), t("automacao"), t("texto")),
                Marca {
                    situacao,
                    data: t("data"),
                },
            );
        }
        Ok(Self {
            arq,
            comp: comp.to_string(),
            todas,
        })
    }

    /// Troca (ou tira, com `None`) a decisão de um apontamento e grava. Devolve a que estava antes. Se não gravar,
    /// nada muda na tela.
    pub fn marcar(&mut self, chave: &Chave, nova: Option<Marca>) -> Result<Option<Marca>, String> {
        let mut todas = self.todas.clone();
        let antes = match nova {
            Some(m) => todas.insert(chave.clone(), m),
            None => todas.remove(chave),
        };
        // relê o arquivo: as outras competências são de quem estiver lá agora
        let mut dados = ler_arquivo(&self.arq)?;
        let lista: Vec<Value> = todas
            .iter()
            .map(|((empresa, automacao, texto), m)| {
                let (situacao, motivo) = match &m.situacao {
                    Situacao::Corrigido => ("corrigido", ""),
                    Situacao::Descartado(t) => ("descartado", t.as_str()),
                };
                json!({
                    "empresa": empresa, "automacao": automacao, "texto": texto,
                    "situacao": situacao, "motivo": motivo, "data": m.data,
                })
            })
            .collect();
        if let Some(o) = dados.as_object_mut() {
            if lista.is_empty() {
                o.remove(&self.comp);
            } else {
                o.insert(self.comp.clone(), Value::Array(lista));
            }
        }
        nucleo::json::gravar(&self.arq, &dados)
            .map_err(|e| format!("Não consegui gravar o {ARQUIVO}: {e}"))?;
        self.todas = todas;
        Ok(antes)
    }
}

fn ler_arquivo(arq: &Path) -> Result<Value, String> {
    if !arq.exists() {
        return Ok(json!({}));
    }
    match nucleo::json::ler(arq) {
        Ok(v) if v.is_object() => Ok(v),
        _ => Err(format!(
            "Não consegui ler o {ARQUIVO}. Confira o arquivo na pasta dos dados: nada foi gravado."
        )),
    }
}

#[cfg(test)]
mod testes;
