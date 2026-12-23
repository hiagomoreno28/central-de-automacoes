//! O Estoque em Rust tem de dar o mesmo que o `Estoque/automacao_estoque.py`: valores digitados, avisos, linhas e
//! TXT, campos e tabela do histórico, texto do "Simular" e da confirmação, e o TXT e o `estoque_historico.json`
//! gravados byte a byte. Roda o Python de verdade (`paridade_estoque.py`) sobre os mesmos casos.

use automacoes::estoque as e;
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
    let hist_cr = json!({"Cd Produtos - Agrolar": {"09/2026": {"estoque_inicial": 1.0, "estoque_final": 996843.82},
                                                   "08/2026": {"estoque_inicial": null, "estoque_final": 5.5, "gerado_em": "01/09/2026 08:00"}},
                         "Cd Produtos - Supermercado": {"10/2026": {"estoque_inicial": 7.0, "estoque_final": 2006238.23, "gerado_em": "x"}}});
    let hist_teb = json!({"Tecmobil - Matéria-prima": {"06/2026": {"estoque_inicial": 1.0, "estoque_final": 1379409.64}}});
    json!({
        "base": base,
        "valores": [0.0, 0.5, 1.0, 12.345, 1122893.24, -1234.5, 1000000000.005, 999.995, 0.125, 123456789012.34],
        "digitados": ["1.122.893,24", "1122893,24", "1122893.24", " R$ 10,5 ", "", "dez", "1,2,3", "-5", "1e3",
                      "0,125", "R$", "  12 345,67 ", "0,375", "1.5", "2,675", "\t9\n"],
        "meses": ["01/2027", "10/2026", "12/2026", "02/2000"],
        "comps": ["09/2026", "13/2026", "9/2026", "00/2026", "09/26", "09/2026 ", "12/1999"],
        "pedidas": [[["Cd Produtos - Agrolar", "Cd Produtos - Supermercado", "Tecmobil - Matéria-prima", "Tecmobil - Produto Acabado"], "Tecmobil"],
                    [["Cd Produtos", "Tecmobil"], "cd produtos"], [["CD Produtos (Norte Supermercados)"], "Cd Produtos"],
                    [["Cd Produtos", "Tecmobil"], "Perrone Móveis"], [["Tecmobil - Matéria-prima"], "tecmobil - materia prima"]],
        "apurar": [
            {"empresa": "Tecmobil", "hist": {}, "comp": "07/2026",
             "digitados": {"materia_prima": {"inicial": 1379409.64, "final": 1140432.73}, "produto_acabado": {"inicial": 1619245.20, "final": 1580765.69}}},
            {"empresa": "Cd Produtos", "hist": {}, "comp": "09/2026",
             "digitados": {"agrolar": {"inicial": 1122893.24, "final": 996843.82}, "supermercado": {"inicial": 1978643.49, "final": 2006238.23}}},
            {"empresa": "Cd Produtos", "hist": hist_cr, "comp": "10/2026",
             "digitados": {"agrolar": {"inicial": 990000.0, "final": 2000000.0}, "supermercado": {"inicial": null, "final": 10.0}}},
            {"empresa": "Cd Produtos", "hist": hist_cr, "comp": "10/2026", "digitados": {"agrolar": {"inicial": 1.0, "final": null}}},
            {"empresa": "Cd Produtos", "hist": hist_cr, "comp": "13/2026", "digitados": {}},
            {"empresa": "Cd Produtos", "hist": hist_cr, "comp": "02/2028",
             "digitados": {"agrolar": {"inicial": 0.0, "final": 0.0}, "supermercado": {"inicial": -1.0, "final": 0.0}}},
            {"empresa": "Cd Produtos", "hist": hist_cr, "comp": "02/2028",
             "digitados": {"agrolar": {"inicial": 0.0, "final": 5.0}, "supermercado": {"inicial": 100.0, "final": 69.0}}},
            {"empresa": "Tecmobil", "hist": hist_teb, "comp": "07/2026", "pasta": "saida_teste//Teb/./x/",
             "digitados": {"materia_prima": {"inicial": 1379409.64, "final": 1140432.73}, "produto_acabado": {"inicial": null, "final": 3.0}},
             "gravar": "estoque_historico.json"},
            {"empresa": "Cd Produtos", "hist": hist_cr, "comp": "10/2026", "pasta": "saida_teste/Cr",
             "digitados": {"agrolar": {"inicial": 996843.82, "final": 900000.0}, "supermercado": {"inicial": 2006238.23, "final": 2100000.5}},
             "gravar": "hist_cr.json"},
            {"empresa": "Cd Produtos", "hist": hist_cr, "comp": "11/2026", "pasta": "",
             "digitados": {"agrolar": {"inicial": 1.0, "final": 2.0}, "supermercado": {"inicial": 3.0, "final": 4.0}}}
        ]
    })
}

fn apuracao(r: &e::Apuracao) -> Value {
    json!({"inventarios": r.inventarios.iter().map(|(i, a, b)| json!([i, a, b])).collect::<Vec<_>>(),
           "linhas": r.linhas, "avisos": r.avisos})
}

