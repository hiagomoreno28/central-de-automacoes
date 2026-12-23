//! A EFD ICMS em Rust tem de dar o mesmo que o `Efd Icms/automacao_efd_icms.py`. Roda o Python de verdade
//! (`paridade_efd_icms.py`, que também escreve os PDFs de apuração do ICMS e do IPI com o reportlab) nos mesmos
//! casos, em duas partes:
//! - a regra: apuração lida do texto, quais PDFs da pasta valem (CNPJ, período, o mais recente), conferências do
//!   ICMS e do IPI, linhas do TXT, tabela do histórico, texto do "Simular" e da confirmação, e o TXT e o
//!   `efd_icms_historico.json` gravados. O Rust lê os PDFs pelo texto que o pypdf tirou, então esta parte não
//!   depende do leitor de PDF;
//! - o leitor: o texto de cada PDF pelo pdfium dá a mesma apuração que o do pypdf. Precisa do pdfium
//!   (`PDFIUM_DIR`, ou o `nativo/pdfium` que o `gerar_nativo.ps1` baixa).

use automacoes::efd_icms as e;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// O repo como o Python o viu na gravação (dados congelados em `crates/gravado/repo/`).
fn repo() -> PathBuf {
    gravado::repo()
}

/// Copia a pasta mantendo a data de modificação (a automação escolhe o PDF mais novo por ela).
fn copiar(de: &Path, para: &Path) {
    std::fs::create_dir_all(para).unwrap();
    for d in std::fs::read_dir(de).unwrap().flatten() {
        let alvo = para.join(d.file_name());
        if d.path().is_dir() {
            copiar(&d.path(), &alvo);
        } else {
            std::fs::copy(d.path(), &alvo).unwrap();
            let quando = d.metadata().unwrap().modified().unwrap();
            std::fs::File::options()
                .write(true)
                .open(&alvo)
                .unwrap()
                .set_modified(quando)
                .unwrap();
        }
    }
}

fn casos(base: &Path) -> Value {
    let (cr, teb) = ("Cd Produtos", "Tecmobil");
    let pcr = json!({"pasta": "clientes/cr"});
    let pteb = json!({"pasta": "clientes/teb"});
    let hist = json!({cr: {"08/2026": {"recolher": 1500.5, "saldo_credor": 0.0, "lancamentos": 7,
                                       "gerado_em": "01/09/2026 08:00"},
                           "09/2026": {"recolher": 0, "saldo_credor": 1234567.891},
                           "12/2025": {"recolher": 1, "saldo_credor": 2, "lancamentos": "x", "gerado_em": "y"}},
                       "Outra": {"09/2026": {"recolher": 1, "saldo_credor": 1}}});
    let apurar = |emp: &str, comp: &str, e: &Value| json!({"empresa": emp, "comp": comp, "emp": e, "hist": {}});
    let e110 = "REGISTROS FISCAIS DA APURAÇÃO DO ICMS - OPERAÇÕES PRÓPRIAS\nContribuinte:  Fulano   de Tal \n\
                CNPJ 12.345.678/0001-90  INSCRIÇÃO ESTADUAL: 123\nPeríodo de apuração: 01/03/2026 a 31/03/2026\n";
    let valores = |v: &str| {
        [
            "SAÍDAS E PRESTAÇÕES COM DÉBITO",
            "AJUSTES A DÉBITO (DECORRENTES",
            "AJUSTES A DÉBITO DO IMPOSTO",
            "ESTORNOS DE CRÉDITOS",
            "CRÉDITOS POR ENTRADAS",
            "AJUSTES A CRÉDITO (DECORRENTES",
            "AJUSTES A CRÉDITO DO IMPOSTO",
            "ESTORNOS DE DÉBITOS",
            "SALDO CREDOR DO PERÍODO ANTERIOR",
            "SALDO DEVEDOR",
            "TOTAL DAS DEDUÇÕES",
            "ICMS A RECOLHER",
            "SALDO CREDOR A TRANSPORTAR",
            "EXTRA-APURAÇÃO",
        ]
        .iter()
        .map(|r| format!("{r}    {v}\n"))
        .collect::<String>()
    };
    json!({
        "base": base,
        "textos": [
            format!("{e110}{}", valores("1.234,56")),
            format!("{e110}{}", valores("-0,01")),
            format!("{e110}{}DIFAL\n{}", valores("1,00").replace("SALDO DEVEDOR    1,00", "SALDO DEVEDOR    x"), valores("9,00")),
            format!("{e110}{}", valores("1,00 texto")),
            e110.to_string(),
            "outra coisa".to_string(),
            "APURAÇÃO DOS VALORES DE IPI\nCNPJ 1\nSALDO CREDOR DE IPI DE PERIODO ANTERIOR 1,00\nTOTAL DOS DEBITOS DE IPI 5,00\n\
             TOTAL DOS CREDITOS DE IPI 1,00\nOUTROS DEBITOS DE IPI 0,50\nOUTROS CREDITOS DE IPI 0,00\n\
             SALDO CREDOR APURADO 0,00\nSALDO DEVEDOR DE IPI 9,00".to_string(),
            "APURAÇÃO DOS VALORES DE IPI\nTOTAL DOS DEBITOS DE IPI 5,00".to_string(),
        ],
        "apurar": [
            json!({"empresa": cr, "comp": "09/2026", "emp": pcr, "hist": hist, "gravar": "efd_icms_historico.json"}),
            json!({"empresa": cr, "comp": "09/2026", "emp": pcr, "hist": {}, "gravar": "efd_icms_historico.json"}),
            apurar(cr, "10/2026", &pcr),
            apurar(cr, "11/2026", &pcr),
            apurar(cr, "12/2026", &pcr),
            apurar(cr, "06/2026", &pcr),
            apurar(cr, "05/2026", &pcr),
            apurar(cr, "04/2026", &pcr),
            apurar(cr, "9/2026", &pcr),
            json!({"empresa": teb, "comp": "07/2026", "emp": pteb, "hist": {}, "gravar": "teb_historico.json"}),
            apurar(teb, "08/2026", &pteb),
            apurar(teb, "09/2026", &pteb),
            apurar(teb, "10/2026", &pteb),
            apurar(cr, "09/2026", &json!({"pasta": "clientes/cr", "estabelecimentos": [
                {"nome": "MATRIZ", "cnpj": "12.111.333/0001-77", "filial": "1", "lancamentos": [
                    {"valor": "debitos", "debito": "1", "credito": "2", "historico": "ICMS {competencia} {cnpj} {{x}}"}]},
                {"nome": "DILOJA", "cnpj": "12111333000410", "filial": "", "lancamentos": [
                    {"valor": "saldo_transp", "debito": "3", "credito": "4", "historico": "SALDO {mm}/{aaaa}"}]}]})),
            apurar(cr, "09/2026", &json!({"pasta": "clientes/cr", "estabelecimentos": [
                {"nome": "MATRIZ", "cnpj": "12.111.333/0001-77", "filial": "1", "lancamentos": [
                    {"valor": "ipi_debitos", "debito": "1", "credito": "2", "historico": "x"}]}]})),
            apurar(teb, "07/2026", &json!({"pasta": "clientes/teb", "saida": "{pasta_mes}/saida {aaaamm}.txt"})),
        ]
    })
}

