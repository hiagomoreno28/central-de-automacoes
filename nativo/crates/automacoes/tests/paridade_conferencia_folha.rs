//! A Conferência da Folha em Rust tem de dar o mesmo que o `Revisão/Folha/conferencia_folha.py`: leitura do balancete,
//! os valores tirados dos relatórios (rótulo e coluna, linha de baixo, ocorrência, centro de custo, por empregado com
//! data no mês, férias proporcionais aos dias), vários PDFs do mesmo tipo somados, a conferência de cada conta (com
//! alternativas, sem dados, fórmula errada, conta que não existe, não configurada), as regras do cadastro, os textos
//! da tela e o CSV exportado byte a byte. Roda o Python de verdade (`paridade_conferencia_folha.py`, que também
//! escreve o balancete e os relatórios em PDF no layout do Domínio e lê o texto com o pdfplumber; o pdfium é
//! conferido no 2º teste).

use automacoes::balancete::{Balancete, Conta, ErroFormula};
use automacoes::conferencia_folha::{self as f, Linha, Valor};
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
        "tests/paridade_conferencia_folha.py",
    )
    .args(args)
    .pasta(trabalho)
    .saida()
}

/// Escreve os PDFs em `pasta` e devolve o texto que o pdfplumber tirou de cada um (caminho relativo -> texto).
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

const FOLHA: &str = "Relação da Folha por Empregado";
const FERIAS: &str = "Relação de Férias Calculadas";
const RESC: &str = "Relação de Rescisões Calculadas";
const RESUMO: &str = "Resumo da Folha";
const M: &str = "09-2026/FOLHA/MATRIZ/";
const A: &str = "09-2026/FOLHA/AGROLAR/";
const T: &str = "tecmobil/06-2026/";

