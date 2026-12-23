//! A RJ em Rust tem de dar o mesmo que o `Recuperação Judicial/automacao_rj.py`: nomes, parcelas, CSVs lidos e
//! gravados, a planilha PRJ (pastas do mês, colunas, credores pagos), avisos, linhas e totais do TXT, tabela do
//! histórico, texto do "Simular" e da confirmação, e o TXT, os CSVs e o `rj_historico.json` gravados byte a byte.
//! Roda o Python de verdade (`paridade_rj.py`, que também escreve as planilhas com o openpyxl) nos mesmos casos.

use automacoes::rj::{self as r, Linha};
use serde_json::{json, Value};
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

fn casos(base: &Path) -> Value {
    let b = json!({"pasta_base": "clientes/cr", "arquivo_contas": "credores.csv", "arquivo_desagio": "desagio.csv"});
    let com = |extra: Value| {
        let mut e = b.clone();
        for (k, v) in extra.as_object().unwrap() {
            e[k] = v.clone();
        }
        e
    };
    let cr = "CD Produtos (Norte Supermercados)";
    let hist = json!({cr: {"08/2026": {"credores": 3, "total_pagamentos": 1500.5, "total_juros": 20, "total_desagio": 51445.98,
                                       "arquivo": "PRJ AGOSTO.xlsx", "gerado_em": "01/09/2026 08:00"},
                           "09/2026": {"credores": 4, "total_pagamentos": 0.0, "total_juros": 1234567.891, "total_desagio": 51445.98},
                           "12/2025": {"credores": 1, "total_pagamentos": 1, "total_juros": 2, "total_desagio": 3, "arquivo": "x", "gerado_em": "y"}},
                       "Outra": {"09/2026": {"credores": 1, "total_pagamentos": 1, "total_juros": 1, "total_desagio": 1}}});
    let apurar =
        |comp: &str, emp: Value| json!({"empresa": cr, "comp": comp, "emp": emp, "hist": {}});
    let lista = vec![
        json!({"empresa": cr, "comp": "09/2026", "emp": b, "hist": hist}),
        json!({"empresa": cr, "comp": "10/2026", "emp": b, "hist": hist, "gravar": "rj_historico.json"}),
        json!({"empresa": cr, "comp": "10/2026", "emp": b, "hist": {}, "gravar": "rj_historico.json"}),
        apurar("01/2027", b.clone()),
        apurar("08/2026", b.clone()),
        apurar("11/2026", b.clone()),
        apurar("12/2026", b.clone()),
        apurar("03/2026", b.clone()),
        apurar("02/2028", b.clone()),
        apurar("07/2026", b.clone()),
        apurar("06/2026", b.clone()),
        apurar(
            "05/2026",
            com(json!({"arquivo_contas": "credores_1252.csv"})),
        ),
        apurar("05/2026", b.clone()),
        apurar("04/2026", b.clone()),
        json!({"empresa": cr, "comp": "01/2027", "hist": {}, "gravar": "hist2.json",
               "emp": com(json!({"arquivo_contas": "credores_1252.csv", "arquivo_desagio": "desagio_fim.csv",
                                 "historico_desagio": "PARC {parcela} DE {total} {{RJ}}"}))}),
        apurar("09/2026", com(json!({"conta_juros": ""}))),
        apurar(
            "09/2026",
            com(json!({"contas_pagamento": {"CAIXA": "  ", "PIX": "9"}})),
        ),
        apurar(
            "09/2026",
            com(json!({"contas_pagamento": {"Pix 95678-9": "1234"}})),
        ),
        apurar("09/2026", com(json!({"arquivo_contas": "nao_existe.csv"}))),
        apurar("13/2026", b.clone()),
        apurar("09/2026", com(json!({"arquivo_desagio": ""}))),
        apurar("09/2026", com(json!({"pasta_base": "clientes/nada"}))),
    ];
    let csvs: Vec<String> = [
        "csv/simples.csv",
        "csv/aspas.csv",
        "csv/curta.csv",
        "csv/cr.csv",
        "csv/vazio.csv",
        "csv/so_cabecalho.csv",
        "csv/aberta.csv",
        "credores_1252.csv",
        "desagio_fim.csv",
        "invalido.csv",
        "nao_existe.csv",
    ]
    .iter()
    .map(|n| format!("empresas/{n}"))
    .collect();
    json!({
        "base": base,
        "empresas": "empresas",
        "textos": ["  Antônio   Marcos\tCamargo ", "BER€OS", "ﬁ ß", "87º", "parc 12 de 240", "", "x", "Ação Ç",
                   "\u{1c}a\u{1f}", "Pix 95678-9", "１２ ab"],
        "meses": [["09/2026", "10/2026"], ["12/2025", "01/2026"], ["10/2026", "09/2026"], ["09/2026", "09/2026"],
                  [" 9/2026", "01/2027"]],
        "comps": ["09/2026", "13/2026", "9/2026", "00/2026", "09/26", "09/2026 ", "12/1999"],
        "pedidas": [[[cr], "Cd Produtos (Norte Supermercados)"], [[cr], "cd produtos"], [[cr, "Outra"], "Tecmobil"]],
        "parcelas": [
            [{"PARCELA": "87", "MES_REF": "09/2026"}, "10/2026", "X", null],
            [{"PARCELA": "87", "MES_REF": "09/2026"}, "12/2026", "X", 5],
            [{"PARCELA": " 87 ", "MES_REF": " 09/2026 "}, "09/2026", "X", null],
            [{"PARCELA": "87", "MES_REF": "09/2026"}, "07/2026", "X", null],
            [{"PARCELA": "", "MES_REF": ""}, "09/2026", "X", 3],
            [{"PARCELA": null, "MES_REF": "09/2026"}, "09/2026", "X", null],
            [{"PARCELA": "5"}, "09/2026", "X", 7],
            [{"PARCELA": "1", "MES_REF": "09/2026"}, "01/2026", "X", null],
            [{}, "09/2026", "Y", null]
        ],
        "csv": csvs,
        "apurar": lista,
    })
}

