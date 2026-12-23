//! A EFD Contribuições em Rust tem de dar o mesmo que o `Efd Contribuições/automacao_efd_contribuicoes.py`. Roda o
//! Python de verdade (`paridade_efd_contribuicoes.py`, que também escreve os recibos em PDF com o reportlab) nos
//! mesmos casos, em duas partes:
//! - a regra: recibo lido do texto, qual recibo da pasta vale, conferências, linhas do TXT, tabela do histórico,
//!   texto do "Simular" e da confirmação, e o TXT e o `efd_historico.json` gravados. O Rust lê os recibos pelo texto
//!   que o pypdf tirou, então esta parte não depende do leitor de PDF;
//! - o leitor: cada recibo lido do PDF pelo pdfium dá o mesmo que lido do texto do pypdf. Precisa do pdfium
//!   (`PDFIUM_DIR`, ou o `nativo/pdfium` que o `gerar_nativo.ps1` baixa).

use automacoes::efd_contribuicoes as e;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// O repo como o Python o viu na gravação (dados congelados em `crates/gravado/repo/`).
fn repo() -> PathBuf {
    gravado::repo()
}

/// Copia a pasta mantendo a data de modificação (a automação escolhe o recibo mais novo por ela).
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
    let cr = "Cd Produtos";
    let b = json!({"pasta": "clientes/cr"});
    let hist = json!({cr: {"08/2026": {"pis_recolher": 1500.5, "cofins_recolher": 20, "arquivo": "RECIBO.pdf",
                                       "gerado_em": "01/09/2026 08:00"},
                           "09/2026": {"pis_recolher": 0.0, "cofins_recolher": 1234567.891},
                           "12/2025": {"pis_recolher": 1, "cofins_recolher": 2, "arquivo": "x", "gerado_em": "y"}},
                       "Outra": {"09/2026": {"pis_recolher": 1, "cofins_recolher": 1}}});
    let apurar =
        |comp: &str, emp: Value| json!({"empresa": cr, "comp": comp, "emp": emp, "hist": {}});
    let rotulos = "Crédito disponível do período R$ 1,00 R$ 2,00\nContribuição apurada R$ 3,00 R$ 4,00\n\
                   Créditos descontados R$ 1,00 R$ 2,00\nRetenções e outras deduções R$ 0,00 R$ 0,00\n\
                   Contribuição a recolher R$ 2,00 R$ 2,00\n";
    let cab = "RECIBO DE ENTREGA DA EFD-CONTRIBUIÇÕES\nContribuinte:   Fulano   de Tal  LTDA \nCNPJ 12.345.678/0001-90\n\
               Período de apuração: 01/03/2026 a 31/03/2026\nTipo: RETIFICADORA\n";
    json!({
        "base": base,
        "textos": ["Contribuições", "ação Ç ñ", "ﬁ ß", "", "CRÉDITO DISPONÍVEL"],
        "recibos_texto": [
            format!("{cab}Regime de apuração não-cumulativo\n{rotulos}Saldo de créditos para períodos futuros R$ 5,00 R$ 6,00"),
            format!("{cab}Regime de apuração não-cumulativo\r\n{rotulos}"),
            format!("{cab}{rotulos}"),
            format!("{cab}Regime de apuração não-cumulativo\n{}", rotulos.replace("Contribuição a recolher", "Total")),
            format!("{cab}NAO-CUMULATIVO\n{rotulos}REGIME DE APURACAO CUMULATIVO\nContribuição apurada R$ 9,99 R$ 8,88\n\
                     PREVIDENCIÁRIA SOBRE RECEITAS\nContribuição previdenciária a recolher R$ 1,00 R$ 77,77\n\
                     Contribuição apurada sobre receitas R$ 5,00 R$ 5,00"),
            format!("{cab}NAO-CUMULATIVO\nCrédito disponível R$ -1.234,56\n{rotulos}"),
            "Recibo de entrega de outra coisa".to_string(),
            format!("RECIBO DE ENTREGA CONTRIBUICOES\ncontribuinte: x\u{2028}y\nNAO-CUMULATIVO\n{rotulos}"),
        ],
        "apurar": [
            json!({"empresa": cr, "comp": "09/2026", "emp": b, "hist": hist, "gravar": "efd_historico.json"}),
            json!({"empresa": cr, "comp": "09/2026", "emp": b, "hist": {}, "gravar": "efd_historico.json"}),
            apurar("10/2026", b.clone()),
            apurar("11/2026", b.clone()),
            apurar("12/2026", b.clone()),
            apurar("08/2026", b.clone()),
            apurar("07/2026", b.clone()),
            apurar("06/2026", b.clone()),
            apurar("05/2026", b.clone()),
            apurar("04/2026", b.clone()),
            apurar("13/2026", b.clone()),
            apurar("09/2026", json!({"pasta": "clientes/cr", "lancamentos": [
                {"valor": "pis_apurada", "debito": "1", "credito": "2", "historico": "PIS {competencia} {mm}/{aaaa} {{x}}"},
                {"valor": "pis_xyz", "debito": "1", "credito": "2", "historico": "x"}]})),
            apurar("08/2026", json!({"pasta": "clientes/cr", "filial": "999", "lancamentos": [
                {"valor": "cofins_saldo", "debito": "7", "credito": "8", "historico": "SALDO {mm}"},
                {"valor": "pis_recolher", "debito": "9", "credito": "10", "historico": "RECOLHER {aaaa}"}]})),
        ]
    })
}

