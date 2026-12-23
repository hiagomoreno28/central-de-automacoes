//! A Revisão do Balancete em Rust tem de dar o mesmo que o `Revisão/Balancete/revisao_balancete.py`: leitura do
//! balancete (cabeçalho, consolidado, descrição colada no saldo, contas sintéticas), todos os apontamentos (leitura,
//! natureza, redutoras, transitórias, paradas, recorrentes, variação pela média ou pelo mês anterior, extratos,
//! cruzamentos com fórmula errada ou conta faltando, continuidade), as regras do cadastro, os textos da tela e o
//! CSV exportado byte a byte. Roda o Python de verdade (`paridade_balancete.py`, que também escreve os balancetes
//! em PDF no layout do Domínio com o reportlab e lê o texto com o pdfplumber; o pdfium é conferido no 2º teste).

use automacoes::balancete::{self as b, Apontamento, Balancete, Conta, ErroFormula};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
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

/// Roda o script de teste (ou repete a gravação dele, ver o crate `gravado`); `nome` identifica a chamada.
fn rodar_python(nome: &str, args: &[&std::ffi::OsStr], trabalho: &Path) -> Vec<u8> {
    gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        nome,
        "tests/paridade_balancete.py",
    )
    .args(args)
    .pasta(trabalho)
    .saida()
}

/// Escreve os balancetes em PDF em `pasta` e devolve o texto que o pdfplumber tirou de cada um.
fn preparar(nome: &str, pasta: &Path, trabalho: &Path) -> serde_json::Map<String, Value> {
    let saida = rodar_python(
        nome,
        &["preparar".as_ref(), pasta.as_os_str(), repo().as_os_str()],
        trabalho,
    );
    serde_json::from_slice::<Value>(&saida)
        .unwrap()
        .as_object()
        .unwrap()
        .clone()
}

fn temp() -> PathBuf {
    // caminho longo da pasta temporária (no Windows ela vem como RUNNER~1, e o Python resolve o nome longo)
    let t = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    PathBuf::from(
        t.display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_string(),
    )
}

fn com(base: &Value, k: &str, v: Value) -> Value {
    let mut r = base.clone();
    r[k] = v;
    r
}

