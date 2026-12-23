//! A Conciliação Bancária em Rust tem de dar o mesmo que o `Revisão/conciliação bancaria/conciliacao_bancaria.py`:
//! OFX (vários, FITID repetido, contas diferentes), extrato do Sicoob em Excel (saldo do dia, bloqueio), razão do
//! Domínio (uma ou várias contas, sem saldo anterior), extrato do mês pelo padrão do cadastro, conta do banco,
//! saldo de cada dia, casamento e pagamentos agrupados, os textos da tela e o CSV exportado byte a byte.
//! Roda o Python de verdade (`paridade_conciliacao.py`, que também escreve as planilhas com o openpyxl).

use automacoes::conciliacao::{self as c, Celula, Extrato, Linha, Mov, PorDia, Razao};
use chrono::NaiveDate;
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
    let geral: Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("cadastro/geral/conciliacao_bancaria.json")).unwrap(),
    )
    .unwrap();
    let geral = geral["historicos_conhecidos"].clone();
    let proprios = json!([{"texto": "Tarifa", "explicacao": "tarifa do banco"},
                          {"texto": "DÉB. CONCESSIONÁRIA", "explicacao": "conta de consumo"}]);
    let mut todos = geral.as_array().unwrap().clone();
    todos.extend(proprios.as_array().unwrap().iter().cloned());
    let cel = |tipo: &str, v: Value| json!({"tipo": tipo, "v": v});
    let tecmobil: Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("cadastro/empresas/tecmobil/bancos.json")).unwrap(),
    )
    .unwrap();
    let mut bancos: Vec<Value> = tecmobil
        .as_array()
        .unwrap()
        .iter()
        .map(|b| json!(["razao_varias.xlsx", b]))
        .collect();
    for b in [
        json!({"contabil": "11020", "conta": ""}),
        json!({"contabil": 11012}),
        json!({"conta": "95.678-9"}),
        json!({"conta": "1234-5", "contabil": ""}),
        json!({"conta": ""}),
        json!({"contabil": null, "conta": "x"}),
        json!({"contabil": "99", "conta": "1234-5"}),
    ] {
        bancos.push(json!(["razao_varias.xlsx", b.clone()]));
        bancos.push(json!(["razao_varias.xls", b]));
    }
    bancos.push(json!(["razao.xlsx", {"contabil": "11012"}]));
    bancos.push(json!(["razao.xlsx", {"conta": "95.678-9"}]));
    let excel = "EXTRATOS\\EXCEL\\*95.678-9*.xls*";
    json!({
        "base": base,
        "pasta": "C:\\Clientes\\Tecmobil\\2026\\09-2026",
        "textos": ["  Ação  ", "ÁGUA É", "ﬁ ß", "Débito", "", "PIX RECEB.OUTRA IF", "１２"],
        "numeros": [0.0, 1234567.891, -1500.0, 0.005, 2.675, -0.001, 0.125, 1.005, 35.9, -0.1, 1e15, 12.345],
        "celulas": [cel("texto", json!("1.234,50")), cel("texto", json!("1.234,50D")), cel("texto", json!("1.234,50c")),
                    cel("texto", json!(" - 12 ")), cel("texto", json!("abc")), cel("texto", json!("")),
                    cel("int", json!(5)), cel("num", json!(2.5)), cel("texto", json!("1.2.3")), cel("texto", json!("D")),
                    cel("texto", json!("12DC")), cel("texto", json!("1,2,3")), cel("bool", json!(true)),
                    cel("vazia", Value::Null), cel("texto", json!("01/09/2026")), cel("texto", json!(" 01/09/2026 ")),
                    cel("texto", json!("1/9/2026")), cel("texto", json!("01/09/26")), cel("data", json!("2026-09-30")),
                    cel("texto", json!("-0,50C")), cel("texto", json!("1.000")), cel("num", json!(-0.0))],
        "subconjunto": [[[[0, -300], [1, -500], [2, -200]], -800, 20000],
                        [[[0, -300], [1, -500], [2, -200]], -1000, 20000],
                        [[[0, -300], [1, -500], [2, -200]], -300, 20000],
                        [[[0, -300], [1, -500], [2, -200]], -1, 20000],
                        [[[5, 1], [6, 2], [7, 3], [8, 4]], 7, 20000],
                        [[[5, 1], [6, 2], [7, 3], [8, 4]], 10, 3],
                        [[], 0, 20000],
                        [[[0, 0], [1, 0]], 0, 20000]],
        "extratos": [["ofx/a.ofx", "ofx/b.ofx"], ["ofx/a.ofx"], ["ofx/b.ofx"], ["ofx/a.ofx", "ofx/outra.ofx"],
                     ["ofx/sem_saldo.ofx"], ["ofx/vazio.ofx"], ["sicoob.xlsx"], ["sicoob_sem_ant.xlsx"],
                     ["sicoob_sem_saldo.xlsx"], ["sicoob_sem_cab.xlsx"], ["ofx/a.ofx", "sicoob.xlsx"],
                     ["sicoob.xlsx", "sicoob_sem_ant.xlsx"], ["ofx/notas.txt"], [], ["sicoob.xls"],
                     ["sicoob_sem_ant.xls"], ["sicoob.xls", "ofx/a.ofx"],
                     ["meses/2026/09-2026/EXTRATOS/EXCEL/Extrato 95.678-9 setembro.xlsx"]],
        "razoes": ["razao.xlsx", "razao_varias.xlsx", "razao_sem_saldo.xlsx", "razao_sem_cab.xlsx",
                   "razao_sem_deb.xlsx", "razao_vazio.xlsx", "razao_igual.xlsx", "razao.xls", "razao_varias.xls"],
        "do_mes": [["meses", "09/2026", excel], ["meses", "09/2026", "*\\Itau*.ofx"],
                   ["meses", "09/2026", "**\\Itau*.ofx"], ["meses", "09/2026", "*\\Santander*.ofx"],
                   ["meses", "10/2026", excel], ["meses", "11/2026", "*.ofx"], ["meses", "12/2026", "*.ofx"],
                   ["meses", "09/2026", "EXTRATOS/EXCEL/Extrato 1234-5.xlsx"],
                   ["meses", "09/2026", "EXTRATOS/[E]XCEL/*1234*"], ["meses", "09/2026", "EXTRATOS/[!E]XCEL/*"],
                   ["meses", "09/2026", "FINANCEIRO/Itau?ofx"], ["meses/", "09/2026", "./FINANCEIRO//Santander*"]],
        "bancos": bancos,
        "explicar": [["PIX RDC Automático", geral], ["DEP.CHEQUE BLOQ 123", geral], ["nada", geral],
                     ["tarifa", proprios], ["x", []], ["Déb. Concessionária €", proprios]],
        "comparacoes": [
            {"extrato": ["ofx/a.ofx", "ofx/b.ofx"], "razao": "razao.xlsx", "conta": 0, "conhecidos": todos},
            {"extrato": ["sicoob.xlsx"], "razao": "razao_varias.xlsx", "conta": 0, "conhecidos": geral},
            {"extrato": ["sicoob_sem_ant.xlsx"], "razao": "razao_varias.xlsx", "conta": 1, "conhecidos": []},
            {"extrato": ["ofx/vazio.ofx"], "razao": "razao.xlsx", "conta": 0, "conhecidos": []},
            {"extrato": ["ofx/a.ofx"], "razao": "razao_varias.xlsx", "conta": 1, "conhecidos": proprios},
            {"extrato": ["ofx/vazio.ofx"], "razao": "razao_igual.xlsx", "conta": 0, "conhecidos": []},
            {"extrato": ["sicoob.xlsx"], "razao": "razao.xlsx", "conta": 0, "conhecidos": todos},
            {"extrato": ["ofx/a.ofx", "ofx/b.ofx"], "razao": "razao.xls", "conta": 0, "conhecidos": todos},
            {"extrato": ["sicoob.xls"], "razao": "razao_varias.xls", "conta": 0, "conhecidos": geral},
            {"extrato": ["sicoob_sem_ant.xls"], "razao": "razao_varias.xls", "conta": 1, "conhecidos": []},
        ],
        "empresas": ["Tecmobil", "cd produtos", "Perrone Móveis", "Ninguém"],
    })
}