fn linhas(l: &[Linha]) -> Value {
    l.iter()
        .map(|d| d.0.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>())
        .collect()
}

fn apuracao(a: &r::Apuracao) -> Value {
    json!({"arquivo": a.arquivo, "saida": a.saida, "credores": a.credores, "pgtos": a.pgtos, "juros": a.juros,
           "desagio": a.desagio, "tot_pgto": a.tot_pgto, "tot_juros": a.tot_juros, "tot_desagio": a.tot_desagio,
           "contas_csv": linhas(&a.contas_csv), "desagio_csv": linhas(&a.desagio_csv), "avisos": a.avisos,
           "txt": r::montar_txt(a)})
}

fn tenta<T: Into<Value>>(x: Result<T, r::Erro>) -> Value {
    match x {
        Ok(v) => json!({"ok": v.into()}),
        Err(e) => json!({"erro": e.0}),
    }
}

fn textos(v: &Value) -> Vec<&str> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect()
}

fn rust(casos: &Value) -> Value {
    let empresas = casos["empresas"].as_str().unwrap();
    let mut saida = json!({});
    saida["normalizar"] = json!(textos(&casos["textos"])
        .iter()
        .map(|t| r::normalizar(t))
        .collect::<Vec<_>>());
    saida["num_parcela"] = json!(textos(&casos["textos"])
        .iter()
        .map(|t| r::num_parcela(t))
        .collect::<Vec<_>>());
    saida["meses_entre"] = casos["meses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            json!(r::meses_entre(
                m[0].as_str().unwrap(),
                m[1].as_str().unwrap()
            ))
        })
        .collect();
    saida["validar_comp"] = textos(&casos["comps"])
        .iter()
        .map(|c| tenta(r::validar_comp(c).map(|_| Value::Null)))
        .collect();
    saida["pedidas"] = casos["pedidas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let nomes: Vec<String> = serde_json::from_value(p[0].clone()).unwrap();
            json!(r::empresas_pedidas(&nomes, p[1].as_str().unwrap()))
        })
        .collect();
    saida["parcelas"] = casos["parcelas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let mut cad = Linha(
                p[0].as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_str().map(String::from)))
                    .collect(),
            );
            let res = r::avancar_parcela(
                &mut cad,
                p[1].as_str().unwrap(),
                p[2].as_str().unwrap(),
                p[3].as_i64(),
            );
            json!({"r": match res { Ok((n, av)) => json!([n, av]), Err(e) => json!(e.0) },
                   "cad": cad.0.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()})
        })
        .collect();
    std::fs::create_dir_all("csv_gravado").unwrap();
    saida["csv"] = textos(&casos["csv"])
        .iter()
        .map(|n| match r::ler_csv(&automacoes::caminho::normal(n)) {
            Ok(l) => {
                if let Some(p) = l.first() {
                    let nome = automacoes::caminho::nome(n);
                    r::salvar_csv(
                        &automacoes::caminho::juntar("csv_gravado", &[&nome]),
                        &p.campos(),
                        &l,
                    )
                    .unwrap();
                }
                json!({"ok": linhas(&l)})
            }
            Err(e) => json!({"erro": e.0}),
        })
        .collect();
    let (emps, _) = r::empresas_do_cadastro(Path::new(casos["base"].as_str().unwrap()), empresas);
    saida["empresas"] = json!(emps);

    let mut lista = Vec::new();
    for c in casos["apurar"].as_array().unwrap() {
        let mut emp = emps
            .iter()
            .find(|x| x["nome"] == c["empresa"])
            .unwrap()
            .clone();
        for (k, v) in c["emp"].as_object().unwrap() {
            emp[k] = v.clone();
        }
        let comp = c["comp"].as_str().unwrap();
        let a = r::apurar(&emp, comp, empresas);
        let mut item = json!({
            "r": match &a { Ok(a) => apuracao(a), Err(e) => json!({"erro": e.0}) },
            "historico": r::linhas_historico(&emp, &c["hist"]),
        });
        if let Ok(a) = &a {
            item["simulacao"] = json!(r::texto_simulacao(&emp, comp, a));
            item["pergunta"] = json!(r::pergunta_gerar(&emp, comp, a));
            if let Some(arq) = c.get("gravar").and_then(Value::as_str) {
                let mut hist = c["hist"].clone();
                item["gravado"] = match r::gravar(
                    &emp,
                    comp,
                    a,
                    empresas,
                    &mut hist,
                    Path::new(arq),
                    "26/10/2026 10:00",
                ) {
                    Ok(s) => json!(s),
                    Err(e) => json!({"erro": e.0}),
                };
                item["pergunta_depois"] = json!(r::pergunta_gerar(&emp, comp, a));
                item["historico_depois"] = json!(r::linhas_historico(&emp, &hist));
            }
        }
        lista.push(item);
    }
    saida["apurar"] = json!(lista);
    saida
}