fn leitura(r: &e::Leitura) -> Value {
    json!({"periodo": r.periodo, "contribuinte": r.contribuinte, "cnpj": r.cnpj, "ie": r.ie,
           "valores": r.valores, "arquivo_ipi": r.arquivo_ipi})
}

fn lido(r: Result<Option<e::Leitura>, e::Erro>) -> Value {
    match r {
        Ok(Some(l)) => leitura(&l),
        Ok(None) => Value::Null,
        Err(x) => json!({"erro": x.0}),
    }
}

fn rust(casos: &Value, ler: &dyn Fn(&str) -> Result<String, e::Erro>) -> Value {
    let mut saida = json!({});
    saida["textos"] = casos["textos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let t = t.as_str().unwrap();
            json!({"icms": lido(e::ler_apuracao(t, "apuracao.pdf")),
                   "ipi": lido(e::ler_apuracao_ipi(t, "apuracao.pdf"))})
        })
        .collect();
    let (emps, _) = e::empresas_do_cadastro(Path::new(casos["base"].as_str().unwrap()));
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
        let a = e::apurar(&emp, comp, ler);
        let mut item = json!({"historico": e::linhas_historico(&emp, &c["hist"])});
        match &a {
            Err(x) => item["r"] = json!({"erro": x.0}),
            Ok(a) => {
                let ests: Vec<Value> = a
                    .estabelecimentos
                    .iter()
                    .map(|x| json!({"est": x.est, "arquivo": x.arquivo, "apu": leitura(&x.apu)}))
                    .collect();
                item["r"] = json!({"estabelecimentos": ests, "avisos": a.avisos, "notas": a.notas,
                                   "linhas": a.linhas});
                item["simulacao"] = json!(e::texto_simulacao(&emp, comp, a).unwrap());
                item["pergunta"] = json!(e::pergunta_gerar(&emp, comp, a).unwrap());
                if let Some(arq) = c.get("gravar").and_then(Value::as_str) {
                    let mut hist = c["hist"].clone();
                    item["gravado"] = json!(e::gravar(
                        &emp,
                        comp,
                        a,
                        &mut hist,
                        Path::new(arq),
                        "26/10/2026 10:00"
                    )
                    .unwrap());
                    item["pergunta_depois"] = json!(e::pergunta_gerar(&emp, comp, a).unwrap());
                    item["historico_depois"] = json!(e::linhas_historico(&emp, &hist));
                }
            }
        }
        lista.push(item);
    }
    saida["apurar"] = json!(lista);
    saida
}

