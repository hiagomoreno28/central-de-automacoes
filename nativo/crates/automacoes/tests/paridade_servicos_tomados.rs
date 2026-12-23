//! A Conferência de Serviços Tomados em Rust tem de dar o mesmo que o `Revisão/Serviços Tomados/conferencia_servicos.py`
//! e o `modelos_nfse.py`: a leitura de cada nota por todos os modelos do `cadastro/geral/modelos_servicos_tomados.json`
//! (as notas reais de testes/notas_servicos e variações delas), o que não é NFS-e, a chave nacional, a relação do
//! Domínio (por nota, lida na ordem do PDF, e por fornecedor), os nomes parecidos, a pasta do mês com todo tipo de
//! arquivo, a conferência (por nota, por fornecedor, sem relação, apelidos, tolerância), a tabela da tela, as pastas
//! do mês pelo cadastro e o CSV byte a byte. Roda o Python de verdade (`paridade_servicos_tomados.py`, que também
//! escreve as notas e as relações em PDF e lê o texto com o pdfplumber; o pdfium é conferido no 2º teste).

use automacoes::servicos_tomados::modelos::{self as m, Nota};
use automacoes::servicos_tomados::{self as s, Entrada, Item};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const TECMOBIL: &str = "60111222000103";

/// O repo como o Python o viu na gravação (dados congelados em `crates/gravado/repo/`).
fn repo() -> PathBuf {
    gravado::repo()
}

/// Roda o script de teste (ou repete a gravação dele, ver o crate `gravado`); `nome` identifica a chamada.
fn rodar_python(nome: &str, args: &[&std::ffi::OsStr], trabalho: &Path) -> Vec<u8> {
    gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        nome,
        "tests/paridade_servicos_tomados.py",
    )
    .args(args)
    .pasta(trabalho)
    .saida()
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

/// Escreve a pasta do mês e as relações em `pasta` e devolve o texto que o pdfplumber tirou de cada PDF
/// (caminho relativo -> {tudo, normal, fluxo}).
fn preparar(nome: &str, pasta: &Path, trabalho: &Path) -> Map<String, Value> {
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

fn mostrar(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap()
}

/// Compara item a item, para a mensagem dizer onde difere (número: pelo valor, 0 e 0.0 são o mesmo).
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
        (Value::Number(a), Value::Number(b)) => {
            assert_eq!(a.as_f64(), b.as_f64(), "{k}: {a} x {b}")
        }
        _ => assert_eq!(p, r, "{k}:\n{}\n---\n{}", mostrar(p), mostrar(r)),
    }
}

fn texto(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
}

/// A nota dos casos do Python (`Nota(modelo="teste", **campos)`).
fn nota_de(c: &Value) -> Nota {
    Nota {
        modelo: "teste".into(),
        prestador_cnpj: texto(&c["prestador_cnpj"]),
        prestador_nome: texto(&c["prestador_nome"]),
        numero: texto(&c["numero"]),
        valor_servico: num(&c["valor_servico"]),
        iss: num(&c["iss"]),
        iss_retido: c["iss_retido"].as_bool(),
        irrf: num(&c["irrf"]),
        inss: num(&c["inss"]),
        pis: num(&c["pis"]),
        cofins: num(&c["cofins"]),
        csll: num(&c["csll"]),
        csrf: num(&c["csrf"]),
        ..Nota::default()
    }
}

fn situacao(v: &Value) -> Option<&'static str> {
    let t = v.as_str()?;
    [
        s::CONFERIDA,
        s::DIVERGENTE,
        s::NAO_LANCADA,
        s::DUPLICADA,
        s::NAO_CONFERIDA,
        s::IGNORADO,
        s::SEM_ARQUIVO,
    ]
    .into_iter()
    .find(|x| *x == t)
}

