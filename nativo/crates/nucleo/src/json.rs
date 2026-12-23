//! JSON no formato do `cadastro.gravar` do Python (`json.dumps(..., ensure_ascii=False, indent=1)` + "\n"):
//! recuo de 1 espaço, acentos sem escape, ordem das chaves mantida. Assim o `git diff` de um arquivo gravado
//! pelo Rust mostra só o que mudou, e o Python continua lendo.

use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::Value;
use std::path::Path;
use std::{fmt, fs, io};

#[derive(Debug)]
pub enum Erro {
    Arquivo(io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Arquivo(e) => write!(f, "{e}"),
            Erro::Json(e) => write!(f, "JSON inválido: {e}"),
        }
    }
}

impl std::error::Error for Erro {}

/// Lê um JSON com ou sem BOM (o Bloco de Notas do Windows grava com BOM).
pub fn ler(arq: &Path) -> Result<Value, Erro> {
    let bruto = fs::read_to_string(arq).map_err(Erro::Arquivo)?;
    serde_json::from_str(bruto.trim_start_matches('\u{feff}')).map_err(Erro::Json)
}

/// Texto exatamente como o Python grava.
pub fn texto(dados: &Value) -> String {
    let mut saida = Vec::new();
    let mut ser = Serializer::with_formatter(&mut saida, PrettyFormatter::with_indent(b" "));
    serde::Serialize::serialize(dados, &mut ser).expect("Value sempre vira JSON");
    saida.push(b'\n');
    String::from_utf8(saida).expect("serde_json só escreve UTF-8")
}

/// Grava como o `salvar_cfg` e o `registrar_uso` da Central Python: igual ao [`gravar`], mas sem a
/// quebra de linha no fim (o `central.json` e o `central_historico.json` sempre foram assim).
pub fn gravar_sem_quebra(arq: &Path, dados: &Value) -> io::Result<()> {
    let texto = texto(dados);
    trocar(arq, texto.trim_end_matches('\n'))
}

fn trocar(arq: &Path, texto: &str) -> io::Result<()> {
    crate::arquivo::gravar(arq, texto)
}

/// Grava como o `cadastro.gravar`: escreve num temporário e troca ([`crate::arquivo::gravar`]), para um erro no
/// meio não deixar o arquivo pela metade.
pub fn gravar(arq: &Path, dados: &Value) -> io::Result<()> {
    trocar(arq, &texto(dados))
}
