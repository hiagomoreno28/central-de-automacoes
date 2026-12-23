//! O `leitura::plumber` tem de dar o mesmo texto que o `leitura_pdf.extrair` do Python (pdfplumber), que as
//! revisões usam: o `plumber.py` escreve PDFs com o reportlab e imprime os caracteres que o pdfplumber tira
//! de cada um e o texto nas três formas. Um teste faz as contas sobre esses caracteres (roda sem o pdfium);
//! o outro confere que o pdfium, pelo `pdf::texto_como_pdfplumber`, chega ao mesmo texto.

use leitura::plumber::{self, Caractere};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// O repo como o Python o viu na gravação (dados congelados em `crates/gravado/repo/`).
fn repo() -> PathBuf {
    gravado::repo()
}

fn preparar(nome: &str, pasta: &Path) -> Value {
    let saida = gravado::python(env!("CARGO_MANIFEST_DIR"), nome, "tests/plumber.py")
        .arg(pasta)
        .arg(repo())
        .saida();
    serde_json::from_slice(&saida).unwrap()
}

fn pasta(nome: &str) -> PathBuf {
    std::env::temp_dir().join(format!("plumber-{nome}-{}", std::process::id()))
}

fn caracteres(v: &Value) -> Vec<Vec<Caractere>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| {
            p.as_array()
                .unwrap()
                .iter()
                .map(|c| Caractere {
                    texto: c["texto"].as_str().unwrap().to_string(),
                    x0: c["x0"].as_f64().unwrap(),
                    x1: c["x1"].as_f64().unwrap(),
                    top: c["top"].as_f64().unwrap(),
                    bottom: c["bottom"].as_f64().unwrap(),
                    upright: c["upright"].as_bool().unwrap(),
                    cor: c["cor"]
                        .as_array()
                        .map(|a| a.iter().map(|x| x.as_f64().unwrap()).collect()),
                })
                .collect()
        })
        .collect()
}

#[test]
fn contas_iguais_as_do_pdfplumber() {
    let dir = pasta("contas");
    let saida = preparar("plumber/contas", &dir);
    assert!(saida.as_object().unwrap().len() >= 2);
    for (arq, v) in saida.as_object().unwrap() {
        let cs = caracteres(&v["caracteres"]);
        for (forma, filtrar, fluxo) in [
            ("filtrado", true, false),
            ("tudo", false, false),
            ("fluxo", true, true),
        ] {
            assert_eq!(
                plumber::texto(&cs, filtrar, fluxo),
                v[forma].as_str().unwrap(),
                "{arq} ({forma})"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pdfium_le_o_mesmo_que_o_pdfplumber() {
    assert!(
        leitura::pdf::disponivel(),
        "pdfium não encontrado: aponte PDFIUM_DIR para a pasta do pdfium.dll / libpdfium.so"
    );
    let dir = pasta("pdfium");
    let saida = preparar("plumber/pdfium", &dir);
    for (arq, v) in saida.as_object().unwrap() {
        let p = dir.join(arq);
        // os caracteres lado a lado, para achar o que difere quando o texto não bate
        let (py, rs) = (
            caracteres(&v["caracteres"]),
            leitura::pdf::caracteres(&p, true).unwrap(),
        );
        let mut lado = String::new();
        for (n, (a, b)) in py.iter().zip(&rs).enumerate() {
            lado += &format!(
                "página {n}: pdfplumber {} caracteres, pdfium {}\n",
                a.len(),
                b.len()
            );
            for k in 0..a.len().max(b.len()).min(400) {
                let f = |c: Option<&Caractere>| {
                    c.map_or("-".to_string(), |c| {
                        format!(
                            "{:?} x0={:.2} x1={:.2} top={:.2} bottom={:.2} {} {:?}",
                            c.texto, c.x0, c.x1, c.top, c.bottom, c.upright, c.cor
                        )
                    })
                };
                lado += &format!("  {k}: {} | {}\n", f(a.get(k)), f(b.get(k)));
            }
        }
        if std::env::var_os("PLUMBER_CARACTERES").is_some() {
            println!("{arq}:\n{lado}");
        }
        for (forma, filtrar, fluxo) in [
            ("filtrado", true, false),
            ("tudo", false, false),
            ("fluxo", true, true),
        ] {
            assert_eq!(
                leitura::pdf::texto_como_pdfplumber(&p, filtrar, fluxo).unwrap(),
                v[forma].as_str().unwrap(),
                "{arq} ({forma})\n{lado}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