fn tenta<T: Into<Value>>(x: Result<T, c::Erro>) -> Value {
    match x {
        Ok(v) => json!({"ok": v.into()}),
        Err(e) => json!({"erro": e.0}),
    }
}

fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn mov(m: &Mov) -> Value {
    json!([iso(m.data), m.valor, m.historico, m.doc, m.saldo, m.cpart])
}

fn extrato(o: &Extrato) -> Value {
    json!({"banco": o.banco, "conta": o.conta, "movs": o.movs.iter().map(mov).collect::<Vec<_>>(),
           "saldo_final": o.saldo_final, "data_saldo": iso(o.data_saldo), "depois": o.depois,
           "saldo_anterior": o.saldo_anterior,
           "saldos_dia": o.saldos_dia.as_ref().map(|s| s.iter().map(|(k, v)| json!([iso(*k), v])).collect::<Vec<_>>()),
           "outros_saldos": o.outros_saldos.iter().map(|(d, h, v)| json!([iso(*d), h, v])).collect::<Vec<_>>()})
}

fn razao(r: &Razao) -> Value {
    json!({"info": r.info.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
           "contas": r.contas.iter().map(|c| json!({"nome": c.nome, "saldo_anterior": c.saldo_anterior,
                                                    "movs": c.movs.iter().map(mov).collect::<Vec<_>>()}))
                     .collect::<Vec<_>>()})
}