fn casos(base: &Path, textos: &serde_json::Map<String, Value>) -> Value {
    let padrao = b::padrao();
    let cad =
        |nome: &str| b::regras_com_padrao(&b::regras_da_empresa(base, nome).unwrap().unwrap().0);
    let especial = com(
        &com(&padrao, "tolerancia", json!(1)),
        "cruzamentos",
        json!([
            {"nome": "Falta conta", "a": "[9.9.9].debito", "b": "[1.1.5].saldo_atual"},
            {"nome": "Divisão por zero", "a": "[1.1.5].saldo_atual / [1.1.1.02.00003].debito", "b": "1"},
            {"nome": "Sintaxe", "a": "[1.1.5].saldo_atual +", "b": "0"},
            {"nome": "Sem operador", "a": "[1.1.5].saldo_atual [30].debito", "b": "0"},
            {"nome": "Nome solto", "a": "[1.1.5].saldo_atual + taxa", "b": "0"},
            {"nome": "Não configurado", "a": "[{x}].debito", "b": "0", "nao_configurado": ["estoque_ativo", "icms"]},
            {"nome": "Configurado vazio", "a": "[30].debito", "b": "12000", "nao_configurado": []},
            {"nome": "Bate", "a": "[ESTOQUE DE MERCADORIAS].saldo_atual", "b": "[30].saldo_atual * 1"},
            {"nome": "Não bate", "a": "[1.1.5].saldo_atual", "b": "[1.1.5].saldo_anterior", "obs": "conferir o estoque"},
            {"nome": "Parênteses", "a": "([1.1.5].debito - [1.1.5].credito) * 2", "b": "(4000"},
            {"nome": "Fecha demais", "a": "[1.1.5].debito)", "b": "0"},
            {"nome": "Unário mais", "a": "+[1.1.5].debito", "b": "0"},
            {"nome": "Potência", "a": "[1.1.5].debito ** 2", "b": "0"},
            {"nome": "Resto", "a": "[1.1.5].debito % 7", "b": "0"},
            {"nome": "Indentado", "a": " [1.1.5].debito", "b": "0"},
            {"nome": "Comentário", "a": "[1.1.5].debito # estoque", "b": "12000"},
            {"nome": "Sem b", "a": "[1.1.5].debito"},
            {"nome": "Dentro da tolerância", "a": "[1.1.5].debito - 12000", "b": "0.5"},
            {"nome": "Literal errado", "a": "1e5x", "b": "0"},
            {"nome": "Menos menos", "a": "-[1.1.5].debito - -[1.1.5].credito", "b": "-2000"},
        ]),
    );
    let especial = com(
        &com(&especial, "variacao_pct", json!("50")),
        "variacao_minima",
        json!(500),
    );
    let regras = [
        ("padrao", padrao.clone()),
        ("mensal", com(&padrao, "apuracao", json!("mensal"))),
        ("anual", com(&padrao, "apuracao", json!("anual"))),
        ("outra", com(&padrao, "apuracao", json!("semestral"))),
        ("especial", especial),
        ("tecmobil", cad("Tecmobil")),
        ("cr", cad("cd produtos")),
        ("perrone", cad("Perrone Móveis")),
    ];
    let regra = |n: &str| regras.iter().find(|r| r.0 == n).unwrap().1.clone();
    let ext = json!({"11": 70000.0, "12": -2000.0, "13": 800.004, "50": 1.0, "999": 5.0});
    let rev = |bal: &str, ant: Option<&str>, r: &str, e: &Value| json!({"bal": bal, "anterior": ant, "regras": regra(r), "extratos": e});
    let nada = json!({});
    json!({
        "base": base,
        "textos": ["  Ação  ", "ÁGUA É", "ﬁ ß", "TRANSFERÊNCIAS", "", "１２"],
        "numeros": ["5.339.656,37C", "0,00", "1.234,56D", "-12,00", "248.394,90D", "150.454,28C"],
        "digitados": ["1.234,56", "-1234.56", "1.234,56D", "1.234,56c", " 12 C ", "abc", "", "1e3", "+5", "--5",
                      "1.234.567", "1,5", "D", "12,3,4"],
        "valores": [0.0, 1234567.891, -1500.0, 0.005, 2.675, -0.001, 1e15, 12.345, 0.125],
        "pertence": [["1.1.1.01", ["1.1.1"]], ["1.1.10", ["1.1.1"]], ["1.1.1", ["1.1.1"]], ["2", []],
                     ["1.1.6.02.00001", ["1.1.6.02", "2"]], ["2.1", ["2"]]],
        "formulas": [["v0 + v1*2", {"v0": 1.0, "v1": 2.0}], ["v0 / v1", {"v0": 1.0, "v1": 0.0}], ["1/3", {}],
                     ["-v0 - -v1", {"v0": 1.25, "v1": 3.5}], ["v0 % 2", {"v0": 1.0}], ["v0 // 2", {"v0": 1.0}],
                     ["(v0", {"v0": 1.0}], ["v0)", {"v0": 1.0}], ["1e5x", {}], ["1_000 + v0", {"v0": 0.5}],
                     ["0.125 + 0", {}], ["2.675 * 1", {}], ["v9", {"v0": 1.0}], ["((v0 + 1) * (v0 - 1))", {"v0": 3.0}],
                     [" v0", {"v0": 1.0}], ["v0 +", {"v0": 1.0}], ["v0 v0", {"v0": 1.0}], ["1.5e2 - .5", {}],
                     ["v0 $ 2", {"v0": 1.0}], ["v0 ** 2", {"v0": 3.0}]],
        "textos_pdf": textos,
        "caminhos": ["/clientes/cr/2026/08-2026/balancete.pdf", "/clientes/cr/2026/09-2026/balancete.pdf",
                     "balancete.pdf", "/clientes/07-2026/08-2026x/b.pdf", "C:/Clientes/Cr/07-2026/sub/b.pdf"],
        "refs": ["1.1.5", "30", "estoque de mercadorias", " ESTOQUE DE MERCADORIAS ", "banco itau s/a",
                 "Banco Itaú S/A", "9.9", "1754", "Salarios a pagar", ""],
        "cruzamentos": ["[1.1.5].saldo_atual", "[30].debito + [ESTOQUE DE MERCADORIAS].credito",
                        "[9.9].debito", "[1.1.5].saldo_atual / ([1.1.1.02.00003].debito)", "[1.1.5].nada",
                        "[1.1.1.02.00002].saldo_atual - [1.1.1.02.00002].saldo_anterior", "[1754].credito*2 +"],
        "revisoes": [
            rev("cr_08.pdf", None, "padrao", &nada),
            rev("cr_08.pdf", Some("cr_07.pdf"), "padrao", &ext),
            rev("cr_08.pdf", None, "mensal", &ext),
            rev("cr_08.pdf", Some("cr_07.pdf"), "mensal", &nada),
            rev("cr_08.pdf", None, "anual", &nada),
            rev("cr_08.pdf", Some("cr_07.pdf"), "outra", &nada),
            rev("cr_08.pdf", None, "especial", &ext),
            rev("cr_08_quebrado.pdf", None, "padrao", &nada),
            rev("cr_08_consolidado.pdf", Some("cr_07.pdf"), "cr", &ext),
            rev("cr_07.pdf", Some("cr_08.pdf"), "padrao", &nada),
            rev("tecmobil_07.pdf", None, "tecmobil", &json!({"201": 550.0, "202": -500.0})),
            rev("tecmobil_07.pdf", Some("cr_07.pdf"), "tecmobil", &nada),
            rev("sem_periodo.pdf", None, "padrao", &nada),
            rev("sem_periodo.pdf", Some("tecmobil_07.pdf"), "perrone", &nada),
            rev("cr_08.pdf", None, "perrone", &nada),
        ],
        "regras_parciais": [{"tolerancia": 5, "grupos": {"Bancos e caixa": ["1.1"]}, "nova": [1, 2]}, {}],
        "parcial_texto": "{\"tolerancia\": 5, \"apuracao\": \"anual\", \"nova\": \"ç\"}",
        "empresas": ["Tecmobil", "cd produtos", "Perrone Móveis", "Ninguém", ""],
    })
}

