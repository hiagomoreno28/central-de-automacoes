//! A lógica da Central nativa tem de sair igual à do `central_automacoes.py`: catálogo, `central.json`
//! (validação, limpeza e gravação), empresas juntadas, argumentos de cada automação e o histórico de
//! aberturas. Roda o Python de verdade (`paridade_central.py`): precisa de `python3` ou `python` no PATH.

use chrono::NaiveDateTime;
use nucleo::central::{self, Empresa};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Raiz do repo sem `..` (o Python recebe o mesmo caminho e os caminhos montados saem iguais).
/// O repo como o Python o viu na gravação (dados congelados em `crates/gravado/repo/`).
fn repo() -> PathBuf {
    gravado::repo()
}

/// Automações que entraram no catálogo depois da última gravação do Python (06/12/2026): o Python nunca as viu,
/// então ficam fora da comparação (catálogo, argumentos, históricos, Home). Automação nova entra aqui.
const DEPOIS_DO_PYTHON: &[&str] = &["conferencia_xml", "conciliacao_cartoes"];

/// O catálogo de hoje sem as automações de depois do Python.
fn sem_as_novas(mut cat: serde_json::Map<String, Value>) -> serde_json::Map<String, Value> {
    for id in DEPOIS_DO_PYTHON {
        cat.shift_remove(*id);
    }
    cat
}

fn python(casos: &Path, trabalho: &Path) -> Value {
    let saida = gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        "central/casos",
        "tests/paridade_central.py",
    )
    .arg(repo())
    .arg(casos)
    .arg(trabalho)
    .saida();
    serde_json::from_slice(&saida).unwrap()
}

fn casos(trabalho: &Path) -> Value {
    let pasta = trabalho.display().to_string();
    let validar = json!([
        [],
        {"empresas": []},
        {"automacoes": [], "empresas": []},
        {"automacoes": {}, "empresas": {}},
        {"automacoes": {"folha": 3}, "empresas": []},
        {"automacoes": {"folha": {"exe": "x.exe"}}, "empresas": []},
        {"automacoes": {"folha": {"nome": 1}}, "empresas": []},
        {"automacoes": {"nova": {"nome": "Nova"}}, "empresas": []},
        {"automacoes": {"nova": {"nome": "Nova", "pasta": "Nova"}}, "empresas": []},
        {"automacoes": {}, "empresas": ["x"]},
        {"automacoes": {}, "empresas": [{"nome": "A"}, {"pasta": "p"}]},
        {"automacoes": {}, "empresas": [{"nome": "A", "automacoes": "folha"}]},
        {"automacoes": {}, "empresas": [{"nome": "A", "nomes": []}]},
        {"automacoes": {}, "empresas": [{"nome": "A", "automacoes": null}]},
        {"automacoes": {}, "empresas": [{"nome": "A", "pasta": 3}]},
        {"automacoes": {}, "empresas": [{"nome": "A", "pasta": "C:/x", "automacoes": ["folha"], "nomes": {}}]},
    ]);
    let carregar = json!([
        null,
        "{\"automacoes\": {}, \"empresas\": []}",
        "\u{feff}{\"empresas\": [{\"nome\": \"Ação\"}]}",
        "{}",
        "[]",
        "{ quebrado",
        "{\"automacoes\": {\"folha\": {\"nome\": \"Relatórios da Folha\", \"pasta\": \"Folha\", \"exe\": \"Outro.exe\"}, \"estoque\": {\"nome\": \"Estoque\", \"area\": \"Contábil\"}, \"nova\": {\"nome\": \"Nova\", \"pasta\": \"Nova\"}, \"efd_icms\": {\"historico\": null, \"extra\": null}}, \"empresas\": []}",
        "{\"automacoes\": {\"folha\": {\"exe\": \"Outro.exe\"}}, \"empresas\": [], \"abas\": false}",
    ]);
    let cfg = json!({
        "automacoes": {"folha": {"exe": "Outro.exe"}, "sem_pasta": {"nome": "Sem Pasta", "pasta": "Não existe"}},
        "empresas": [
            {"nome": "  TECMOBIL  ", "automacoes": ["folha"]},
            {"nome": "Perrone  moveis", "automacoes": ["folha"]},
            {"nome": "Perrone Móveis Filial", "automacoes": ["folha"]},
            {"nome": "Só do Central", "pasta": pasta, "automacoes": ["estoque", "folha"],
             "nomes": {"estoque": "SÓ DO CENTRAL LTDA"}},
            {"nome": "Sem pasta", "pasta": "C:/não/existe"},
        ],
    });
    let registros = json!([
        "",
        "[1, 2]",
        "{\"registros\": {\"a\": 1}}",
        "{\"registros\": [1, {\"automacao\": \"folha\"}, {\"automacao\": \"folha\", \"empresa\": \"X\", \"quando\": \"2026-10-01 08:00\", \"obs\": \"ç\"}]}",
    ]);
    let mut usos: Vec<Value> = (0..1003)
        .map(|i| {
            json!([
                "estoque",
                format!("Empresa {}", i % 7),
                format!("2026-10-{:02} {:02}:{:02}:30", 1 + i % 28, i % 24, i % 60)
            ])
        })
        .collect();
    usos.push(json!(["folha", "Perrone Móveis", "2026-11-05 09:07:59"]));
    // Home: aberturas de vários meses (e lixo), históricos de mentira por cima dos do repo
    let registros_home = json!({"registros": [
        {"automacao": "estoque", "empresa": "Perrone Móveis", "quando": "2026-10-03 09:00"},
        {"automacao": "folha", "empresa": "Só do Central", "quando": "2026-10-31 23:59"},
        {"automacao": "folha", "empresa": "Só do Central", "quando": "2026-11-01 00:00"},
        {"automacao": "rj", "empresa": "Tecmobil", "quando": "2026-01-15 10:00"},
        {"automacao": "estoque", "empresa": "Perrone Móveis", "quando": "2026-10-20 14:30"},
        {"automacao": "efd_icms", "empresa": "Tecmobil", "quando": "ontem"},
        {"automacao": "efd_icms", "empresa": "Tecmobil", "quando": 5},
        {"automacao": "nada", "empresa": "Tecmobil", "quando": "2026-10-02 08:00"},
    ]})
    .to_string();
    json!({"base": repo().display().to_string(), "validar": validar, "carregar": carregar, "cfg": cfg,
           "registros": registros, "usos": usos,
           "dias": ["2026-10-26", "2026-01-01", "2026-12-31", "2027-02-28"],
           "mudancas": [["09/2026", -1], ["09/2026", 1], ["01/2026", -1], ["12/2026", 1], ["01/2026", -13], ["06/2026", 30]],
           "competencias": ["09/2026", "10/2026", "12/2025", "08/2026"],
           "historicos_extra": {
               "estoque": {"SO DO CENTRAL LTDA - matriz": {"09/2026": {}}, "Outra": {"09/2026": {}}, "lixo": 3},
               "folha": {"só do central": {"08/2026": 1}},
           },
           "registros_home": registros_home,
           "validacao_extra": "\n== Empresa (com) parênteses (x)\n  !!  folha\n   !!estoque  \n  OK  rj\n",
           "nomes": ["Cd Produtos (Norte Supermercados)", "(Só parênteses)", "  Tecmobil  ", "Sem"]})
}