/// Roda o script de teste (ou repete a gravação dele, ver o crate `gravado`); `nome` identifica a chamada.
fn rodar_python(nome: &str, args: &[&std::ffi::OsStr], trabalho: &Path) -> Vec<u8> {
    gravado::python(env!("CARGO_MANIFEST_DIR"), nome, "tests/paridade_rj.py")
        .args(args)
        .pasta(trabalho)
        .saida()
}

/// Arquivos de uma pasta (caminho relativo -> conteúdo); no `.json` o Python grava CRLF no Windows.
fn arvore(pasta: &Path, base: &Path, saida: &mut Vec<(String, String)>) {
    let mut itens: Vec<_> = std::fs::read_dir(pasta).unwrap().flatten().collect();
    itens.sort_by_key(|d| d.file_name());
    for d in itens {
        if d.path().is_dir() {
            arvore(&d.path(), base, saida);
        } else {
            let rel = d
                .path()
                .strip_prefix(base)
                .unwrap()
                .display()
                .to_string()
                .replace('\\', "/");
            let mut t = String::from_utf8_lossy(&std::fs::read(d.path()).unwrap()).into_owned();
            if rel.ends_with(".json") {
                t = t.replace("\r\n", "\n");
            }
            saida.push((rel, t));
        }
    }
}

fn mostrar(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap()
}

#[test]
fn rj_igual_ao_python() {
    // caminho longo da pasta temporária (no Windows ela vem como RUNNER~1, e o Python resolve o nome longo)
    let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let temp = PathBuf::from(
        temp.display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_string(),
    );
    let raiz = temp.join(format!("paridade-rj-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let base = raiz.join("base");
    copiar(&repo().join("cadastro"), &base.join("cadastro"));
    // planilhas e CSVs feitos uma vez só (o .xlsx guarda a hora em que foi salvo) e copiados para os dois lados
    let modelo = raiz.join("modelo");
    std::fs::create_dir_all(&modelo).unwrap();
    rodar_python(
        "rj/preparar",
        &["preparar".as_ref(), modelo.as_os_str(), repo().as_os_str()],
        &raiz,
    );
    let (tpy, trs) = (raiz.join("python"), raiz.join("rust"));
    copiar(&modelo, &tpy);
    copiar(&modelo, &trs);
    let c = casos(&base);
    let arq = raiz.join("casos.json");
    std::fs::write(&arq, c.to_string()).unwrap();
    let py: Value = serde_json::from_slice(&rodar_python(
        "rj/casos",
        &[repo().as_os_str(), arq.as_os_str()],
        &tpy,
    ))
    .unwrap();
    // os caminhos relativos (planilhas, CSVs, TXT e histórico) ficam na pasta de trabalho, como os do Python
    std::env::set_current_dir(&trs).unwrap();
    let rs = rust(&c);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(Path::new(&dir).join("rj_python.json"), mostrar(&py)).unwrap();
        std::fs::write(Path::new(&dir).join("rj_rust.json"), mostrar(&rs)).unwrap();
    }
    for k in [
        "normalizar",
        "num_parcela",
        "meses_entre",
        "validar_comp",
        "pedidas",
        "parcelas",
        "csv",
        "empresas",
    ] {
        assert_eq!(
            py[k],
            rs[k],
            "{k}:\n{}\n---\n{}",
            mostrar(&py[k]),
            mostrar(&rs[k])
        );
    }
    let (pa, ra) = (
        py["apurar"].as_array().unwrap(),
        rs["apurar"].as_array().unwrap(),
    );
    assert_eq!(pa.len(), ra.len());
    for (i, (p, q)) in pa.iter().zip(ra).enumerate() {
        assert_eq!(
            p,
            q,
            "caso {i} ({}):\n{}\n---\n{}",
            c["apurar"][i]["comp"],
            mostrar(p),
            mostrar(q)
        );
    }
    let (mut ap, mut ar) = (Vec::new(), Vec::new());
    arvore(&tpy, &tpy, &mut ap);
    arvore(&trs, &trs, &mut ar);
    let nomes = |a: &[(String, String)]| a.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
    assert_eq!(nomes(&ap), nomes(&ar));
    for (x, y) in ap.iter().zip(&ar) {
        assert_eq!(x, y, "arquivo {}", x.0);
    }
    std::env::set_current_dir(std::env::temp_dir()).unwrap();
    let _ = std::fs::remove_dir_all(&raiz);
}
