//! Os históricos das automações não perdem o que outra aba gravou nem são regravados por cima quando ilegíveis.

use automacoes::{comum, conciliacao::pares, estoque};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn pasta(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hist_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn empresa(nome: &str, pasta: &Path) -> Value {
    json!({"nome": nome, "pasta": pasta.to_string_lossy(), "saida": format!("{{pasta_mes}}/{nome}.txt"),
           "inventarios": [{"id": "i", "nome": "Loja", "chave": format!("{nome} - Loja"), "filial": "1",
                            "lancamentos": [{"valor": "final", "dia": "ultimo", "debito": "1", "credito": "2",
                                             "historico": "APURACAO"}]}]})
}

/// O que a tela do Estoque faz no Gerar TXT, com a cópia do histórico que ela leu ao abrir.
fn gerar(arq: &Path, tela: &mut Value, emp: &Value) -> Result<String, String> {
    let dig = estoque::digitados_de(&json!({"i": {"inicial": 1.0, "final": 100.0}}));
    let r = estoque::apurar(emp, tela, "11/2026", &dig).unwrap();
    comum::com_historico(arq, tela, |h| {
        estoque::gravar(emp, "11/2026", &r, h, arq, "agora").map_err(|e| e.to_string())
    })
}

#[test]
fn duas_abas_abertas_guardam_as_duas_empresas() {
    let d = pasta("abas");
    let arq = d.join("estoque_historico.json");
    let mut aba_a = comum::carregar_historico(&arq).unwrap();
    let mut aba_b = aba_a.clone();
    gerar(&arq, &mut aba_a, &empresa("Tecmobil", &d)).unwrap();
    gerar(&arq, &mut aba_b, &empresa("Gabardine", &d)).unwrap();
    let fim = comum::carregar_historico(&arq).unwrap();
    assert_eq!(fim["Tecmobil - Loja"]["11/2026"]["estoque_final"], 100.0);
    assert_eq!(fim["Gabardine - Loja"]["11/2026"]["estoque_final"], 100.0);
    assert_eq!(aba_b, fim);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn historico_danificado_nao_e_regravado() {
    let d = pasta("ruim");
    let arq = d.join("estoque_historico.json");
    for ruim in ["{\"Tecmobil - Loja\": {", "", "[]"] {
        std::fs::write(&arq, ruim).unwrap();
        assert!(gerar(&arq, &mut json!({}), &empresa("Gabardine", &d)).is_err());
        assert!(comum::guardar_registro(&arq, "Gabardine", "11/2026", json!({})).is_err());
        assert!(pares::gravar(&arq, "k", &Default::default()).is_err());
        assert_eq!(std::fs::read_to_string(&arq).unwrap(), ruim);
    }
    // nem o TXT saiu
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn guardar_registro_so_mexe_na_empresa_e_no_mes() {
    let d = pasta("registro");
    let arq = d.join("h.json");
    // gravado com BOM (Bloco de Notas)
    std::fs::write(
        &arq,
        "\u{feff}{\"Tecmobil\": {\"10/2026\": 1}, \"Gabardine\": null}",
    )
    .unwrap();
    comum::guardar_registro(&arq, "Tecmobil", "11/2026", json!(2)).unwrap();
    comum::guardar_registro(&arq, "Gabardine", "11/2026", json!(3)).unwrap();
    assert_eq!(
        comum::carregar_historico(&arq).unwrap(),
        json!({"Tecmobil": {"10/2026": 1, "11/2026": 2}, "Gabardine": {"11/2026": 3}})
    );
    std::fs::remove_dir_all(d).unwrap();
}
