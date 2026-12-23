//! Os Relatórios da Folha em Rust têm de dar o mesmo que o `Folha/automacao_dominio_folha.py`: receitas de fábrica
//! e o `receitas.json` criado, a lista de empresas (`empresas.json` + nomes no F8 do cadastro), o que fica marcado
//! ao abrir, as variáveis e o `str.format` (com os erros), as esperas, e o registro inteiro do "Iniciar" com um
//! robô de mentira que falha nos passos pedidos; e o `empresas.json` e o `calibracao.json` gravados byte a byte.
//! Roda o Python de verdade (`paridade_folha.py`) sobre os mesmos casos, cada lado na sua cópia do cadastro.

use automacoes::folha as f;
use serde_json::{json, Map, Value};
use std::cell::Cell;
use std::path::{Path, PathBuf};

/// O repo como o Python o viu na gravação (dados congelados em `crates/gravado/repo/`).
fn repo() -> PathBuf {
    gravado::repo()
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

/// Uma cópia do cadastro com as pastas da Folha de cada caso.
fn preparar(raiz: &Path) {
    copiar(&repo().join("cadastro"), &raiz.join("cadastro"));
    std::fs::write(
        raiz.join("cadastro/empresas/tecmobil/folha.json"),
        r#"{"relatorios_fora": ["RELAÇÃO DE FÉRIAS", "Não existe"]}"#,
    )
    .unwrap();
    for p in [
        "Folha",
        "FolhaVazia",
        "FolhaQuebrada",
        "FolhaNova",
        "FolhaSalvar",
    ] {
        std::fs::create_dir_all(raiz.join(p)).unwrap();
    }
    std::fs::write(
        raiz.join("Folha/empresas.json"),
        r#"{"empresas": ["Tecmobil", "outra empresa", "CD PRODUTOS 1 MATRIZ", "perrone moveis"], "marcadas": ["outra empresa", "não existe", "outra empresa"]}"#,
    )
    .unwrap();
    std::fs::write(raiz.join("FolhaQuebrada/empresas.json"), "{").unwrap();
}

fn casos(fora: &Path) -> Value {
    let todos = json!([
        "Resumo da Folha",
        "Relação de Férias",
        "Relação de Rescisões",
        "Relação da Folha"
    ]);
    let minhas = json!({"Com comentário": [{"acao": "comentario", "valor": "TODO {empresa}"},
                                           {"acao": "tecla", "valor": "{nada}"}],
                        "Vazia": [], "Outra": [{"acao": "escrever", "valor": "{data_final}"}]});
    let ctx = json!({"empresa": "X", "n": "1"});
    json!({
        "bases_empresas": ["Folha", "FolhaVazia", "FolhaQuebrada", fora],
        "selecao": [
            {"base": "Folha", "pedida": null},
            {"base": "Folha", "pedida": "Cd Produtos"},
            {"base": "Folha", "pedida": "tecmobil"},
            {"base": "Folha", "pedida": "Perrone Móveis"},
            {"base": "Folha", "pedida": "outra"},
            {"base": "Folha", "pedida": "Ninguém"},
            {"base": "Folha", "pedida": ""},
            {"base": "FolhaVazia", "pedida": "Tecmobil", "receitas": minhas},
            {"base": fora, "pedida": "Tecmobil"}
        ],
        "achar": [
            [["Tecmobil", "CD PRODUTOS 1 MATRIZ"], "cd produtos"],
            [["CD PRODUTOS", "Cd Produtos 1 Matriz"], "cd produtos 1"],
            [["perrone moveis"], "Perrone Móveis"],
            [["CD-PRODUTOS (matriz)"], "cd produtos matriz"],
            [["ﬁlial Ação"], "FILIAL acao"],
            [["Tecmobil"], "Perrone"],
            [[], "x"],
            [["abc"], ""]
        ],
        "validar": [
            [[], ["a"], "09/2026"], [["a"], [], "09/2026"], [["a"], ["b"], "9/2026"], [["a"], ["b"], "13/2026"],
            [["a"], ["b"], "00/2026"], [["a"], ["b"], "09/2026 "], [["a"], ["b"], "09/26"], [["a"], ["b"], "12/2026"],
            [["a"], ["b"], "01/٢٠٢٦"]
        ],
        "contexto": [
            ["CD PRODUTOS 1 MATRIZ", "Resumo da Folha", "09/2026", "C:/Folha"],
            ["a/b:c*?\"<>|\\d", "Rel/x", "02/2024", ""],
            ["x", "y", "02/2023", "pasta//sub/./"],
            ["Ação", "Férias", "12/2026", "/abs"],
            ["x", "y", "02/2000", "."],
            ["x", "y", "02/1900", "rel"]
        ],
        "texto_passo": [
            [{"acao": "tecla", "valor": "esc"}, ctx], [{"acao": "digitar", "valor": "{empresa}"}, ctx],
            [{"acao": "a", "valor": "{{lit}} {empresa}{n}"}, ctx], [{"acao": "a", "valor": "{nada}"}, ctx],
            [{"acao": "a", "valor": "a}b"}, ctx], [{"acao": "a", "valor": "a{"}, ctx], [{"acao": "a", "valor": "a{b"}, ctx],
            [{"acao": "a", "valor": "{}"}, ctx], [{"acao": "a", "valor": "{0}"}, ctx], [{"acao": "a", "valor": "{2}"}, ctx],
            [{"acao": "esperar", "valor": 35}, ctx], [{"acao": "esperar", "valor": 1.5}, ctx],
            [{"acao": "x", "valor": true}, ctx], [{"acao": "x", "valor": null}, ctx], [{"acao": "x"}, ctx],
            [{"valor": "x"}, ctx], [{"acao": "a", "valor": "}}{{"}, ctx], [{"acao": "a", "valor": "{empresa}}"}, ctx],
            [{"acao": "tecla", "valor": "esc"}, {}]
        ],
        "segundos": [
            [{}, "1"], [{}, "1.5"], [{}, " 2 "], [{}, "30"], [{"exato": true}, "6"], [{"exato": 0}, "6"], [{}, "29.9"],
            [{}, "abc"], [{}, "1_0"], [{}, "_1"], [{}, "1__0"], [{}, ""], [{}, "-1"], [{}, "1e1"], [{}, "+2"],
            [{}, ".5"], [{}, "5."], [{}, "1,5"], [{}, "it's"], [{"exato": "sim"}, "0.6"], [{}, "0.6"], [{}, "\t3\n"],
            [{}, "infinit"]
        ],
        "duracao": [0.0, 2.5, 59.9, 60.0, 61.5, 3599.99, 7322.0],
        "rodar": [
            {"emps": ["Tecmobil", "CD PRODUTOS 1 MATRIZ"], "rels": todos, "comp": "09/2026", "pasta": "C:/Folha", "falhas": {}},
            {"emps": ["Tecmobil", "CD PRODUTOS 1 MATRIZ"], "rels": ["Resumo da Folha", "Relação de Férias"],
             "comp": "02/2024", "pasta": "C:/Folha",
             "falhas": {"5": "sem_dados", "20": "a janela de salvar não fechou (arquivo já existe ou outro aviso na tela)",
                        "40": "sem_dados", "41": "não deve chegar"}},
            {"emps": ["Tecmobil", "CD PRODUTOS 1 MATRIZ"], "rels": todos, "comp": "12/2026", "pasta": "", "falhas": {},
             "parar_em": 5},
            {"emps": ["Tecmobil", "CD PRODUTOS 1 MATRIZ"], "rels": ["Relação da Folha"], "comp": "01/2027", "pasta": "x",
             "falhas": {}, "parar_em": 26},
            {"emps": ["Ação / Teste", "outra"], "rels": ["Com comentário", "Vazia", "Inexistente", "Outra"],
             "comp": "02/2024", "pasta": "", "falhas": {"1": "erro no F8"}, "receitas": minhas}
        ],
        "salvar_empresas": [["b", "Ação", "a"], ["Ação"]],
        "calibracao": {"icone_pdf": [812, -15], "zé": [1, 2]}
    })
}

fn tenta<T: Into<Value>>(r: Result<T, String>) -> Value {
    match r {
        Ok(v) => json!({"ok": v.into()}),
        Err(e) => json!({"erro": e}),
    }
}

fn texto(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn lista(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| texto(x).to_string())
        .collect()
}

fn rust(raiz: &Path, casos: &Value) -> Value {
    let base = |p: &Value| raiz.join(texto(p));
    let mut saida = json!({"padrao": f::padrao(), "abrir": f::abrir(), "fator": f::FATOR_ESPERA});
    let nova = raiz.join("FolhaNova");
    saida["carregar"] = f::carregar(&nova).unwrap();
    saida["carregar_de_novo"] = f::carregar(&nova).unwrap();

    let mut empresas = Map::new();
    for p in casos["bases_empresas"].as_array().unwrap() {
        let (emps, mut marcadas) = f::carregar_empresas(&base(p));
        marcadas.sort();
        marcadas.dedup();
        empresas.insert(texto(p).into(), json!([emps, marcadas]));
    }
    saida["empresas"] = Value::Object(empresas);

    saida["selecao"] = casos["selecao"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let b = base(&c["base"]);
            let (emps, marcadas) = f::carregar_empresas(&b);
            let (sel, do_cad, aviso) =
                f::selecao_inicial(&b, &emps, &marcadas, c["pedida"].as_str());
            let receitas = c.get("receitas").cloned().unwrap_or_else(f::padrao);
            json!({"sel": sel, "do_cadastro": do_cad, "aviso": aviso,
                   "relatorios": f::relatorios_marcados(&receitas, do_cad.as_ref())})
        })
        .collect();
    saida["achar"] = casos["achar"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| json!(f::achar_empresa(&lista(&c[0]), texto(&c[1]))))
        .collect();
    saida["validar"] = casos["validar"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            json!(f::validar_inicio(
                &lista(&c[0]),
                &lista(&c[1]),
                texto(&c[2])
            ))
        })
        .collect();
    saida["contexto"] = casos["contexto"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            Value::Object(f::contexto(
                texto(&c[0]),
                texto(&c[1]),
                texto(&c[2]),
                texto(&c[3]),
            ))
        })
        .collect();
    saida["texto_passo"] = casos["texto_passo"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            tenta(f::texto_passo(&c[0], c[1].as_object().unwrap()).map(|(a, v)| json!([a, v])))
        })
        .collect();
    saida["segundos"] = casos["segundos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| tenta(f::segundos(&c[0], texto(&c[1]))))
        .collect();
    saida["duracao"] = casos["duracao"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!(f::duracao(t.as_f64().unwrap())))
        .collect();

    saida["rodar"] = casos["rodar"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let mut log = Vec::new();
            let (chamadas, checagens, mut agora) = (Cell::new(0), Cell::new(0), 0.0);
            let receitas = c.get("receitas").cloned().unwrap_or_else(f::padrao);
            let falhas = c["falhas"].clone();
            let parar_em = c.get("parar_em").and_then(Value::as_u64);
            f::rodar(
                &receitas,
                &lista(&c["emps"]),
                &lista(&c["rels"]),
                texto(&c["comp"]),
                texto(&c["pasta"]),
                &mut |_, _, _| {
                    let i = chamadas.get();
                    chamadas.set(i + 1);
                    match falhas.get(i.to_string()).and_then(Value::as_str) {
                        Some("sem_dados") => Err(f::Falha::SemDados),
                        Some(m) => Err(f::Falha::Erro(m.into())),
                        None => Ok(()),
                    }
                },
                &mut |m| log.push(m),
                &|| {
                    checagens.set(checagens.get() + 1);
                    parar_em.is_some_and(|n| checagens.get() >= n)
                },
                &mut || {
                    agora += 2.5;
                    agora
                },
            );
            json!(log)
        })
        .collect();

    let salvar = raiz.join("FolhaSalvar");
    let s = &casos["salvar_empresas"];
    f::salvar_empresas(&salvar, &lista(&s[0]), &lista(&s[1])).unwrap();
    f::gravar_calibracao(&salvar, casos["calibracao"].as_object().unwrap()).unwrap();
    saida
}

