//! Paridade com o app Python, usando o cadastro do repo (regras gerais e modelo) e o congelado em `gravado/repo/`.
//! O cadastro de verdade das empresas não fica no repo (ver `dados_locais.ps1`).

use nucleo::{empresas, json, raiz};
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    assert!(
        raiz::e_raiz(&p),
        "rodar os testes dentro do repo (nativo/ ao lado de cadastro/)"
    );
    p.canonicalize().unwrap()
}

fn jsons(pasta: &Path, achados: &mut Vec<PathBuf>) {
    for d in std::fs::read_dir(pasta).unwrap().flatten() {
        let p = d.path();
        if p.is_dir() {
            jsons(&p, achados);
        } else if p.extension().is_some_and(|e| e == "json") {
            achados.push(p);
        }
    }
}

/// Todo JSON do cadastro foi gravado pelo Python; ler e gravar pelo Rust tem de dar os mesmos bytes.
#[test]
fn cadastro_regravado_igual_ao_python() {
    let mut arqs = Vec::new();
    jsons(&repo().join("cadastro/geral"), &mut arqs);
    jsons(&repo().join("cadastro/empresas/_modelo"), &mut arqs);
    jsons(&gravado::repo().join("cadastro"), &mut arqs);
    assert!(arqs.len() > 20, "poucos JSON no cadastro: {}", arqs.len());
    for arq in arqs {
        let original = std::fs::read_to_string(&arq).unwrap().replace("\r\n", "\n");
        let original = original.trim_start_matches('\u{feff}');
        let dados = json::ler(&arq).unwrap();
        assert_eq!(
            json::texto(&dados),
            original,
            "{} mudaria ao ser gravado pelo Rust",
            arq.display()
        );
    }
}

#[test]
fn gravar_troca_pelo_tmp() {
    let dir = std::env::temp_dir().join(format!("nucleo-teste-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arq = dir.join("a.json");
    let dados = serde_json::json!({"nome": "Perrone Móveis", "automacoes": [], "x": {}});
    json::gravar(&arq, &dados).unwrap();
    assert_eq!(
        std::fs::read_to_string(&arq).unwrap(),
        "{\n \"nome\": \"Perrone Móveis\",\n \"automacoes\": [],\n \"x\": {}\n}\n"
    );
    assert!(!dir.join("a.json.tmp").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Mesmas empresas e na mesma ordem que `cadastro.empresas()` (sem o `_modelo`).
#[test]
fn empresas_do_cadastro() {
    let (lista, erros) = empresas::listar(&gravado::repo());
    assert!(erros.is_empty(), "{erros:?}");
    let ids: Vec<_> = lista.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        ["cd_produtos", "gabardine", "perrone_moveis", "tecmobil"]
    );
    let teb = &lista[3];
    assert_eq!(teb.nome, "Tecmobil");
    assert!(teb.automacoes.contains(&"servicos_tomados".to_string()));
}

/// Dados de empresa não voltam para o repo: no `cadastro/empresas/` dele, o git só guarda o `_modelo`.
#[test]
fn repo_sem_dados_de_empresa() {
    let saida = std::process::Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--",
            "cadastro/empresas",
            "*_historico.json",
        ])
        .current_dir(repo())
        .output();
    let Ok(saida) = saida.map(|s| String::from_utf8_lossy(&s.stdout).into_owned()) else {
        return; // sem git no PATH
    };
    let sobra: Vec<_> = saida
        .split('\0')
        .filter(|a| !a.is_empty() && !a.starts_with("cadastro/empresas/_modelo/"))
        .filter(|a| !a.starts_with("nativo/crates/"))
        .collect();
    assert!(sobra.is_empty(), "dados de empresa no repo: {sobra:?}");
}
