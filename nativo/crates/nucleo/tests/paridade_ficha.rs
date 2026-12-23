//! A tela de cadastro tem de mostrar e gravar igual à Central Python: a ficha de cada empresa (e de uma nova) sai
//! igual à do `cadastro.ficha`, e as mesmas edições gravadas pelo Rust e pelo `cadastro.salvar_ficha` deixam os
//! arquivos do cadastro byte a byte iguais. Roda o Python de verdade (`paridade_ficha.py`).

use nucleo::cadastro::Cadastro;
use nucleo::ficha;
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

/// O cadastro do repo com as empresas de mentira de `tests/casos/` (perfil, estoque com inventários...).
fn montar(raiz: &Path) {
    copiar(&repo().join("cadastro"), &raiz.join("cadastro"));
    copiar(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/casos/cadastro"),
        &raiz.join("cadastro"),
    );
}

/// Arquivos de uma pasta (caminho relativo -> bytes), para comparar as duas árvores.
fn arvore(pasta: &Path, base: &Path, saida: &mut Vec<(String, Vec<u8>)>) {
    let mut itens: Vec<_> = std::fs::read_dir(pasta).unwrap().flatten().collect();
    itens.sort_by_key(|d| d.file_name());
    for d in itens {
        if d.path().is_dir() {
            arvore(&d.path(), base, saida);
        } else {
            let rel = d.path().strip_prefix(base).unwrap().display().to_string();
            // o Python grava com CRLF no Windows (texto); o conteúdo é o que conta
            let bytes = String::from_utf8_lossy(&std::fs::read(d.path()).unwrap())
                .replace("\r\n", "\n")
                .into_bytes();
            saida.push((rel.replace('\\', "/"), bytes));
        }
    }
}

fn edicoes() -> Value {
    json!([
        {"emp": "tecmobil", "campos": {"cnpj": " 12.345.678/0001-90 ", "codigo_dominio": "77"},
         "contas": [[0, "9999"], [1, ""]],
         "linhas": [["efd_contribuicoes", 0, false, null], ["efd_icms", 1, null, "Custom {mm}/{aaaa}"],
                    ["estoque", 0, null, "  "]]},
        {"emp": "cd_produtos", "inventario": "Produto acabado",
         "contas": [[0, "1"], [3, "333"], [30, "fora"]],
         "linhas": [["estoque", 0, false, "Inventário {competencia}"], ["estoque", 3, true, null],
                    ["efd_contribuicoes", 2, null, ""]]},
        {"emp": "perrone_moveis", "campos": {"nome": "  Perrone   Móveis  ", "filial": "2"},
         "automacoes": ["folha", "estoque", "efd_icms"]},
        {"emp": "alfa", "contas": [[0, ""], [2, "4321"]],
         "linhas": [["estoque", 0, true, null], ["estoque", 1, false, null], ["efd_icms", 0, false, null]]},
        {"emp": "beta"},
        {"emp": null, "campos": {"nome": " Nova  Empresa Teste LTDA ", "codigo_dominio": "123", "cnpj": "1",
                                 "pasta": "C:/Clientes/Nova"},
         "contas": [[0, "100"], [1, "200"]], "linhas": [["efd_icms", 0, false, "Outro"]]},
        {"emp": null, "campos": {"nome": "TECMOBIL"}},
        {"emp": null, "campos": {"nome": "   "}},
        {"emp": "cd_produtos", "inventario": "Estoque"},
        {"emp": "perrone_moveis", "inventario": "  estoque "},
        {"emp": "perrone_moveis", "inventario": " - "},
        {"emp": "nova_empresa_teste_ltda", "inventario": "Matéria-prima", "contas": [[5, "55"]],
         "automacoes": ["estoque"]},
    ])
}

/// As mesmas edições do `aplicar()` do `paridade_ficha.py`.
fn aplicar(f: &mut Value, ed: &Value) -> Result<(), nucleo::py::Erro> {
    // os campos viram texto, como na tela (o StringVar do Python)
    for k in ["nome", "codigo_dominio", "cnpj", "filial", "pasta"] {
        f[k] = json!(nucleo::py::texto_ou_vazio(
            f.get(k).filter(|v| !v.is_null())
        ));
    }
    if let Some(nome) = ed.get("inventario").and_then(Value::as_str) {
        ficha::inventario_novo(f, nome)?;
    }
    if let Some(Value::Object(campos)) = ed.get("campos") {
        for (k, v) in campos {
            f[k] = v.clone();
        }
    }
    if let Some(a) = ed.get("automacoes") {
        f["automacoes"] = a.clone();
    }
    let chaves: Vec<String> = f["contas"].as_object().unwrap().keys().cloned().collect();
    for par in ed
        .get("contas")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let i = par[0].as_u64().unwrap() as usize;
        if i < chaves.len() {
            f["contas"][&chaves[i]] = par[1].clone();
        }
    }
    for l in ed
        .get("linhas")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (aut, i) = (l[0].as_str().unwrap(), l[1].as_u64().unwrap() as usize);
        if let Some(linhas) = f["lancamentos"].get_mut(aut).and_then(Value::as_array_mut) {
            if let Some(linha) = linhas.get_mut(i) {
                if !l[2].is_null() {
                    linha["ligado"] = l[2].clone();
                }
                if !l[3].is_null() {
                    linha["historico"] = l[3].clone();
                }
            }
        }
    }
    Ok(())
}