fn python(raiz: &Path, arq_casos: &Path) -> Value {
    let saida = gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        "folha/casos",
        "tests/paridade_folha.py",
    )
    .arg(repo())
    .arg(raiz)
    .arg(arq_casos)
    .sem_isolar()
    .saida();
    serde_json::from_slice(&saida).unwrap()
}

#[test]
fn folha_igual_ao_python() {
    let tmp = std::env::temp_dir().join(format!("paridade_folha_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let (lado_py, lado_rs, fora) = (
        tmp.join("py"),
        tmp.join("rs"),
        tmp.join("fora").join("Folha"),
    );
    preparar(&lado_py);
    preparar(&lado_rs);
    std::fs::create_dir_all(&fora).unwrap();
    let c = casos(&fora);
    let arq_casos = tmp.join("casos.json");
    std::fs::write(&arq_casos, c.to_string()).unwrap();

    let py = python(&lado_py, &arq_casos);
    let rs = rust(&lado_rs, &c);
    // os casos testam alguma coisa: registro inteiro, empresa do cadastro, relatório fora, erros do format
    assert!(py["rodar"][0].as_array().unwrap().len() > 100);
    assert_eq!(py["selecao"][1]["sel"], json!([2, 4]));
    assert_eq!(py["selecao"][2]["relatorios"], json!([0, 2, 3]));
    assert!(py["selecao"][5]["aviso"].is_string());
    assert_eq!(py["texto_passo"][3], json!({"erro": "'nada'"}));
    let rodar2 = py["rodar"][1].to_string();
    assert!(rodar2.contains("sem dados") && rodar2.contains("✖ ERRO"));
    for (k, v) in py.as_object().unwrap() {
        if let (Some(a), Some(b)) = (v.as_array(), rs[k].as_array()) {
            assert_eq!(a.len(), b.len(), "{k}: quantidade");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                assert_eq!(x, y, "{k}[{i}]");
            }
        }
        assert_eq!(v, &rs[k], "{k}");
    }
    for arq in [
        "FolhaNova/receitas.json",
        "FolhaSalvar/empresas.json",
        "FolhaSalvar/calibracao.json",
    ] {
        let (a, b) = (
            std::fs::read(lado_py.join(arq)).unwrap(),
            std::fs::read(lado_rs.join(arq)).unwrap(),
        );
        assert!(
            a == b,
            "{arq} diferente:\nPython: {}\nRust:   {}",
            String::from_utf8_lossy(&a),
            String::from_utf8_lossy(&b)
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