fn conta(c: &Conta) -> Value {
    json!([
        c.codigo,
        c.classificacao,
        c.descricao,
        [c.saldo_anterior.0, c.saldo_anterior.1],
        c.debito,
        c.credito,
        [c.saldo_atual.0, c.saldo_atual.1],
        c.analitica
    ])
}

fn bal_json(x: &Balancete) -> Value {
    json!({"cab": x.cab.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
           "contas": x.contas.iter().map(conta).collect::<Vec<_>>(), "caminho": x.caminho,
           "competencia": b::competencia(x).map(|(m, a)| json!([m, a]))})
}

fn ap_json(a: &Apontamento) -> Value {
    json!([
        a.sev,
        a.grupo,
        a.conta,
        a.classificacao,
        a.valor,
        a.problema,
        a.sugestao
    ])
}

fn formula(r: Result<f64, ErroFormula>) -> Value {
    match r {
        Ok(v) => json!({"ok": v}),
        Err(ErroFormula::Falta(k)) => json!({"falta": k}),
        Err(ErroFormula::Invalida(e)) => json!({"invalida": e}),
    }
}

fn textos(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}

fn rust(casos: &Value) -> Value {
    let mut saida = json!({});
    saida["padrao"] = b::padrao();
    saida["norm"] = json!(textos(&casos["textos"])
        .iter()
        .map(|t| b::norm(t))
        .collect::<Vec<_>>());
    saida["num"] = textos(&casos["numeros"])
        .iter()
        .map(|t| {
            let (v, n) = b::num(t);
            json!([v, n])
        })
        .collect();
    saida["ler_numero"] = json!(textos(&casos["digitados"])
        .iter()
        .map(|t| b::ler_numero(t))
        .collect::<Vec<_>>());
    let vs: Vec<f64> = serde_json::from_value(casos["valores"].clone()).unwrap();
    saida["brl"] = json!(vs.iter().map(|v| b::brl(Some(*v))).collect::<Vec<_>>());
    saida["pertence"] = casos["pertence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!(b::pertence(p[0].as_str().unwrap(), &textos(&p[1]))))
        .collect();
    saida["avaliar"] = casos["formulas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let v: HashMap<String, f64> = serde_json::from_value(f[1].clone()).unwrap();
            formula(b::avaliar(f[0].as_str().unwrap(), &v))
        })
        .collect();

    let caminhos = textos(&casos["caminhos"]);
    let mut bals: BTreeMap<String, Balancete> = BTreeMap::new();
    let mut lidos = serde_json::Map::new();
    for (nome, texto) in casos["textos_pdf"].as_object().unwrap() {
        let x = b::ler_balancete_texto(nome, texto.as_str().unwrap());
        let mut j = bal_json(&x);
        j["cabecalho"] = json!(b::texto_cabecalho(&x));
        j["nome_csv"] = json!(b::nome_csv(&x));
        j["lido"] = json!(caminhos
            .iter()
            .map(|p| b::texto_lido(p, &x))
            .collect::<Vec<_>>());
        j["aviso"] = json!(caminhos
            .iter()
            .map(|p| b::aviso_competencia(p, &x))
            .collect::<Vec<_>>());
        lidos.insert(nome.clone(), j);
        bals.insert(nome.clone(), x);
    }
    saida["balancetes"] = Value::Object(lidos);
    let cr = &bals["cr_08.pdf"].contas;
    saida["achar_conta"] = textos(&casos["refs"])
        .iter()
        .map(|r| json!(b::achar_conta(cr, r).map(|c| c.codigo.clone())))
        .collect();
    saida["cruzamento"] = textos(&casos["cruzamentos"])
        .iter()
        .map(|f| formula(b::avaliar_cruzamento(f, cr)))
        .collect();

    std::fs::create_dir_all("csv").unwrap();
    let mut revs = Vec::new();
    for (k, c) in casos["revisoes"].as_array().unwrap().iter().enumerate() {
        let x = &bals[c["bal"].as_str().unwrap()];
        let ant = c["anterior"].as_str().map(|a| &bals[a]);
        let regras = &c["regras"];
        let ext: BTreeMap<String, f64> = serde_json::from_value(c["extratos"].clone()).unwrap();
        let aps = b::revisar(x, regras, ant, &ext);
        let w = b::linhas_csv(x, ant, &aps, &ext, regras);
        b::gravar_csv(&format!("csv/{k}.csv"), &w).unwrap();
        let grupos = b::grupos_do_filtro(&aps);
        let mut filtros = Vec::new();
        for fs in ["Todos"].iter().chain(b::SEV.iter()) {
            for fg in grupos.iter().take(3) {
                let ls: Vec<Value> = b::linhas_apontamentos(&aps, fs, fg)
                    .into_iter()
                    .map(|(cor, v)| json!([cor, v]))
                    .collect();
                filtros.push(json!([fs, fg, ls]));
            }
        }
        let bancos = b::contas_banco(x, regras);
        revs.push(json!({
            "aps": aps.iter().map(ap_json).collect::<Vec<_>>(),
            "contagem": b::contagem(&aps), "resumo": b::resumo(&aps),
            "texto": b::texto_revisao(&aps, ant.is_some()), "grupos": grupos, "filtros": filtros,
            "bancos": b::linhas_bancos(x, regras, &ext).into_iter().map(|(cod, tag, v)| json!([cod, tag, v]))
                .collect::<Vec<_>>(),
            "contas_banco": bancos.iter().map(|c| c.codigo.clone()).collect::<Vec<_>>(),
            "contas": b::linhas_contas(x, regras).into_iter().map(|(cor, v)| json!([cor, v])).collect::<Vec<_>>(),
            "extrato": bancos.iter().map(|c| {
                let (p, v) = b::texto_extrato(c, ext.get(&c.codigo).copied());
                json!([p, v])
            }).collect::<Vec<_>>(),
            "csv": w,
        }));
    }
    saida["revisoes"] = json!(revs);
    saida["regras_com_padrao"] = casos["regras_parciais"]
        .as_array()
        .unwrap()
        .iter()
        .map(b::regras_com_padrao)
        .collect();
    let base = Path::new(casos["base"].as_str().unwrap());
    saida["cadastro"] = textos(&casos["empresas"])
        .iter()
        .map(|n| match b::regras_da_empresa(base, n) {
            Ok(None) => Value::Null,
            Ok(Some((r, arq))) => json!({"ok": r, "arquivo": [
                arq.parent().unwrap().file_name().unwrap().to_string_lossy(),
                arq.file_name().unwrap().to_string_lossy()]}),
            Err(e) => json!({"erro": e}),
        })
        .collect();

    std::fs::create_dir_all("regras").unwrap();
    let mut carregar = vec![b::carregar_regras(Path::new("regras")).unwrap()];
    std::fs::write(
        "regras/regras.json",
        casos["parcial_texto"].as_str().unwrap(),
    )
    .unwrap();
    carregar.push(b::carregar_regras(Path::new("regras")).unwrap());
    std::fs::create_dir_all("salvo").unwrap();
    b::salvar_regras(Path::new("salvo"), &carregar[1]).unwrap();
    saida["carregar"] = json!(carregar);
    saida
}