fn recibo(r: &e::Recibo) -> Value {
    json!({"periodo": r.periodo, "contribuinte": r.contribuinte, "cnpj": r.cnpj, "tipo": r.tipo,
           "valores": r.valores})
}

fn rust(casos: &Value, ler: &dyn Fn(&str) -> Result<e::Recibo, e::Erro>) -> Value {
    let mut saida = json!({});
    saida["sem_acento"] = casos["textos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!(e::sem_acento(t.as_str().unwrap())))
        .collect();
    saida["recibos_texto"] = casos["recibos_texto"]
        .as_array()
        .unwrap()
        .iter()
        .map(
            |t| match e::ler_recibo_texto(t.as_str().unwrap(), "recibo.pdf") {
                Ok(r) => recibo(&r),
                Err(x) => json!({"erro": x.0}),
            },
        )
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
                item["r"] = json!({"arquivo": a.arquivo, "recibo": recibo(&a.recibo), "avisos": a.avisos,
                                   "notas": a.notas, "linhas": a.linhas});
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
        "tests/paridade_efd_contribuicoes.py",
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

/// Monta `raiz/modelo` com os recibos (pelo Python) e devolve o texto que o pypdf tirou de cada PDF (caminho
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

/// O recibo lido do texto que o pypdf tirou (no lugar do `ler_recibo`, que lê o PDF pelo pdfium).
fn ler_pelo_pypdf(
    textos: &serde_json::Map<String, Value>,
) -> impl Fn(&str) -> Result<e::Recibo, e::Erro> + '_ {
    move |arq| {
        let chave = arq.replace('\\', "/");
        let chave = chave.trim_start_matches("./");
        let texto = textos[chave].as_str().unwrap();
        e::ler_recibo_texto(texto, &automacoes::caminho::nome(arq))
    }
}

#[test]
fn pdfium_le_o_mesmo_que_o_pypdf() {
    assert!(
        leitura::pdf::disponivel(),
        "pdfium não encontrado: aponte PDFIUM_DIR para a pasta do pdfium.dll / libpdfium.so"
    );
    let raiz = temp().join(format!("paridade-efd-pdf-{}", std::process::id()));
    let textos = preparar("efd_contribuicoes/pdfium_le_o_mesmo_que_o_pypdf", &raiz);
    assert!(textos.len() > 5);
    let modelo = raiz.join("modelo");
    let ler = ler_pelo_pypdf(&textos);
    for rel in textos.keys() {
        let arq = modelo.join(rel).display().to_string();
        let lido = |r: Result<e::Recibo, e::Erro>| match r {
            Ok(r) => recibo(&r),
            Err(x) => json!({"erro": x.0}),
        };
        assert_eq!(
            lido(ler(rel)),
            lido(e::ler_recibo(&arq)),
            "{rel}:\npypdf:\n{}\n---\npdfium:\n{}",
            textos[rel].as_str().unwrap(),
            leitura::pdf::texto(Path::new(&arq)).unwrap()
        );
    }
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn efd_contribuicoes_igual_ao_python() {
    let temp = temp();
    let raiz = temp.join(format!("paridade-efd-contribuicoes-{}", std::process::id()));
    let textos = preparar("efd_contribuicoes/efd_contribuicoes_igual_ao_python", &raiz);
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
        "efd_contribuicoes/casos",
        &[repo().as_os_str(), arq.as_os_str()],
        &tpy,
    ))
    .unwrap();
    // os caminhos relativos (recibos, TXT e histórico) ficam na pasta de trabalho, como os do Python
    std::env::set_current_dir(&trs).unwrap();
    let rs = rust(&c, &ler_pelo_pypdf(&textos));
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(
            Path::new(&dir).join("efd_contribuicoes_python.json"),
            mostrar(&py),
        )
        .unwrap();
        std::fs::write(
            Path::new(&dir).join("efd_contribuicoes_rust.json"),
            mostrar(&rs),
        )
        .unwrap();
    }
    for k in ["sem_acento", "recibos_texto", "empresas"] {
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