fn itens_json(itens: &[Item]) -> Value {
    Value::Array(
        itens
            .iter()
            .map(|it| {
                json!({"arquivo": it.nome(), "situacao": it.situacao, "nota": it.nota.as_ref().map(Nota::json),
                       "obs": it.obs, "dominio": it.dominio})
            })
            .collect(),
    )
}

fn relacao_json(r: &[Entrada]) -> Value {
    Value::Array(r.iter().map(Entrada::json).collect())
}

fn caso(
    nome: &str,
    itens: &mut [Item],
    relacao: &mut [Entrada],
    tol: f64,
    apelidos: Option<&Value>,
    sem: bool,
) -> Value {
    let sobras = if sem {
        s::sem_relacao(itens)
    } else {
        s::conferir(itens, relacao, tol, apelidos)
    };
    let csv = Path::new("csv").join("rs").join(format!("{nome}.csv"));
    std::fs::create_dir_all(csv.parent().unwrap()).unwrap();
    s::exportar_csv(&csv.display().to_string(), itens, &sobras, relacao).unwrap();
    let mut tabela = Map::new();
    for f in std::iter::once("Todas").chain(s::ORDEM) {
        let linhas: Vec<Value> = s::linhas_tabela(itens, &sobras, relacao, f)
            .iter()
            .map(|l| json!([l.id(), l.situacao, l.valores]))
            .collect();
        tabela.insert(f.into(), Value::Array(linhas));
    }
    json!({"itens": itens_json(itens), "sobras": sobras, "relacao": relacao_json(relacao),
           "resumo": s::texto_resumo(itens, &sobras), "tabela": tabela})
}

fn leitura(
    t: &str,
    regras: &m::Regras,
    por_nota: &Map<String, Value>,
    por_forn: &Map<String, Value>,
) -> Value {
    let linhas = m::linhas_com_texto(t);
    let mut por_modelo = Map::new();
    for modelo in regras.notas.iter().chain([&regras.generico]) {
        let mut n = Nota {
            modelo: modelo.nome.clone(),
            ..Nota::default()
        };
        modelo.ler(&linhas, &mut n, TECMOBIL);
        por_modelo.insert(modelo.nome.clone(), n.json());
    }
    json!({"modelos": por_modelo, "nota": m::ler_nota(t, TECMOBIL, regras).json(),
           "nota_sem_tomador": m::ler_nota(t, "", regras).json(),
           "identificar": m::identificar(t, regras).nome, "nao_servico": m::nao_servico(t, regras),
           "chave": m::chave_nacional(t).map(|(c, n, a)| json!({"cnpj": c, "numero": n, "aamm": a})),
           "tokens": linhas.iter().map(|l| m::tokens(l)).collect::<Vec<_>>(),
           "compacto": linhas.iter().take(20).map(|l| m::compacto(l)).collect::<Vec<_>>(),
           "relacao_por_nota": relacao_json(&s::ler_relacao(t, por_nota).unwrap()),
           "relacao_por_fornecedor": relacao_json(&s::ler_relacao(t, por_forn).unwrap())})
}