/// Arquivos de uma pasta (caminho relativo -> bytes).
fn arvore(pasta: &Path, base: &Path, saida: &mut Vec<(String, Vec<u8>)>) {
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
            saida.push((rel, std::fs::read(d.path()).unwrap()));
        }
    }
}

fn mostrar(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap()
}

/// Compara item a item, para a mensagem dizer onde difere.
fn igual(k: &str, p: &Value, r: &Value) {
    match (p, r) {
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                igual(&format!("{k}[{i}]"), x, y);
            }
        }
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
            for (n, x) in a {
                igual(&format!("{k}.{n}"), x, b.get(n).unwrap_or(&Value::Null));
            }
        }
        _ => assert_eq!(p, r, "{k}:\n{}\n---\n{}", mostrar(p), mostrar(r)),
    }
}

#[test]
fn balancete_igual_ao_python() {
    let raiz = temp().join(format!("paridade-balancete-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let base = raiz.join("base");
    copiar(&repo().join("cadastro"), &base.join("cadastro"));
    std::fs::create_dir_all(&raiz).unwrap();
    let textos = preparar(
        "balancete/balancete_igual_ao_python",
        &raiz.join("pdf"),
        &raiz,
    );
    assert_eq!(textos.len(), 6);
    let (tpy, trs) = (raiz.join("python"), raiz.join("rust"));
    std::fs::create_dir_all(&tpy).unwrap();
    std::fs::create_dir_all(&trs).unwrap();
    let casos = casos(&base, &textos);
    let arq = raiz.join("casos.json");
    std::fs::write(&arq, casos.to_string()).unwrap();
    let py: Value = serde_json::from_slice(&rodar_python(
        "balancete/casos",
        &[repo().as_os_str(), arq.as_os_str()],
        &tpy,
    ))
    .unwrap();
    std::env::set_current_dir(&trs).unwrap();
    let rs = rust(&casos);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(Path::new(&dir).join("balancete_python.json"), mostrar(&py)).unwrap();
        std::fs::write(Path::new(&dir).join("balancete_rust.json"), mostrar(&rs)).unwrap();
    }
    for (k, v) in py.as_object().unwrap() {
        igual(k, v, &rs[k]);
    }
    assert_eq!(py, rs);
    // todos os tipos de apontamento aparecem em algum caso
    let todos = mostrar(&rs["revisoes"]);
    for t in [
        "Soma das contas filhas",
        "Saldo credor em banco",
        "Adiantamento com saldo credor",
        "Fornecedor com saldo devedor",
        "Credor da RJ com saldo devedor",
        "Despesa com saldo credor",
        "Conta redutora com natureza invertida",
        "Conta transitória não zerou",
        "Saldo parado",
        "sem lançamento neste mês",
        "Variação nova",
        "x média",
        "x mês anterior",
        "Crédito de",
        "x extrato",
        "não configurado",
        "não está no balancete",
        "fórmula inválida (divisão por zero)",
        "fórmula inválida (erro de digitação",
        "Saldo anterior",
        "e sumiu do balancete",
    ] {
        assert!(todos.contains(t), "nenhum caso com \"{t}\"");
    }
    let (mut ap, mut ar) = (Vec::new(), Vec::new());
    for d in ["csv", "regras", "salvo"] {
        arvore(&tpy.join(d), &tpy, &mut ap);
        arvore(&trs.join(d), &trs, &mut ar);
    }
    let nomes = |a: &[(String, Vec<u8>)]| a.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
    assert_eq!(nomes(&ap), nomes(&ar));
    assert_eq!(
        ap.len(),
        casos["revisoes"].as_array().unwrap().len() + 2,
        "{:?}",
        nomes(&ap)
    );
    for (x, y) in ap.iter().zip(&ar) {
        assert_eq!(
            x.1,
            y.1,
            "arquivo {}:\n{}\n---\n{}",
            x.0,
            String::from_utf8_lossy(&x.1),
            String::from_utf8_lossy(&y.1)
        );
    }
    std::env::set_current_dir(std::env::temp_dir()).unwrap();
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn pdfium_le_o_balancete_como_o_pdfplumber() {
    assert!(
        leitura::pdf::disponivel(),
        "pdfium não encontrado: aponte PDFIUM_DIR para a pasta do pdfium.dll / libpdfium.so"
    );
    let raiz = temp().join(format!("paridade-balancete-pdfium-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    std::fs::create_dir_all(&raiz).unwrap();
    let pasta = raiz.join("pdf");
    let textos = preparar(
        "balancete/pdfium_le_o_balancete_como_o_pdfplumber",
        &pasta,
        &raiz,
    );
    for (nome, texto) in &textos {
        let p = pasta.join(nome);
        let lido = b::ler_balancete(&p.display().to_string()).unwrap();
        assert_eq!(lido.texto, texto.as_str().unwrap(), "{nome}");
        let esperado = b::ler_balancete_texto(&p.display().to_string(), texto.as_str().unwrap());
        assert_eq!(lido, esperado, "{nome}");
    }
    let _ = std::fs::remove_dir_all(&raiz);
}