fn ficha_de(cad: &Cadastro, id: Option<&str>) -> Result<Value, nucleo::py::Erro> {
    let (todas, _) = cad.empresas();
    let emp = id.and_then(|id| todas.iter().find(|e| e.id == id));
    ficha::ficha(cad, emp)
}

fn rust(raiz: &Path, eds: &Value) -> Value {
    let cad = Cadastro::da_raiz(raiz);
    let (todas, _) = cad.empresas();
    let mut fichas = serde_json::Map::new();
    for e in &todas {
        let f = ficha::ficha(&cad, Some(e)).unwrap_or_else(|e| json!({"erro": e.to_string()}));
        fichas.insert(e.id.clone(), f);
    }
    let mut salvar = Vec::new();
    for ed in eds.as_array().unwrap() {
        let r = (|| {
            let mut f = ficha_de(&cad, ed["emp"].as_str())?;
            aplicar(&mut f, ed)?;
            let pasta = ficha::salvar_ficha(&cad, &f)?;
            let nome = pasta.file_name().unwrap().to_string_lossy().into_owned();
            let depois =
                ficha_de(&cad, Some(&nome)).unwrap_or_else(|e| json!({"erro": e.to_string()}));
            Ok::<Value, nucleo::py::Erro>(json!({"pasta": nome, "ficha": depois}))
        })();
        salvar.push(r.unwrap_or_else(|e| json!({"erro": e.to_string()})));
    }
    json!({"fichas": fichas, "nova": ficha::ficha(&cad, None).unwrap(), "salvar": salvar})
}

fn python(raiz: &Path, eds: &Path) -> Value {
    let saida = gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        "ficha/casos",
        "tests/paridade_ficha.py",
    )
    .arg(repo())
    .arg(raiz)
    .arg(eds)
    .saida();
    serde_json::from_slice(&saida).unwrap()
}

fn mostrar(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap()
}

#[test]
fn ficha_igual_ao_python() {
    let raiz = std::env::temp_dir().join(format!("paridade-ficha-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let (rpy, rrs) = (raiz.join("python"), raiz.join("rust"));
    montar(&rpy);
    montar(&rrs);
    let eds = edicoes();
    let arq = raiz.join("edicoes.json");
    std::fs::write(&arq, eds.to_string()).unwrap();
    let py = python(&rpy, &arq);
    let rs = rust(&rrs, &eds);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(Path::new(&dir).join("ficha_python.json"), mostrar(&py)).unwrap();
        std::fs::write(Path::new(&dir).join("ficha_rust.json"), mostrar(&rs)).unwrap();
    }
    for (id, f) in rs["fichas"].as_object().unwrap() {
        assert_eq!(
            py["fichas"][id],
            *f,
            "ficha de {id}:\npython: {}\nrust:   {}",
            mostrar(&py["fichas"][id]),
            mostrar(f)
        );
    }
    assert_eq!(
        py["fichas"].as_object().unwrap().len(),
        rs["fichas"].as_object().unwrap().len()
    );
    assert_eq!(
        py["nova"],
        rs["nova"],
        "ficha nova:\npython: {}\nrust:   {}",
        mostrar(&py["nova"]),
        mostrar(&rs["nova"])
    );
    for (i, (p, r)) in py["salvar"]
        .as_array()
        .unwrap()
        .iter()
        .zip(rs["salvar"].as_array().unwrap())
        .enumerate()
    {
        assert_eq!(
            p,
            r,
            "edição {i}:\npython: {}\nrust:   {}",
            mostrar(p),
            mostrar(r)
        );
    }

    let (mut apy, mut ars) = (Vec::new(), Vec::new());
    arvore(&rpy.join("cadastro"), &rpy, &mut apy);
    arvore(&rrs.join("cadastro"), &rrs, &mut ars);
    let nomes = |a: &[(String, Vec<u8>)]| a.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    assert_eq!(nomes(&apy), nomes(&ars), "arquivos diferentes no cadastro");
    for ((n, a), (_, b)) in apy.iter().zip(&ars) {
        assert!(
            a == b,
            "{n} gravado diferente:\npython:\n{}\nrust:\n{}",
            String::from_utf8_lossy(a),
            String::from_utf8_lossy(b)
        );
    }
    std::fs::remove_dir_all(&raiz).unwrap();
}
