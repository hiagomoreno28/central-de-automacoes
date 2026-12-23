//! O cadastro montado pelo Rust tem de sair igual ao do `cadastro.py`, empresa por empresa e automação
//! por automação (o que `python cadastro.py mostrar` mostra), com as mesmas faltas e o mesmo texto do
//! validador. Roda o Python de verdade (`paridade_cadastro.py`): precisa de `python3` ou `python` no PATH.

use nucleo::cadastro::{self, Cadastro, ADAPTADORES};
use nucleo::json;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const PEDIDAS: [&str; 8] = [
    "tecmobil",
    "Cd Produtos",
    "cd",
    "PERRONE MÓVEIS",
    "Cd Produtos - Agrolar",
    "Tecmobil - Matéria-prima",
    "norte",
    "nada",
];

/// Raiz do repo sem `..` e sem o `\\?\` do canonicalize no Windows: o Python recebe o mesmo caminho e os
/// caminhos montados (CSVs da RJ) saem com as mesmas letras.
/// O repo como o Python o viu na gravação (dados congelados em `crates/gravado/repo/`).
fn repo() -> PathBuf {
    gravado::repo()
}

fn python(raiz: &Path) -> String {
    // o cadastro do repo ou a cópia dos casos difíceis na pasta temporária
    let nome = if raiz.starts_with(repo()) {
        "cadastro/repo"
    } else {
        "cadastro/casos"
    };
    let saida = gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        nome,
        "tests/paridade_cadastro.py",
    )
    .arg(repo())
    .arg(raiz)
    .args(PEDIDAS)
    .saida();
    String::from_utf8(saida).unwrap().replace("\r\n", "\n")
}

fn rust(raiz: &Path) -> String {
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    assert!(erros.is_empty(), "{erros:?}");
    let mut empresas = Map::new();
    for emp in &todas {
        let mut por = Map::new();
        for (automacao, _) in ADAPTADORES {
            let mut faltas = Vec::new();
            let r = match cad.adaptar(emp, automacao, &mut faltas).unwrap() {
                Ok(cfg) => json!({"cfg": cfg, "faltas": faltas}),
                Err(e) => json!({"erro": e.to_string()}),
            };
            por.insert(automacao.into(), r);
        }
        empresas.insert(emp.id.clone(), Value::Object(por));
    }
    let refs: Vec<_> = todas.iter().collect();
    let (texto, erro) = cadastro::texto_validacao(&cad, &refs).unwrap();
    let mut achar = Map::new();
    for p in PEDIDAS {
        achar.insert(
            p.into(),
            cadastro::achar(&todas, p).map_or(Value::Null, |e| json!(e.id)),
        );
    }
    json::texto(
        &json!({"empresas": empresas, "achar": achar, "validar": texto, "validar_erro": erro}),
    )
}

fn comparar(raiz: &Path, nome: &str) {
    let (py, rs) = (python(raiz), rust(raiz));
    if py != rs {
        let alvo = std::env::temp_dir().join(format!("paridade_{nome}"));
        std::fs::create_dir_all(&alvo).unwrap();
        std::fs::write(alvo.join("paridade_python.json"), &py).unwrap();
        std::fs::write(alvo.join("paridade_rust.json"), &rs).unwrap();
        let linha = py
            .lines()
            .zip(rs.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "Rust e Python divergem na linha {} (arquivos em {}):\n  python: {}\n  rust:   {}",
            linha + 1,
            alvo.display(),
            py.lines().nth(linha).unwrap_or(""),
            rs.lines().nth(linha).unwrap_or("")
        );
    }
}

#[test]
fn cadastro_igual_ao_python() {
    comparar(&repo(), "repo");
}

fn copiar(de: &Path, para: &Path) {
    std::fs::create_dir_all(para).unwrap();
    for d in std::fs::read_dir(de).unwrap().flatten() {
        let alvo = para.join(d.file_name());
        if d.path().is_dir() {
            copiar(&d.path(), &alvo);
        } else {
            std::fs::copy(d.path(), alvo).unwrap();
        }
    }
}

/// Casos difíceis (tests/casos/): o geral de verdade com empresas de mentira cheias de exceções.
#[test]
fn casos_dificeis_iguais_ao_python() {
    let raiz = std::env::temp_dir().join(format!("paridade-casos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    copiar(
        &repo().join("cadastro").join("geral"),
        &raiz.join("cadastro").join("geral"),
    );
    copiar(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/casos/cadastro"),
        &raiz.join("cadastro"),
    );
    comparar(&raiz, "casos");
    std::fs::remove_dir_all(&raiz).unwrap();
}
