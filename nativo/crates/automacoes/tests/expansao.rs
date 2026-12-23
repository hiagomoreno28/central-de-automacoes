//! Regras do EXPANSAO.md conferidas sozinhas nas automações em Rust (era o `testes/test_expansao.py` no Python).

use std::path::{Path, PathBuf};

fn fontes(pasta: &Path, saida: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(pasta).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            fontes(&p, saida);
        } else if p.extension().is_some_and(|x| x == "rs") {
            saida.push(p);
        }
    }
}

/// ✔ Arquivo gravado pelas automações (regras, receitas, calibração, históricos, TXT, CSV) passa pelo
/// `nucleo::arquivo::gravar` (temporário + troca), nunca `fs::write` direto: um erro no meio deixaria o arquivo
/// pela metade. O código de teste (depois do `#[cfg(test)]` e os `testes.rs`) pode.
#[test]
fn gravacao_sempre_segura() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut arqs = Vec::new();
    fontes(&src, &mut arqs);
    let mut erradas = Vec::new();
    for a in arqs {
        if a.file_name().is_some_and(|n| n == "testes.rs") {
            continue;
        }
        let texto = std::fs::read_to_string(&a).unwrap();
        let codigo = texto.split("#[cfg(test)]").next().unwrap_or_default();
        for (i, linha) in codigo.lines().enumerate() {
            if linha.contains("fs::write(") || linha.contains("File::create(") {
                erradas.push(format!(
                    "{}:{}",
                    a.strip_prefix(&src).unwrap().display(),
                    i + 1
                ));
            }
        }
    }
    // o print do robô (PNG) é exceção conhecida: imagem de conferência, refeita a cada calibração
    erradas.retain(|e| !e.starts_with("folha/robo.rs") && !e.starts_with("folha\\robo.rs"));
    assert!(
        erradas.is_empty(),
        "use nucleo::arquivo::gravar (EXPANSAO.md, \"Gravação segura\"): {erradas:?}"
    );
}

/// ✔ Cada automação do catálogo roda em Rust (desde a saída do Python, 06/12/2026), tem a pasta no repo com o
/// `CONTEXTO.md` e grava o histórico com o nome que o catálogo diz (é por ele que o Mês e a Home contam o feito).
/// Era o `test_home.py` e o `test_expansao.py` do Python.
/// Toda automação do catálogo tem lugar no "Fechar o mês em lote" (`fechar_mes::ORDEM` e o `match` do `rodar`):
/// automação nova sem isso apareceria como "ainda não entra no lote" (EXPANSAO.md, "Automação nova").
#[test]
fn catalogo_inteiro_no_fechar_o_mes() {
    let manifesto = Path::new(env!("CARGO_MANIFEST_DIR"));
    let texto = std::fs::read_to_string(manifesto.join("../nucleo/src/catalogo.json")).unwrap();
    let cat: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&texto).unwrap();
    for id in cat.keys() {
        assert!(
            automacoes::fechar_mes::ORDEM.contains(&id.as_str()),
            "{id}: falta no fechar_mes::ORDEM e no match do rodar (fechar_mes/mod.rs)"
        );
    }
}

#[test]
fn catalogo_bate_com_as_automacoes() {
    let manifesto = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = manifesto.join("../../..");
    let texto = std::fs::read_to_string(manifesto.join("../nucleo/src/catalogo.json")).unwrap();
    let cat: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&texto).unwrap();
    let mut arqs = Vec::new();
    fontes(&manifesto.join("src"), &mut arqs);
    let codigo: String = arqs
        .iter()
        .map(|a| std::fs::read_to_string(a).unwrap())
        .collect();
    for (id, a) in &cat {
        assert_eq!(a["motor"], "rust", "{id}: toda automação é em Rust");
        let pasta = repo.join(a["pasta"].as_str().unwrap());
        assert!(
            pasta.join("CONTEXTO.md").is_file(),
            "{id}: falta {}",
            pasta.join("CONTEXTO.md").display()
        );
        if let Some(h) = a.get("historico").and_then(|h| h.as_str()) {
            assert!(
                codigo.contains(&format!("\"{h}\"")),
                "{id}: o histórico {h} do catálogo não aparece no código da automação"
            );
        }
    }
}
