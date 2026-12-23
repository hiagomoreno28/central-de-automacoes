//! O que o Python faz sozinho e o Rust precisa dizer: `str(valor)`, "verdadeiro" (`if valor:`) e
//! `dicionario["chave"]` que falha com KeyError. Com eles a porta do `cadastro.py` dá o mesmo resultado,
//! inclusive nos textos de erro do validador.

use serde_json::Value;
use std::fmt;

/// Erro ao montar as regras de uma automação, com o mesmo texto que o Python mostra no validador.
#[derive(Debug, Clone, PartialEq)]
pub enum Erro {
    /// `KeyError`: o Python mostra a chave entre aspas simples (`'saida'`)
    Chave(String),
    /// `ErroCadastro`: JSON inválido num arquivo do cadastro
    Cadastro(String),
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Chave(k) => write!(f, "'{k}'"),
            Erro::Cadastro(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Erro {}

/// `str(valor)` do Python.
pub fn texto(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => (if *b { "True" } else { "False" }).into(),
        outro => outro.to_string(),
    }
}

/// `str(valor)` de um campo que pode faltar (`str(d.get(k, ""))`).
pub fn texto_ou_vazio(v: Option<&Value>) -> String {
    v.map(texto).unwrap_or_default()
}

/// `if valor:` do Python (ausente, None, False, 0, "", [] e {} são falsos).
pub fn verdadeiro(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// `d[k]`: o campo ou o KeyError do Python.
pub fn campo<'a>(d: &'a Value, k: &str) -> Result<&'a Value, Erro> {
    d.get(k).ok_or_else(|| Erro::Chave(k.into()))
}

/// `d.get(k, padrao)` devolvendo uma cópia.
pub fn ou(d: &Value, k: &str, padrao: Value) -> Value {
    d.get(k).cloned().unwrap_or(padrao)
}

/// Lista de um campo que deveria ser lista (`d.get(k, [])`); outro tipo vira lista vazia.
pub fn lista<'a>(d: &'a Value, k: &str) -> &'a [Value] {
    d.get(k)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}