fn linha(l: &Linha) -> Value {
    json!({"data": l.data.map(iso), "ext": l.ext, "raz": l.raz, "dif": l.dif, "mudou": l.mudou,
           "mov_ext": l.mov_ext, "mov_raz": l.mov_raz, "n_ext": l.n_ext, "n_raz": l.n_raz,
           "sem_par": l.sem_par, "agrupados": l.agrupados, "fora": l.fora})
}

fn por_dia(pd: &PorDia) -> Value {
    pd.iter()
        .map(|(k, v)| json!([iso(*k), v.iter().map(mov).collect::<Vec<_>>()]))
        .collect()
}

fn celula(v: &Value) -> Celula {
    let x = &v["v"];
    match v["tipo"].as_str().unwrap() {
        "vazia" => Celula::Vazia,
        "texto" => Celula::Texto(x.as_str().unwrap().to_string()),
        "int" => Celula::Int(x.as_i64().unwrap()),
        "num" => Celula::Num(x.as_f64().unwrap()),
        "bool" => Celula::Bool(x.as_bool().unwrap()),
        "data" => Celula::Data(NaiveDate::parse_from_str(x.as_str().unwrap(), "%Y-%m-%d").unwrap()),
        t => panic!("tipo {t}"),
    }
}

fn textos(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}

fn lado(l: &[c::LinhaLado]) -> Value {
    l.iter().map(|(cor, v)| json!([cor.nome(), v])).collect()
}

fn dias(l: &[(usize, c::Cor, [String; 9])]) -> Value {
    l.iter()
        .map(|(i, cor, v)| json!([i, cor.nome(), v]))
        .collect()
}