fn casos(base: &Path, textos: &serde_json::Map<String, Value>) -> Value {
    let padrao = f::padrao();
    let cad = |nome: &str| f::regras_da_empresa(base, nome).unwrap().unwrap().0;
    let mut cfgs: Vec<Value> = padrao["valores"]
        .as_object()
        .unwrap()
        .values()
        .map(|c| json!([c, "09/2026"]))
        .collect();
    for (c, comp) in [
        (
            json!({"relatorio": FOLHA, "rotulo": "Total:", "coluna": -1}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Total:", "coluna": 99}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Total:", "coluna": 0}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Total:", "coluna": "2", "ocorrencia": "somar"}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Empregados:", "coluna": 7, "ocorrencia": "somar",
                "secao": ["2-direto", "3-INDIRETA"]}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Contribuintes:", "coluna": 2, "secao": "1-Centro"}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Contribuintes:", "coluna": 2, "secao": "nenhum"}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Contribuintes:", "coluna": 2, "secao": ""}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "", "coluna": 1}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "salario familia:", "coluna": 1}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "SALÁRIO FAMÍLIA:", "coluna": 1, "ocorrencia": "ultima"}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Total da empresa:", "coluna": 2, "linha": 1}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Total da empresa:", "coluna": 2, "linha": 5}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Valor do FGTS:", "coluna": 1, "ocorrencia": "somar"}),
            json!(null),
        ),
        (
            json!({"relatorio": FOLHA, "rotulo": "Valor do FGTS:", "coluna": 1, "ocorrencia": "primeira"}),
            json!(null),
        ),
        (
            json!({"relatorio": FERIAS, "data_no_mes": 2, "coluna": 6}),
            json!(null),
        ),
        (
            json!({"relatorio": FERIAS, "data_no_mes": 2, "coluna": 6}),
            json!("08/2026"),
        ),
        (
            json!({"relatorio": FERIAS, "data_no_mes": 2, "coluna": -1, "linha": 1}),
            json!("09/2026"),
        ),
        (
            json!({"relatorio": FERIAS, "data_no_mes": 3, "coluna": 1}),
            json!("09/2026"),
        ),
        (
            json!({"relatorio": FERIAS, "data_no_mes": 1, "coluna": 1}),
            json!("01/2025"),
        ),
        (
            json!({"relatorio": FERIAS, "data_no_mes": 2, "coluna": 9}),
            json!("09/2026"),
        ),
        (
            json!({"relatorio": FERIAS, "ferias_dias_no_mes": true}),
            json!(null),
        ),
        (
            json!({"relatorio": FERIAS, "ferias_dias_no_mes": true}),
            json!("06/2026"),
        ),
        (
            json!({"relatorio": FERIAS, "ferias_dias_no_mes": true}),
            json!("09/2026"),
        ),
        (
            json!({"relatorio": FERIAS, "ferias_dias_no_mes": true}),
            json!("10/2026"),
        ),
        (
            json!({"relatorio": FERIAS, "ferias_dias_no_mes": false, "rotulo": "Total da empresa:"}),
            json!(null),
        ),
    ] {
        cfgs.push(json!([c, comp]));
    }
    let mut especial = padrao.clone();
    let confs = especial["conferencias"].as_array_mut().unwrap();
    for c in [
        json!({"conta": "PRO-LABORE A PAGAR", "lado": "credito", "formula": "pl_bruto + 1", "tolerancia": 1}),
        json!({"conta": "PRO-LABORE A PAGAR", "lado": "credito", "formula": "pl_bruto + 2", "tolerancia": 1}),
        json!({"conta": "{papel}", "lado": "debito", "formula": "x", "nao_configurado": ["papel"], "obs": "sem conta"}),
        json!({"conta": "SALARIOS A PAGAR", "lado": "c-d", "formula": "emp_liquido | (emp_liquido | saldo_atual"}),
        json!({"conta": "SALARIOS A PAGAR", "formula": "saldo_atual - saldo_anterior"}),
        json!({"conta": "SALARIOS A PAGAR", "lado": "debito", "formula": "nao_existe + 1 | emp_inss / 0"}),
        json!({"conta": "SALARIOS A PAGAR", "lado": "debito", "formula": "emp_inss ** 2"}),
        json!({"conta": "SALARIOS A PAGAR", "lado": "debito", "formula": "emp_inss / (emp_irrf - emp_irrf)"}),
        json!({"conta": "SALARIOS A PAGAR", "lado": "credito", "formula": "(emp_liquido"}),
        json!({"conta": "CONTA QUE NÃO EXISTE", "lado": "debito", "formula": "emp_inss | emp_irrf"}),
        json!({"conta": "1755", "lado": "credito", "formula": " fer_valor"}),
        json!({"conta": "2.1.3.01.00010", "lado": "credito", "formula": "res_proventos | res_proventos - 0.005"}),
        json!({"conta": "FGTS A PAGAR", "lado": "credito", "formula": "rs_fgts + rs_fgts_resc + saldo_anterior * 0"}),
        json!({"conta": "INSS A RECOLHER", "lado": "c-d", "formula": "-saldo_atual + saldo_anterior", "tolerancia": 0}),
        json!({"conta": "irrf a recolher", "lado": "debito", "formula": "rs_irrf_total_pag"}),
    ] {
        confs.push(c);
    }
    let cr = format!("{M}balancete folha.pdf");
    let teb = format!("{T}balancete.pdf");
    let todos = json!([
        [
            FOLHA,
            [
                format!("{M}Relação da Folha por Empregado.pdf"),
                format!("{A}Relação da Folha por Empregado.pdf")
            ]
        ],
        [
            FERIAS,
            [
                format!("{M}Relação de Férias Calculadas.pdf"),
                format!("{A}Relação de Férias Calculadas.pdf")
            ]
        ],
        [RESC, [format!("{M}Relação de Rescisões Calculadas.pdf")]],
        [
            RESUMO,
            [
                format!("{M}Resumo Mensal MATRIZ.pdf"),
                format!("{A}Resumo Mensal AGROLAR.pdf")
            ]
        ],
    ]);
    let so_folha = json!([[FOLHA, [format!("{M}Relação da Folha por Empregado.pdf")]]]);
    let tecmobil = json!([
        [FOLHA, [format!("{T}Relacao da Folha por Empregado.pdf")]],
        [FERIAS, [format!("{T}Relação de Férias Calculadas.pdf")]],
    ]);
    let conf = |bal: Option<&str>, regras: Value, rels: &Value| json!({"bal": bal, "regras": regras, "relatorios": rels});
    let mut nomes: Vec<String> = textos
        .keys()
        .map(|k| {
            k.rsplit('/')
                .next()
                .unwrap()
                .trim_end_matches(".pdf")
                .to_string()
        })
        .collect();
    nomes.extend([
        "balancete folha".into(),
        "Ferias".into(),
        "RESCISÃO".into(),
        "resumo mensal".into(),
        "folha de pagamento".into(),
        "Relacao da folha".into(),
        "".into(),
    ]);
    let mut ps: Vec<String> = textos.keys().cloned().collect();
    ps.push("x/Balancete agosto.pdf".into());
    ps.push("x/sem tipo.pdf".into());
    json!({
        "base": base,
        "textos_pdf": textos,
        "textos": ["  Ação  ", "ÁGUA É", "ﬁ ß", "Salário Família:", "", "１２", "C.Custos: 2-DIRETO"],
        "nomes": nomes,
        "cfgs": cfgs,
        "formulas": [["a + b", {"a": 1.0, "b": null}], ["a + b", {"a": 1.0, "b": 2.5}], ["a / b", {"a": 1.0, "b": 0.0}],
                     ["(a", {"a": 1.0}], ["c", {"a": 1.0}], ["a ** 2", {"a": 3.0}], ["-a - -a", {"a": 3.0}],
                     ["0.125 + 0", {}], ["", {}]],
        "balancetes": [cr, teb],
        "refs": ["PRO-LABORE A PAGAR", "pro-labore a pagar", "1754", "2.1.3.01.00009", "Salarios a pagar",
                 "OBRIGAÇÕES TRABALHISTAS", "obrigacoes trabalhistas", "nada", ""],
        "conferencias": [
            conf(Some(&cr), padrao.clone(), &todos),
            conf(Some(&cr), padrao.clone(), &so_folha),
            conf(Some(&cr), cad("cd produtos"), &todos),
            conf(Some(&teb), cad("Tecmobil"), &tecmobil),
            conf(Some(&cr), especial.clone(), &todos),
            conf(Some(&teb), especial, &tecmobil),
            conf(None, padrao.clone(), &todos),
            conf(Some(&cr), padrao.clone(), &json!([])),
        ],
        "classificar": [[ps.clone(), false], [ps, true], [[], false]],
        "texto_linha": [[["/a/b/MATRIZ/x.pdf", "/a/b/AGROLAR/y.pdf", "/c/z.pdf"], "/a/b"], [[], "/a"],
                        [["/a/b"], "/a/b"], [["/a/bc/x.pdf"], "/a/b"], [["rel/x.pdf"], "rel"]],
        "nomes_valor": ["FGTS da folha", " Valor-IRRF ", "ação 1", "", "já_é"],
        "valores_novos": [
            [RESUMO, "Valor do FGTS:", 1, 0, [format!("{M}Resumo Mensal MATRIZ.pdf"), format!("{A}Resumo Mensal AGROLAR.pdf")]],
            [RESUMO, "(-) Salário Maternidade:", null, null, [format!("{M}Resumo Mensal MATRIZ.pdf"), format!("{A}Resumo Mensal AGROLAR.pdf")]],
            [RESUMO, "nada", -1, 0, [format!("{A}Resumo Mensal AGROLAR.pdf")]],
            [FERIAS, "Total da empresa:", 4, 1, [format!("{M}Relação de Férias Calculadas.pdf")]],
            [FOLHA, "Empregados:", 0, 0, [format!("{M}Relação da Folha por Empregado.pdf")]],
        ],
        "novas": [[cr, 5, "credito", "emp_salario + 1", false], [cr, 5, "debito", "emp_salario", true],
                  [cr, 5, "c-d", " emp_salario ", true], [cr, 4, "credito", "emp_salario / pl_bruto", true],
                  [cr, 4, "credito", "nada + 1", false], [cr, 4, "credito", "(emp_salario", false],
                  [teb, 1, "credito", "saldo_atual - saldo_anterior", true]],
        "regras_ids": {"conferencias": [{"id": "1754_debito_1"}, {"id": "1754_debito_2"}, {"id": "1754_c-d_2"}, {}]},
        "parcial_texto": "{\"relatorios\": {}, \"valores\": {}, \"conferencias\": [], \"nova\": \"ç\"}",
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

fn linha(l: &Linha) -> Value {
    json!([
        l.conta,
        l.classificacao,
        l.lado,
        l.balancete,
        l.relatorios,
        l.diferenca,
        l.formula,
        l.obs,
        l.status
    ])
}

fn formula(r: Result<f64, ErroFormula>) -> Value {
    match r {
        Ok(v) => json!({"ok": v}),
        Err(ErroFormula::Falta(k)) => json!({"falta": k}),
        Err(ErroFormula::Invalida(e)) => json!({"invalida": e}),
    }
}

fn textos_de(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}

fn rust(casos: &Value) -> Value {
    let pdf = casos["textos_pdf"].as_object().unwrap();
    let texto = |p: &str| pdf[p].as_str().unwrap().to_string();
    let mut saida = json!({});
    let padrao = f::padrao();
    saida["padrao"] = padrao.clone();
    saida["norm"] = json!(textos_de(&casos["textos"])
        .iter()
        .map(|t| f::norm(t))
        .collect::<Vec<_>>());
    saida["competencia"] = Value::Object(
        pdf.iter()
            .map(|(k, v)| (k.clone(), json!(f::competencia(v.as_str().unwrap()))))
            .collect(),
    );
    saida["identificar"] = json!(textos_de(&casos["nomes"])
        .iter()
        .map(|n| f::identificar(n, &padrao))
        .collect::<Vec<_>>());
    let mut chaves: Vec<&String> = pdf.keys().collect();
    chaves.sort();
    saida["extrair"] = chaves
        .iter()
        .map(|k| {
            let t = texto(k);
            let vs: Vec<Option<f64>> = casos["cfgs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| f::extrair_valor(&t, &c[0], c[1].as_str()))
                .collect();
            json!([k, vs])
        })
        .collect();
    saida["avaliar"] = casos["formulas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            let v: HashMap<String, Option<f64>> = serde_json::from_value(x[1].clone()).unwrap();
            formula(f::avaliar(x[0].as_str().unwrap(), &v))
        })
        .collect();

    let refs = textos_de(&casos["refs"]);
    let mut bals: BTreeMap<String, Balancete> = BTreeMap::new();
    let mut lidos = serde_json::Map::new();
    for nome in textos_de(&casos["balancetes"]) {
        let b = f::ler_balancete_texto(&nome, &texto(&nome));
        lidos.insert(
            nome.clone(),
            json!({"cab": b.cab.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
                   "contas": b.contas.iter().map(conta).collect::<Vec<_>>(),
                   "cabecalho": f::texto_cabecalho(&b), "nome_csv": f::nome_csv(Some(&b)),
                   "achar": refs.iter().map(|r| f::achar_conta(&b.contas, r).map(|c| c.codigo.clone()))
                       .collect::<Vec<_>>()}),
        );
        bals.insert(nome, b);
    }
    saida["balancetes"] = Value::Object(lidos);

    std::fs::create_dir_all("csv").unwrap();
    let mut confs = Vec::new();
    for (k, c) in casos["conferencias"].as_array().unwrap().iter().enumerate() {
        let bal = c["bal"].as_str().map(|b| &bals[b]);
        let regras = &c["regras"];
        let arquivos: Vec<(String, Vec<String>)> = c["relatorios"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r[0].as_str().unwrap().to_string(), textos_de(&r[1])))
            .collect();
        let textos: Vec<(String, Vec<String>)> = arquivos
            .iter()
            .map(|(t, ps)| (t.clone(), ps.iter().map(|p| texto(p)).collect()))
            .collect();
        let texto_bal = bal.map_or("", |b| b.texto.as_str());
        let contas = bal.map_or(&[][..], |b| &b.contas[..]);
        let comp = bal.and_then(|b| f::competencia(&b.texto));
        let vals: Vec<Valor> = f::valores(regras, &textos, comp.as_deref());
        let res = f::conferir(contas, regras, &vals);
        let w = f::linhas_csv(bal, &arquivos, &res);
        f::gravar_csv(&format!("csv/{k}.csv"), &w).unwrap();
        let itens = contas.last().map(|ct| {
            let (n, i) = f::itens_valores(regras, &vals, ct);
            json!([n, i])
        });
        let resumo = {
            let (a, b) = f::resumo(&res);
            json!([a, b])
        };
        confs.push(json!({
            "valores": vals.iter().map(|v| json!([v.nome, v.valor, v.origem])).collect::<Vec<_>>(),
            "aviso": f::aviso_competencias(texto_bal, &textos), "registro": f::linhas_valores(&vals),
            "resultado": res.iter().map(linha).collect::<Vec<_>>(),
            "linhas": f::linhas_resultado(&res).into_iter().map(|(t, v)| json!([t, v])).collect::<Vec<_>>(),
            "resumo": resumo,
            "contas": f::linhas_contas(contas, regras).into_iter().map(|(t, v)| json!([t, v])).collect::<Vec<_>>(),
            "csv": w, "itens": itens,
            "ver": arquivos.iter().zip(&textos).map(|((t, ps), (_, ts))| (t.clone(), json!(f::texto_ver(ps, ts))))
                .collect::<serde_json::Map<_, _>>(),
        }));
    }
    saida["conferencias"] = json!(confs);
    saida["classificar"] = casos["classificar"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let (b, r, n) = f::classificar(&textos_de(&c[0]), &padrao, c[1].as_bool().unwrap());
            json!([
                b,
                r.iter().map(|(t, p)| json!([t, p])).collect::<Vec<_>>(),
                n
            ])
        })
        .collect();
    saida["texto_linha"] = casos["texto_linha"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| json!(f::texto_linha(&textos_de(&c[0]), c[1].as_str().unwrap())))
        .collect();
    saida["nome_valor"] = json!(textos_de(&casos["nomes_valor"])
        .iter()
        .map(|n| f::nome_valor(n))
        .collect::<Vec<_>>());
    saida["valor_novo"] = casos["valores_novos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let ts: Vec<String> = textos_de(&c[4]).iter().map(|p| texto(p)).collect();
            let (cfg, v, d) = f::valor_novo(
                c[0].as_str().unwrap(),
                c[1].as_str().unwrap(),
                c[2].as_i64(),
                c[3].as_i64(),
                &ts,
            );
            json!([cfg, v, d])
        })
        .collect();
    let nomes: Vec<String> = padrao["valores"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    saida["nova"] = casos["novas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let ct = &bals[c[0].as_str().unwrap()].contas[c[1].as_u64().unwrap() as usize];
            match f::nova_conferencia(
                ct,
                c[2].as_str().unwrap(),
                c[3].as_str().unwrap(),
                &casos["regras_ids"],
                &nomes,
                c[4].as_bool().unwrap(),
            ) {
                Ok(v) => json!({"ok": v}),
                Err(e) => json!({"erro": e}),
            }
        })
        .collect();
    let base = Path::new(casos["base"].as_str().unwrap());
    saida["cadastro"] = textos_de(&casos["empresas"])
        .iter()
        .map(|n| match f::regras_da_empresa(base, n) {
            Ok(None) => Value::Null,
            Ok(Some((r, arq))) => json!({"ok": r, "arquivo": [
                arq.parent().unwrap().file_name().unwrap().to_string_lossy(),
                arq.file_name().unwrap().to_string_lossy()]}),
            Err(e) => json!({"erro": e}),
        })
        .collect();

    std::fs::create_dir_all("regras").unwrap();
    let mut carregar = vec![f::carregar_regras(Path::new("regras")).unwrap()];
    std::fs::write(
        "regras/regras.json",
        casos["parcial_texto"].as_str().unwrap(),
    )
    .unwrap();
    carregar.push(f::carregar_regras(Path::new("regras")).unwrap());
    std::fs::create_dir_all("salvo").unwrap();
    f::salvar_regras(Path::new("salvo"), &carregar[1]).unwrap();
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
fn conferencia_folha_igual_ao_python() {
    let raiz = temp().join(format!("paridade-folha-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let base = raiz.join("base");
    copiar(&repo().join("cadastro"), &base.join("cadastro"));
    std::fs::create_dir_all(&raiz).unwrap();
    let textos = preparar(
        "conferencia_folha/conferencia_folha_igual_ao_python",
        &raiz.join("pdf"),
        &raiz,
    );
    assert_eq!(textos.len(), 12);
    let (tpy, trs) = (raiz.join("python"), raiz.join("rust"));
    std::fs::create_dir_all(&tpy).unwrap();
    std::fs::create_dir_all(&trs).unwrap();
    let casos = casos(&base, &textos);
    let arq = raiz.join("casos.json");
    std::fs::write(&arq, casos.to_string()).unwrap();
    let py: Value = serde_json::from_slice(&rodar_python(
        "conferencia_folha/casos",
        &[repo().as_os_str(), arq.as_os_str()],
        &tpy,
    ))
    .unwrap();
    std::env::set_current_dir(&trs).unwrap();
    let rs = rust(&casos);
    if let Some(dir) = std::env::var_os("PARIDADE_GUARDAR") {
        std::fs::write(Path::new(&dir).join("folha_python.json"), mostrar(&py)).unwrap();
        std::fs::write(Path::new(&dir).join("folha_rust.json"), mostrar(&rs)).unwrap();
    }
    for (k, v) in py.as_object().unwrap() {
        igual(k, v, &rs[k]);
    }
    assert_eq!(py, rs);
    // os casos passam por todos os status
    let todos = mostrar(&rs["conferencias"]);
    for t in [
        "\"OK\"",
        "\"DIVERGENTE\"",
        "SEM DADOS: rs_",
        "relatório não carregado",
        "rótulo não encontrado em 1 de 2 PDF(s)",
        "FÓRMULA INVÁLIDA: erro de digitação",
        "FÓRMULA INVÁLIDA: divisão por zero",
        "FÓRMULA INVÁLIDA: fórmula inválida",
        "CONTA NÃO ENCONTRADA",
        "NÃO CONFIGURADA",
        "O balancete é de 09/2026, mas há relatório(s) de 08/2026",
    ] {
        assert!(todos.contains(t), "nenhum caso com {t}");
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
        casos["conferencias"].as_array().unwrap().len() + 2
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
fn pdfium_le_a_folha_como_o_pdfplumber() {
    assert!(
        leitura::pdf::disponivel(),
        "pdfium não encontrado: aponte PDFIUM_DIR para a pasta do pdfium.dll / libpdfium.so"
    );
    let raiz = temp().join(format!("paridade-folha-pdfium-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    std::fs::create_dir_all(&raiz).unwrap();
    let pasta = raiz.join("pdf");
    let textos = preparar(
        "conferencia_folha/pdfium_le_a_folha_como_o_pdfplumber",
        &pasta,
        &raiz,
    );
    for (nome, texto) in &textos {
        let p = pasta.join(nome).display().to_string();
        assert_eq!(f::ler_pdf(&p).unwrap(), texto.as_str().unwrap(), "{nome}");
    }
    let _ = std::fs::remove_dir_all(&raiz);
}