fn rust(casos: &Value) -> Value {
    let tenta = |r: Result<Value, e::Erro>| match r {
        Ok(v) => json!({"ok": v}),
        Err(x) => json!({"erro": x.0}),
    };
    let mut saida = json!({"limite": e::LIMITE_VARIACAO});
    saida["moeda"] = casos["valores"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            json!([
                e::moeda(v.as_f64().unwrap()),
                e::num_txt(v.as_f64().unwrap())
            ])
        })
        .collect();
    saida["digitado"] = casos["digitados"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| tenta(e::valor_digitado(t.as_str().unwrap()).map(|v| json!(v))))
        .collect();
    saida["mes_anterior"] = casos["meses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| json!(e::mes_anterior(c.as_str().unwrap())))
        .collect();
    saida["validar_comp"] = casos["comps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| tenta(e::validar_comp(c.as_str().unwrap()).map(|_| Value::Null)))
        .collect();
    saida["pedidas"] = casos["pedidas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let nomes: Vec<String> = serde_json::from_value(p[0].clone()).unwrap();
            json!(e::empresas_pedidas(&nomes, p[1].as_str().unwrap()))
        })
        .collect();
    let (empresas, aviso) = e::empresas_do_cadastro(Path::new(casos["base"].as_str().unwrap()));
    saida["empresas"] = json!(empresas);
    saida["aviso"] = json!(aviso);
    let mut lista = Vec::new();
    for c in casos["apurar"].as_array().unwrap() {
        let mut emp = empresas
            .iter()
            .find(|x| x["nome"] == c["empresa"])
            .unwrap()
            .clone();
        if let Some(p) = c.get("pasta") {
            emp["pasta"] = p.clone();
        }
        let comp = c["comp"].as_str().unwrap();
        let r = e::apurar(&emp, &c["hist"], comp, &e::digitados_de(&c["digitados"]));
        let campos: serde_json::Map<String, Value> = emp["inventarios"]
            .as_array()
            .unwrap()
            .iter()
            .map(|inv| {
                let (a, b) = e::campos_iniciais(&c["hist"], inv, comp);
                (inv["id"].as_str().unwrap().to_string(), json!([a, b]))
            })
            .collect();
        let mut item = json!({
            "r": match &r { Ok(r) => apuracao(r), Err(x) => json!({"erro": x.0}) },
            "saida": if e::comp_valida(comp) { json!(e::caminho_saida(&emp, comp)) } else { Value::Null },
            "campos": campos,
            "historico": e::linhas_historico(&emp, &c["hist"]),
        });
        if let Ok(r) = &r {
            item["simulacao"] = json!(e::texto_simulacao(&emp, comp, r));
            item["pergunta"] = json!(e::pergunta_gerar(&emp, comp, r));
            if let Some(arq) = c.get("gravar").and_then(Value::as_str) {
                let mut hist = c["hist"].clone();
                item["gravado"] =
                    json!(
                        e::gravar(&emp, comp, r, &mut hist, Path::new(arq), "26/10/2026 10:00")
                            .unwrap()
                    );
                item["pergunta_depois"] = json!(e::pergunta_gerar(&emp, comp, r));
            }
        }
        lista.push(item);
    }
    saida["apurar"] = json!(lista);
    saida
}

fn python(casos: &Path, trabalho: &Path) -> Value {
    let saida = gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        "estoque/casos",
        "tests/paridade_estoque.py",
    )
    .arg(repo())
    .arg(casos)
    .pasta(trabalho)
    .saida();
    serde_json::from_slice(&saida).unwrap()
}

/// Arquivos de uma pasta (caminho relativo -> conteúdo).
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
            // no Windows o Python grava o .json com CRLF e o Rust com LF (os dois leem os dois)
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
fn estoque_igual_ao_python() {
    let raiz = std::env::temp_dir().join(format!("paridade-estoque-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    // o cadastro do repo com a Alfa dos casos do núcleo (inventários com estabelecimento faltando, quando, desligar)
    let base = raiz.join("base");
    copiar(&repo().join("cadastro"), &base.join("cadastro"));
    copiar(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../nucleo/tests/casos/cadastro/empresas/alfa"),
        &base.join("cadastro/empresas/alfa"),
    );
    let (tpy, trs) = (raiz.join("python"), raiz.join("rust"));
    std::fs::create_dir_all(&tpy).unwrap();
    std::fs::create_dir_all(&trs).unwrap();
    let c = casos(&base);
    let arq = raiz.join("casos.json");
    std::fs::write(&arq, c.to_string()).unwrap();
    let py = python(&arq, &tpy);
    // os caminhos relativos (TXT e histórico) ficam na pasta de trabalho, como os do Python
    std::env::set_current_dir(&trs).unwrap();
    let rs = rust(&c);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(Path::new(&dir).join("estoque_python.json"), mostrar(&py)).unwrap();
        std::fs::write(Path::new(&dir).join("estoque_rust.json"), mostrar(&rs)).unwrap();
    }
    for k in [
        "limite",
        "moeda",
        "digitado",
        "mes_anterior",
        "validar_comp",
        "pedidas",
        "empresas",
        "aviso",
    ] {
        assert_eq!(
            py[k],
            rs[k],
            "{k}:\npython: {}\nrust:   {}",
            mostrar(&py[k]),
            mostrar(&rs[k])
        );
    }
    let (ap, ar) = (
        py["apurar"].as_array().unwrap(),
        rs["apurar"].as_array().unwrap(),
    );
    assert_eq!(ap.len(), ar.len());
    for (i, (p, r)) in ap.iter().zip(ar).enumerate() {
        assert_eq!(
            p,
            r,
            "apurar {i}:\npython: {}\nrust:   {}",
            mostrar(p),
            mostrar(r)
        );
    }
    let (mut fpy, mut frs) = (Vec::new(), Vec::new());
    arvore(&tpy, &tpy, &mut fpy);
    arvore(&trs, &trs, &mut frs);
    assert!(fpy.len() >= 4, "o Python não gravou: {fpy:?}");
    assert_eq!(fpy, frs, "arquivos gravados diferentes");
    std::env::set_current_dir(std::env::temp_dir()).unwrap();
    std::fs::remove_dir_all(&raiz).unwrap();
}