fn rust(casos: &Value) -> Value {
    let pasta = casos["pasta"].as_str().unwrap();
    let mut saida = json!({});
    let ts = textos(&casos["textos"]);
    saida["norm"] = json!(ts.iter().map(|t| c::norm(t)).collect::<Vec<_>>());
    let ns: Vec<f64> = serde_json::from_value(casos["numeros"].clone()).unwrap();
    saida["brl"] = json!(ns.iter().map(|v| c::brl(*v)).collect::<Vec<_>>());
    saida["centavos"] = json!(ns.iter().map(|v| c::centavos(*v)).collect::<Vec<_>>());
    let cels: Vec<Celula> = casos["celulas"]
        .as_array()
        .unwrap()
        .iter()
        .map(celula)
        .collect();
    saida["valor"] = cels.iter().map(|x| tenta(c::valor(x))).collect();
    saida["como_data"] = cels
        .iter()
        .map(|x| json!(c::como_data(x).map(iso)))
        .collect();
    saida["subconjunto"] = casos["subconjunto"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let itens: Vec<(usize, i64)> = serde_json::from_value(s[0].clone()).unwrap();
            json!(c::subconjunto(
                &itens,
                s[1].as_i64().unwrap(),
                s[2].as_u64().unwrap() as usize
            ))
        })
        .collect();
    saida["extratos"] = casos["extratos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ps| {
            let ps = textos(ps);
            match c::ler_extrato(&ps) {
                Ok(o) => {
                    let (a, b, av) = c::info_extrato(&o, &ps, pasta);
                    json!({"ok": extrato(&o), "info": [a, b, av]})
                }
                Err(e) => json!({"erro": e.0}),
            }
        })
        .collect();
    saida["razoes"] = textos(&casos["razoes"])
        .iter()
        .map(|p| match c::ler_razao(p) {
            Ok(r) => json!({"ok": razao(&r), "info": c::info_razao(&r)}),
            Err(e) => json!({"erro": e.0}),
        })
        .collect();
    saida["do_mes"] = casos["do_mes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            tenta(c::extrato_do_mes(
                d[0].as_str().unwrap(),
                d[1].as_str().unwrap(),
                d[2].as_str().unwrap(),
            ))
        })
        .collect();
    saida["conta_do_banco"] = casos["bancos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            let r = c::ler_razao(b[0].as_str().unwrap()).unwrap();
            json!(c::conta_do_banco(&r.contas, &b[1]))
        })
        .collect();
    saida["explicar"] = casos["explicar"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            json!(c::explicar(
                e[0].as_str().unwrap(),
                e[1].as_array().unwrap()
            ))
        })
        .collect();

    std::fs::create_dir_all("csv").unwrap();
    let mut comps = Vec::new();
    for (k, caso) in casos["comparacoes"].as_array().unwrap().iter().enumerate() {
        let ps = textos(&caso["extrato"]);
        let arq_razao = caso["razao"].as_str().unwrap();
        let conhecidos = caso["conhecidos"].as_array().unwrap();
        let o = c::ler_extrato(&ps).unwrap();
        let rz = c::ler_razao(arq_razao).unwrap();
        let conta = &rz.contas[caso["conta"].as_u64().unwrap() as usize];
        let (linhas, ext_dia, raz_dia) = c::comparar(&o, conta);
        let detalhes: Vec<Value> = linhas
            .iter()
            .map(|l| {
                let (t, le, lr) = c::detalhe_dia(l, &ext_dia, &raz_dia, conhecidos);
                json!([t, lado(&le), lado(&lr)])
            })
            .collect();
        let rot_ext = c::info_extrato(&o, &ps, pasta).0;
        let w = c::linhas_csv(
            &rot_ext,
            arq_razao,
            &conta.nome,
            &linhas,
            &ext_dia,
            &raz_dia,
            conhecidos,
        );
        c::gravar_csv(&format!("csv/{k}.csv"), &w).unwrap();
        comps.push(json!({
            "linhas": linhas.iter().map(linha).collect::<Vec<_>>(),
            "ext_dia": por_dia(&ext_dia), "raz_dia": por_dia(&raz_dia),
            "resumo": c::resumo(&linhas),
            "dias": dias(&c::linhas_dias(&linhas, false)),
            "dias_so": dias(&c::linhas_dias(&linhas, true)),
            "detalhes": detalhes, "csv": w,
        }));
    }
    saida["comparacoes"] = json!(comps);
    let base = Path::new(casos["base"].as_str().unwrap());
    saida["config"] = textos(&casos["empresas"])
        .iter()
        .map(|n| match c::config_da_empresa(base, n) {
            Ok(v) => json!({"ok": v}),
            Err(e) => json!({"erro": e}),
        })
        .collect();
    saida
}