#[test]
fn servicos_tomados_igual_ao_python() {
    let raiz = temp().join(format!("paridade-servicos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    std::fs::create_dir_all(&raiz).unwrap();
    let arq = raiz.join("arq");
    let textos = preparar(
        "servicos_tomados/servicos_tomados_igual_ao_python",
        &arq,
        &raiz,
    );
    assert_eq!(textos.len(), 18);
    std::fs::write(
        raiz.join("textos.json"),
        Value::Object(textos.clone()).to_string(),
    )
    .unwrap();
    let saida = rodar_python(
        "servicos_tomados/casos",
        &[
            repo().as_os_str(),
            arq.as_os_str(),
            raiz.join("textos.json").as_os_str(),
        ],
        &raiz,
    );
    let py: Value = serde_json::from_slice(&saida).unwrap();
    std::env::set_current_dir(&raiz).unwrap();

    let regras = m::carregar(&repo()).unwrap();
    let (por_nota, por_forn) = (regras.relacoes[0].clone(), regras.relacoes[1].clone());
    let ler = |p: &Path| -> Result<String, String> {
        let rel = p
            .strip_prefix(&arq)
            .unwrap()
            .display()
            .to_string()
            .replace('\\', "/");
        Ok(texto(&textos[&rel]["tudo"]))
    };
    let ler_rel = |p: &Path, fluxo: bool| -> Result<String, String> {
        let rel = p
            .strip_prefix(&arq)
            .unwrap()
            .display()
            .to_string()
            .replace('\\', "/");
        Ok(texto(&textos[&rel][if fluxo { "fluxo" } else { "normal" }]))
    };
    let mut rs = Map::new();
    rs.insert("textos".into(), py["textos"].clone());

    // leitura das notas
    let mut leituras = Map::new();
    for (nome, t) in py["textos"].as_object().unwrap() {
        leituras.insert(
            nome.clone(),
            leitura(t.as_str().unwrap(), &regras, &por_nota, &por_forn),
        );
    }
    rs.insert("leituras".into(), Value::Object(leituras));
    let valores: Vec<Value> = py["valores"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            let t = l[0].as_str();
            json!([
                l[0],
                m::valor(t),
                t.and_then(m::retido),
                m::digitos(t.unwrap_or_default())
            ])
        })
        .collect();
    rs.insert("valores".into(), json!(valores));
    rs.insert("relacao_fonte".into(), py["relacao_fonte"].clone());

    // relação do Domínio
    let fonte = texto(&py["relacao_fonte"]);
    let entradas_txt = std::fs::read_to_string(
        repo().join("testes/notas_servicos/acompanhamento_entradas_fluxo.txt"),
    )
    .unwrap();
    let rel_forn_txt = s::ler_relacao(&fonte, &por_forn).unwrap();
    let rel_nota_txt = s::ler_relacao(&entradas_txt, &por_nota).unwrap();
    rs.insert(
        "relacao_texto".into(),
        json!({"por_fornecedor": relacao_json(&rel_forn_txt), "por_nota": relacao_json(&rel_nota_txt)}),
    );
    let fiscal = arq.join("empresa/2026/08-2026/FISCAL");
    let rel_nota = s::ler_relacao_pdf(
        &fiscal.join("Acompanhamento de Entradas.pdf"),
        &regras,
        &ler_rel,
    )
    .unwrap();
    let rel_forn = s::ler_relacao_pdf(
        &fiscal.join("Servicos Tomados por fornecedor.pdf"),
        &regras,
        &ler_rel,
    )
    .unwrap();
    rs.insert(
        "relacao_pdf".into(),
        json!({"por_nota": relacao_json(&rel_nota), "por_fornecedor": relacao_json(&rel_forn)}),
    );

    // nomes
    let nomes: Vec<Value> = py["nomes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| json!([l[0], s::chave_nome(l[0].as_str().unwrap())]))
        .collect();
    rs.insert("nomes".into(), json!(nomes));
    let parecidos: Vec<Value> = py["parecidos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            json!([
                l[0],
                l[1],
                s::parecido(l[0].as_str().unwrap(), l[1].as_str().unwrap())
            ])
        })
        .collect();
    rs.insert("parecidos".into(), json!(parecidos));

    // conferência
    let pasta_nf = arq.join("empresa/2026/08-2026/NF");
    let lidos = || s::ler_pasta(&pasta_nf, TECMOBIL, &|_| {}, &regras, &ler);
    let mut casos = Map::new();
    let avisos = std::cell::RefCell::new(Vec::new());
    let itens = s::ler_pasta(
        &pasta_nf,
        TECMOBIL,
        &|t| avisos.borrow_mut().push(t),
        &regras,
        &ler,
    );
    rs.insert(
        "pasta".into(),
        json!({"itens": itens_json(&itens), "avisos": avisos.into_inner()}),
    );
    rs.insert(
        "pasta_sem_tomador".into(),
        itens_json(&s::ler_pasta(&pasta_nf, "", &|_| {}, &regras, &ler)),
    );
    casos.insert(
        "pasta por nota".into(),
        caso(
            "pasta por nota",
            &mut lidos(),
            &mut rel_nota.clone(),
            s::TOL,
            None,
            false,
        ),
    );
    casos.insert(
        "pasta por fornecedor".into(),
        caso(
            "pasta por fornecedor",
            &mut lidos(),
            &mut rel_forn.clone(),
            s::TOL,
            None,
            false,
        ),
    );
    casos.insert(
        "pasta sem relação".into(),
        caso(
            "pasta sem relação",
            &mut lidos(),
            &mut Vec::new(),
            s::TOL,
            None,
            true,
        ),
    );
    casos.insert(
        "pasta relação vazia".into(),
        caso(
            "pasta relação vazia",
            &mut lidos(),
            &mut Vec::new(),
            s::TOL,
            None,
            false,
        ),
    );
    let ap = json!({"GALENA E SILVA - AFIACAO DE FERRAMENTAS LTDA": "07.222.444/0001-10"});
    casos.insert(
        "pasta tolerância".into(),
        caso(
            "pasta tolerância",
            &mut lidos(),
            &mut rel_nota.clone(),
            50.0,
            Some(&ap),
            false,
        ),
    );
    let mut entradas = Map::new();
    for (nome, qual, apelidos) in [
        (
            "fornecedor",
            "fornecedor",
            json!({"VOTUPORANGA SBSG LTDA": "04.222.333/0001-16"}),
        ),
        ("por nota", "nota", json!({})),
    ] {
        let defs = py["entradas"][nome].clone();
        entradas.insert(nome.into(), defs.clone());
        let montar = || -> Vec<Item> {
            defs.as_array()
                .unwrap()
                .iter()
                .map(|d| Item {
                    arquivo: PathBuf::from(texto(&d[0])),
                    situacao: situacao(&d[1]),
                    nota: d[2].is_object().then(|| nota_de(&d[2])),
                    obs: String::new(),
                    dominio: None,
                })
                .collect()
        };
        let rel = if qual == "fornecedor" {
            &rel_forn_txt
        } else {
            &rel_nota_txt
        };
        casos.insert(
            nome.into(),
            caso(
                nome,
                &mut montar(),
                &mut rel.clone(),
                s::TOL,
                Some(&apelidos),
                false,
            ),
        );
        let sem = format!("{nome} sem apelidos");
        casos.insert(
            sem.clone(),
            caso(&sem, &mut montar(), &mut rel.clone(), s::TOL, None, false),
        );
    }
    rs.insert("casos".into(), Value::Object(casos));
    rs.insert("entradas".into(), Value::Object(entradas));

    // pastas do mês e textos da tela
    let empresa = arq.join("empresa").display().to_string();
    let cfg = s::config_da_empresa(&repo(), "Tecmobil").unwrap().unwrap();
    let cfgs = [
        ("tecmobil", cfg.clone()),
        ("vazio", json!({})),
        (
            "outro",
            json!({"pasta_notas": "{aaaa}/{mm}-{aaaa}/NF/antigas",
                   "relacao": ["{aaaa}/{mm}-{aaaa}/FISCAL/*fornecedor*.pdf", "*.pdf", "{aaaa}/{mm}-{aaaa}/FISCAL/[AS]*.pdf"]}),
        ),
        (
            "sem relação",
            json!({"relacao": ["{aaaa}/{mm}-{aaaa}/NADA/*.pdf"]}),
        ),
    ];
    let meses = [
        "08/2026",
        "8/2026",
        " 08/2026 ",
        "07/2026",
        "13/2026",
        "082026",
        "",
        "09/2026",
    ];
    let mut pastas = Map::new();
    for (k, c) in &cfgs {
        let mut porm = Map::new();
        for mes in meses {
            let r = s::pastas_do_mes(&empresa, c, mes).map(|(n, r)| {
                json!([
                    n.map(|p| p.display().to_string()),
                    r.map(|p| p.display().to_string())
                ])
            });
            porm.insert(mes.into(), json!(r));
        }
        pastas.insert((*k).into(), Value::Object(porm));
    }
    rs.insert("pastas".into(), Value::Object(pastas));
    rs.insert("cfg".into(), cfg);
    let nota_sp = Nota {
        modelo: "NFS-e São Paulo".into(),
        ..Nota::default()
    };
    let nome_csv = ["08/2026", "", "8-2026"].map(s::nome_csv);
    let cnpj = [
        "60111222000103",
        "12345678901",
        "123",
        "",
        "60.111.222/0001-03",
    ]
    .map(s::fmt_cnpj);
    let brl = [Some(0.0), Some(1234.5), Some(-0.004), Some(1e7), None, None].map(s::brl);
    rs.insert(
        "telas".into(),
        json!({"cabecalho": s::cabecalho_texto(Some(&nota_sp)), "cabecalho_vazio": s::cabecalho_texto(None),
               "nome_csv": nome_csv, "cnpj": cnpj, "brl": brl}),
    );

    let rs = Value::Object(rs);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(Path::new(&dir).join("servicos_python.json"), mostrar(&py)).unwrap();
        std::fs::write(Path::new(&dir).join("servicos_rust.json"), mostrar(&rs)).unwrap();
    }
    for (k, v) in py.as_object().unwrap() {
        igual(k, v, &rs[k]);
    }
    // os casos passam por todas as situações
    let todos = mostrar(&rs["casos"]);
    for t in [
        s::CONFERIDA,
        s::DIVERGENTE,
        s::NAO_LANCADA,
        s::DUPLICADA,
        s::NAO_CONFERIDA,
        s::IGNORADO,
        "talvez DIADEMAS 691.pdf (não lido)",
        "número: nota",
        "soma das 2 notas = Domínio",
        "bate sem esta nota",
        "nota de outro tomador",
        "não é PDF",
        "o Domínio tem deste fornecedor a nota",
    ] {
        assert!(todos.contains(t), "nenhum caso com {t}");
    }
    // o CSV de cada caso, byte a byte
    for nome in rs["casos"].as_object().unwrap().keys() {
        let (a, b) = (
            std::fs::read(Path::new("csv/py").join(format!("{nome}.csv"))).unwrap(),
            std::fs::read(Path::new("csv/rs").join(format!("{nome}.csv"))).unwrap(),
        );
        assert!(
            a == b,
            "CSV {nome}:\n{}\n---\n{}",
            String::from_utf8_lossy(&a),
            String::from_utf8_lossy(&b)
        );
    }
    std::env::set_current_dir(std::env::temp_dir()).unwrap();
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn pdfium_le_as_notas_e_a_relacao_como_o_pdfplumber() {
    assert!(
        leitura::pdf::disponivel(),
        "pdfium não encontrado: aponte PDFIUM_DIR para a pasta do pdfium.dll / libpdfium.so"
    );
    let raiz = temp().join(format!("paridade-servicos-pdfium-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    std::fs::create_dir_all(&raiz).unwrap();
    let arq = raiz.join("arq");
    let textos = preparar(
        "servicos_tomados/pdfium_le_as_notas_e_a_relacao_como_o_pdfplumber",
        &arq,
        &raiz,
    );
    for (nome, t) in &textos {
        let p = arq.join(nome);
        assert_eq!(s::ler_pdf(&p).unwrap(), texto(&t["tudo"]), "{nome} (tudo)");
        for (forma, fluxo) in [("normal", false), ("fluxo", true)] {
            assert_eq!(
                s::ler_pdf_relacao(&p, fluxo).unwrap(),
                texto(&t[forma]),
                "{nome} ({forma})"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&raiz);
}