/// Roda o script de teste (ou repete a gravação dele, ver o crate `gravado`); `nome` identifica a chamada.
fn rodar_python(nome: &str, args: &[&std::ffi::OsStr], trabalho: &Path) -> Vec<u8> {
    gravado::python(
        env!("CARGO_MANIFEST_DIR"),
        nome,
        "tests/paridade_efd_icms.py",
    )
    .args(args)
    .pasta(trabalho)
    .saida()
}

/// Arquivos de uma pasta (caminho relativo -> conteúdo; os PDF ficam de fora); no `.json` o Python grava CRLF no
/// Windows.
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
            if rel.to_lowercase().ends_with(".pdf") {
                continue;
            }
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

/// Pasta temporária com o caminho longo (no Windows ela vem como RUNNER~1, e o Python resolve o nome longo).
fn temp() -> PathBuf {
    let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    PathBuf::from(temp.display().to_string().trim_start_matches(r"\\?\"))
}

/// Monta `raiz/modelo` com os PDFs (pelo Python) e devolve o texto que o pypdf tirou de cada PDF (caminho
/// relativo a `modelo`, com `/`).
fn preparar(nome: &str, raiz: &Path) -> serde_json::Map<String, Value> {
    let _ = std::fs::remove_dir_all(raiz);
    let modelo = raiz.join("modelo");
    std::fs::create_dir_all(&modelo).unwrap();
    let textos = rodar_python(nome, &["preparar".as_ref(), modelo.as_os_str()], raiz);
    match serde_json::from_slice(&textos).unwrap() {
        Value::Object(m) => m,
        _ => panic!("preparar não devolveu os textos"),
    }
}

/// O texto que o pypdf tirou do PDF (no lugar do `texto_pdf`, que lê pelo pdfium).
fn texto_pelo_pypdf(
    textos: &serde_json::Map<String, Value>,
) -> impl Fn(&str) -> Result<String, e::Erro> + '_ {
    move |arq| {
        let chave = arq.replace('\\', "/");
        let chave = chave.trim_start_matches("./");
        Ok(textos[chave].as_str().unwrap().to_string())
    }
}

#[test]
fn pdfium_le_o_mesmo_que_o_pypdf() {
    assert!(
        leitura::pdf::disponivel(),
        "pdfium não encontrado: aponte PDFIUM_DIR para a pasta do pdfium.dll / libpdfium.so"
    );
    let raiz = temp().join(format!("paridade-efd-icms-pdf-{}", std::process::id()));
    let textos = preparar("efd_icms/pdfium_le_o_mesmo_que_o_pypdf", &raiz);
    assert!(textos.len() > 10);
    let modelo = raiz.join("modelo");
    for (rel, py) in &textos {
        let arq = modelo.join(rel).display().to_string();
        let rs = e::texto_pdf(&arq).unwrap();
        let py = py.as_str().unwrap();
        let nome = automacoes::caminho::nome(rel);
        for (a, b) in [
            (
                lido(e::ler_apuracao(py, &nome)),
                lido(e::ler_apuracao(&rs, &nome)),
            ),
            (
                lido(e::ler_apuracao_ipi(py, &nome)),
                lido(e::ler_apuracao_ipi(&rs, &nome)),
            ),
        ] {
            assert_eq!(a, b, "{rel}:\npypdf:\n{py}\n---\npdfium:\n{rs}");
        }
    }
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn efd_icms_igual_ao_python() {
    let temp = temp();
    let raiz = temp.join(format!("paridade-efd-icms-{}", std::process::id()));
    let textos = preparar("efd_icms/efd_icms_igual_ao_python", &raiz);
    let base = raiz.join("base");
    copiar(&repo().join("cadastro"), &base.join("cadastro"));
    let modelo = raiz.join("modelo");
    let (tpy, trs) = (raiz.join("python"), raiz.join("rust"));
    copiar(&modelo, &tpy);
    copiar(&modelo, &trs);
    let c = casos(&base);
    let arq = raiz.join("casos.json");
    std::fs::write(&arq, c.to_string()).unwrap();
    let py: Value = serde_json::from_slice(&rodar_python(
        "efd_icms/casos",
        &[repo().as_os_str(), arq.as_os_str()],
        &tpy,
    ))
    .unwrap();
    // os caminhos relativos (PDFs, TXT e histórico) ficam na pasta de trabalho, como os do Python
    std::env::set_current_dir(&trs).unwrap();
    let rs = rust(&c, &texto_pelo_pypdf(&textos));
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(Path::new(&dir).join("efd_icms_python.json"), mostrar(&py)).unwrap();
        std::fs::write(Path::new(&dir).join("efd_icms_rust.json"), mostrar(&rs)).unwrap();
    }
    for k in ["textos", "empresas"] {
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
    assert_eq!(ap, ar, "arquivos gravados diferentes");
    std::env::set_current_dir(&temp).unwrap();
    let _ = std::fs::remove_dir_all(&raiz);
}