fn empresa_json(e: &Empresa) -> Value {
    json!({"nome": e.nome, "pasta": e.pasta, "automacoes": e.automacoes, "nomes": e.nomes,
           "cadastro": e.cadastro.as_ref().map(|p| p.display().to_string())})
}

fn rust(casos: &Value, trabalho: &Path) -> Value {
    let base = repo();
    let validar: Vec<Value> = casos["validar"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            central::validar_cfg(c)
                .err()
                .map_or(Value::Null, Value::from)
        })
        .collect();
    let mut carregar = Vec::new();
    for (i, texto) in casos["carregar"].as_array().unwrap().iter().enumerate() {
        let arq = trabalho.join(format!("central_{i}.json"));
        if let Some(t) = texto.as_str() {
            std::fs::write(&arq, t).unwrap();
        }
        let mut r = match central::carregar_cfg(&arq) {
            Ok(cfg) => json!({ "cfg": cfg }),
            Err(central::Erro::Json(_)) => json!({"erro": "json"}),
            Err(e) => json!({"erro": e.to_string()}),
        };
        r["arquivo"] = std::fs::read_to_string(&arq).map_or(Value::Null, Value::from);
        carregar.push(r);
    }

    let cfg = &casos["cfg"];
    let cat = sem_as_novas(central::catalogo(cfg));
    let (do_cadastro, erros) = central::empresas_do_cadastro(&base, &cat);
    assert!(erros.is_empty(), "{erros:?}");
    let empresas = central::juntar_empresas(do_cadastro, central::empresas_do_central(cfg));
    let mut ids: Vec<&String> = cat.keys().collect();
    ids.sort();
    let mut argumentos = Vec::new();
    for e in &empresas {
        for id in &ids {
            argumentos.push(match central::argumentos(&base, id, &cat[*id], e) {
                Ok((args, pasta)) => json!({"args": args, "pasta": pasta.display().to_string()}),
                Err(erro) => json!({ "erro": erro }),
            });
        }
    }

    let hist = trabalho.join("central_historico.json");
    let mut registros = Vec::new();
    for texto in casos["registros"].as_array().unwrap() {
        std::fs::write(&hist, texto.as_str().unwrap()).unwrap();
        registros.push(central::registros(&hist));
    }
    std::fs::remove_file(&hist).unwrap();
    for uso in casos["usos"].as_array().unwrap() {
        let quando =
            NaiveDateTime::parse_from_str(uso[2].as_str().unwrap(), "%Y-%m-%d %H:%M:%S").unwrap();
        central::registrar_uso(
            &hist,
            uso[0].as_str().unwrap(),
            uso[1].as_str().unwrap(),
            quando,
        )
        .unwrap();
    }

    let historico = std::fs::read_to_string(&hist).unwrap();

    // Home
    let dias: Vec<String> = casos["dias"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            central::competencia_do_dia(
                chrono::NaiveDate::parse_from_str(d.as_str().unwrap(), "%Y-%m-%d").unwrap(),
            )
        })
        .collect();
    let mudancas: Vec<String> = casos["mudancas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| central::mudar_competencia(m[0].as_str().unwrap(), m[1].as_i64().unwrap() as i32))
        .collect();
    let mut historicos = serde_json::Map::new();
    for (k, a) in &cat {
        historicos.insert(k.clone(), Value::Object(central::historico_da(&base, a)));
    }
    let historicos_repo = historicos.clone();
    for (k, v) in casos["historicos_extra"].as_object().unwrap() {
        historicos.insert(k.clone(), v.clone());
    }
    std::fs::write(&hist, casos["registros_home"].as_str().unwrap()).unwrap();
    let regs = central::registros(&hist);
    let mut situacao = serde_json::Map::new();
    for comp in casos["competencias"].as_array().unwrap() {
        let comp = comp.as_str().unwrap();
        situacao.insert(
            comp.into(),
            Value::Object(central::situacao(&empresas, &cat, comp, &regs, &historicos)),
        );
    }
    let recentes: Vec<Value> = [1, 3, 8]
        .iter()
        .map(|&n| {
            let l: Vec<Value> = central::recentes(&regs, n)
                .into_iter()
                .map(|(a, e, q)| json!([a, e, q]))
                .collect();
            json!(l)
        })
        .collect();
    let cad = nucleo::cadastro::Cadastro::da_raiz(&base);
    let (todas, _) = cad.empresas();
    let refs: Vec<_> = todas.iter().collect();
    let (validacao, _) = nucleo::cadastro::texto_validacao(&cad, &refs).unwrap();
    let pendencias: Vec<Value> =
        central::pendencias(&(validacao + casos["validacao_extra"].as_str().unwrap()))
            .into_iter()
            .map(|(e, a)| json!([e, a]))
            .collect();
    let nomes: Vec<&str> = casos["nomes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| central::nome_curto(n.as_str().unwrap()))
        .collect();

    json!({
        "competencia_do_dia": dias,
        "mudar_competencia": mudancas,
        "historicos": historicos_repo,
        "situacao": situacao,
        "recentes": recentes,
        "pendencias": pendencias,
        "nome_curto": nomes,
        "catalogo": catalogo_como_era(),
        "areas": central::AREAS,
        "max": central::MAX_REGISTROS,
        "validar": validar,
        "carregar": carregar,
        "catalogo_cfg": cat,
        "empresas": empresas.iter().map(empresa_json).collect::<Vec<_>>(),
        "argumentos": argumentos,
        "registros": registros,
        "historico": historico,
    })
}

/// O texto do `catalogo.json` como o Python leu (sem as automações de depois dele).
fn catalogo_como_era() -> String {
    // o checkout no Windows (text=auto) pode trazer o arquivo com CRLF; o conteúdo é o que conta
    let texto = include_str!("../src/catalogo.json").replace("\r\n", "\n");
    if DEPOIS_DO_PYTHON.is_empty() {
        return texto;
    }
    let cat: serde_json::Map<String, Value> = serde_json::from_str(&texto).unwrap();
    let t = nucleo::json::texto(&Value::Object(sem_as_novas(cat)));
    if texto.ends_with('\n') {
        t
    } else {
        t.trim_end_matches('\n').to_string()
    }
}

#[test]
fn central_igual_ao_python() {
    let raiz = std::env::temp_dir().join(format!("paridade-central-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let (tpy, trs) = (raiz.join("python"), raiz.join("rust"));
    std::fs::create_dir_all(&tpy).unwrap();
    std::fs::create_dir_all(&trs).unwrap();
    // a pasta da empresa "Só do Central" tem de existir para os dois lados: usa a do Python
    let c = casos(&tpy);
    let arq = raiz.join("casos.json");
    std::fs::write(&arq, c.to_string()).unwrap();
    let py = python(&arq, &tpy);
    let rs = rust(&c, &trs);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        // para olhar os dois lados à mão: PARIDADE_GUARDAR=pasta cargo test
        std::fs::write(Path::new(&dir).join("central_python.json"), py.to_string()).unwrap();
        std::fs::write(Path::new(&dir).join("central_rust.json"), rs.to_string()).unwrap();
    }
    for (k, v) in rs.as_object().unwrap() {
        assert_eq!(
            &py[k],
            v,
            "Rust e Python divergem em \"{k}\":\npython: {}\nrust:   {}",
            serde_json::to_string_pretty(&py[k]).unwrap(),
            serde_json::to_string_pretty(v).unwrap()
        );
    }
    assert_eq!(py.as_object().unwrap().len(), rs.as_object().unwrap().len());
    std::fs::remove_dir_all(&raiz).unwrap();
}