/// Roda o script de teste (ou repete a gravação dele, ver o crate `gravado`); `nome` identifica a chamada.
fn rodar_python(nome: &str, args: &[&std::ffi::OsStr], trabalho: &Path) -> Vec<u8> {
    gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        nome,
        "tests/paridade_conciliacao.py",
    )
    .args(args)
    .pasta(trabalho)
    .saida()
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

#[test]
fn conciliacao_igual_ao_python() {
    // caminho longo da pasta temporária (no Windows ela vem como RUNNER~1, e o Python resolve o nome longo)
    let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let temp = PathBuf::from(
        temp.display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_string(),
    );
    let raiz = temp.join(format!("paridade-conciliacao-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let base = raiz.join("base");
    copiar(&repo().join("cadastro"), &base.join("cadastro"));
    // planilhas feitas uma vez só (o .xlsx guarda a hora em que foi salvo) e copiadas para os dois lados
    let modelo = raiz.join("modelo");
    std::fs::create_dir_all(&modelo).unwrap();
    rodar_python(
        "conciliacao/preparar",
        &["preparar".as_ref(), modelo.as_os_str()],
        &raiz,
    );
    let (tpy, trs) = (raiz.join("python"), raiz.join("rust"));
    copiar(&modelo, &tpy);
    copiar(&modelo, &trs);
    let casos = casos(&base);
    let arq = raiz.join("casos.json");
    std::fs::write(&arq, casos.to_string()).unwrap();
    let py: Value = serde_json::from_slice(&rodar_python(
        "conciliacao/casos",
        &[repo().as_os_str(), arq.as_os_str()],
        &tpy,
    ))
    .unwrap();
    // os caminhos relativos (extratos, razões e os CSV gravados) ficam na pasta de trabalho, como os do Python
    std::env::set_current_dir(&trs).unwrap();
    let rs = rust(&casos);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(
            Path::new(&dir).join("conciliacao_python.json"),
            mostrar(&py),
        )
        .unwrap();
        std::fs::write(Path::new(&dir).join("conciliacao_rust.json"), mostrar(&rs)).unwrap();
    }
    for k in [
        "norm",
        "brl",
        "centavos",
        "valor",
        "como_data",
        "subconjunto",
        "extratos",
        "razoes",
        "do_mes",
        "conta_do_banco",
        "explicar",
        "config",
    ] {
        let (p, r) = (py[k].as_array().unwrap(), rs[k].as_array().unwrap());
        assert_eq!(p.len(), r.len(), "{k}");
        for (i, (x, y)) in p.iter().zip(r).enumerate() {
            assert_eq!(x, y, "{k}[{i}]:\n{}\n---\n{}", mostrar(x), mostrar(y));
        }
    }
    let (pc, rc) = (
        py["comparacoes"].as_array().unwrap(),
        rs["comparacoes"].as_array().unwrap(),
    );
    assert_eq!(pc.len(), rc.len());
    for (i, (p, q)) in pc.iter().zip(rc).enumerate() {
        for (k, v) in p.as_object().unwrap() {
            assert_eq!(
                v,
                &q[k],
                "comparação {i}, {k}:\n{}\n---\n{}",
                mostrar(v),
                mostrar(&q[k])
            );
        }
    }
    let (mut ap, mut ar) = (Vec::new(), Vec::new());
    arvore(&tpy.join("csv"), &tpy, &mut ap);
    arvore(&trs.join("csv"), &trs, &mut ar);
    let nomes = |a: &[(String, Vec<u8>)]| a.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
    assert_eq!(nomes(&ap), nomes(&ar));
    assert_eq!(ap.len(), casos["comparacoes"].as_array().unwrap().len());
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
