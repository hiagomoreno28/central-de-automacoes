use super::*;
use crate::conciliacao::Celula::{self, *};

fn d(dia: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 9, dia).unwrap()
}

fn t(s: &str) -> Celula {
    Texto(s.into())
}

fn cfg() -> Config {
    let regra = |h: &str, n: &str, c: &str| Regra {
        historico: norm(h),
        nome: norm(n),
        conta: c.into(),
        prefixo: String::new(),
        ..Default::default()
    };
    let colunas = [
        ("banco", "BANCO/CAIXA"),
        ("empresa", "E"),
        ("data", "DATA LANC."),
        ("compensacao", "COMPENSACAO"),
        ("tipo", "TP"),
        ("documento", "N DOCUMENTO"),
        ("credito", "VR. CREDITO"),
        ("debito", "VR. DEBITO"),
        ("saldo", "SALDO"),
        ("historico", "HISTORICO"),
        ("contra", "CONTRA PARTIDA"),
        ("obs", "OBSERVACAO"),
        ("nome", "NOME"),
        ("interno", "N LANC. INTERNO"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    Config {
        empresa: "Teste".into(),
        codigo_dominio: "215".into(),
        codigo_sistema: "3".into(),
        pasta: "C:\\Empresa".into(),
        bancos: vec![banco(false)],
        contas: vec![
            regra("2.1.01.0002 - FORNECEDORES", "FERTEX LTDA", "536082"),
            regra("1.1.02.0015 - FATURAMENTO GABARDINE(S)", "*", "1712"),
            regra(
                "TRANSFERENCIA DE BANCO/BANCO",
                "[3-GAR] BANCO SANTANDER",
                "15",
            ),
            regra("3.3.04.0007 - JUROS E IOF", "", "4698"),
            regra("RENDIMENTO DE APLICACAO", "", "2859"),
            regra("AJUSTE DE DIFERENCA COM O EXTRATO (ENTRADA)", "", "1712"),
            regra("AJUSTE DE DIFERENCA COM O EXTRATO (SAIDA)", "", "4701"),
            regra("TIT DESC PG MAIOR", "", "1712"),
            regra("9.9.99.9999 - TARIFA", "", "IGNORAR"),
        ],
        ofx: vec![
            RegraOfx {
                textos: vec!["REND PAGO".into(), "RENDIMENTO LIQUIDO".into()],
                chave: "RENDIMENTO DE APLICACAO".into(),
                com_memo: false,
                entrada: None,
            },
            RegraOfx {
                textos: vec!["TIT DESC PG MAIOR".into()],
                chave: "TIT DESC PG MAIOR".into(),
                com_memo: true,
                entrada: None,
            },
        ],
        ofx_entrada: "AJUSTE DE DIFERENCA COM O EXTRATO (ENTRADA)".into(),
        ofx_saida: "AJUSTE DE DIFERENCA COM O EXTRATO (SAIDA)".into(),
        folga: 5,
        extratos: "EXTRATOS".into(),
        arquivo_sistema: "BANCOS".into(),
        sistema_no_ano: String::new(),
        pasta_sistema: String::new(),
        outra_pasta_sistema: String::new(),
        sisplan: false,
        pasta_txt: "IMPORTAÇÃO".into(),
        colunas,
        regras_sistema: Vec::new(),
        nomes_por_historico: Vec::new(),
        agrupado: "D I V E R S O S".into(),
        rodape: "SALDO INICIAL".into(),
        plano: Some(
            [
                ("536082", "A"),
                ("1712", "A"),
                ("15", "A"),
                ("11", "A"),
                ("4698", "A"),
                ("2859", "A"),
                ("4701", "A"),
                ("1", "S"),
            ]
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        ),
        arquivo_empresa: PathBuf::new(),
        fornecedores: HashSet::new(),
        contas_desconto: Vec::new(),
        arquivo_desconto: PathBuf::new(),
    }
}

fn banco(compensacao: bool) -> Banco {
    Banco {
        id: "itau".into(),
        banco: "ITAÚ".into(),
        conta_ofx: "0500000253".into(),
        contabil: "11".into(),
        sistema: "[3-GAR] BANCO ITAU".into(),
        nome_txt: "ITAU".into(),
        compensacao,
        dt_lanc: false,
        ofx_nome: false,
        filial: String::new(),
        stone: false,
        sem_extrato: false,
        vendas: None,
        vendas_taxa: false,
        vendas_codigo: String::new(),
        vendas_banco: String::new(),
        profrotas: false,
        pasta_planilhas: String::new(),
        contas: Vec::new(),
        proprio: None,
        desconto: false,
    }
}

const CAB: [&str; 14] = [
    "Banco/Caixa",
    "E",
    "Data Lanç.",
    "Compensação",
    "TP",
    "Nº Documento",
    "Vr. Crédito",
    "Vr. Débito",
    "Saldo",
    "Histórico",
    "Contra Partida",
    "Observação",
    "Nome",
    "Nº Lanç. Interno",
];

/// (dia, compensação, crédito, débito, histórico, contra, obs, nome, doc, interno)
type L<'a> = (
    u32,
    u32,
    f64,
    f64,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    i64,
);

fn planilha(linhas: &[L], si: f64) -> Vec<Vec<Celula>> {
    let mut v = vec![CAB.iter().map(|c| t(c)).collect::<Vec<_>>()];
    let (mut sc, mut sd) = (0.0, 0.0);
    for &(dia, comp, cr, db, h, c, o, n, doc, i) in linhas {
        sc += cr;
        sd += db;
        v.push(vec![
            t("[3-GAR] BANCO ITAU"),
            Int(3),
            Data(d(dia)),
            if comp > 0 { Data(d(comp)) } else { Vazia },
            t("D"),
            t(doc),
            Num(cr),
            Num(db),
            Vazia,
            t(h),
            t(c),
            t(o),
            t(n),
            Int(i),
        ]);
    }
    let sf = arred(si + sc - sd);
    let mut rod = vec![Vazia; 14];
    rod[0] = t(&format!("Saldo Inicial: {}", dinheiro(si)));
    rod[6] = Num(arred(sc));
    rod[7] = Num(arred(sd));
    rod[8] = Num(sf);
    v.push(rod);
    v
}

fn ofx(linhas: &[(u32, f64, &str, &str)]) -> Ofx {
    let mut s = String::from("OFXHEADER:100\n<OFX><BANKACCTFROM><ACCTID>0500000253</BANKACCTFROM>\n<DTSTART>20260901\n<DTEND>20260930\n");
    for (dia, v, memo, id) in linhas {
        s += &format!("<STMTTRN>\n<TRNTYPE>OTHER\n<DTPOSTED>202609{dia:02}120000[-3:BRT]\n<TRNAMT>{v:.2}\n<FITID>{id}\n<MEMO>{memo}\n</STMTTRN>\n");
    }
    ler_ofx("x.ofx", s.as_bytes()).unwrap()
}

#[test]
fn norm_como_a_macro() {
    assert_eq!(
        norm("  Juros\tde  móra; ação – já\u{a0}x "),
        "JUROS DE MORA ACAO - JA X"
    );
    assert_eq!(norm("Nº Lanç. Interno"), "N LANC. INTERNO");
    assert_eq!(norm("€ço"), "CO");
}

#[test]
fn historico_do_txt() {
    let h = |hist, nome, contra, obs, doc, cred| {
        texto_historico(hist, nome, contra, obs, doc, cred, "")
    };
    assert_eq!(
        h(
            "2.1.01.0002 - FORNECEDORES",
            "FERTEX LTDA",
            "",
            "x",
            "61956",
            false
        ),
        "VLR REF PAGTO FERTEX LTDA NF 61956"
    );
    assert_eq!(
        h(
            "1.1.02.0015 - FATURAMENTO",
            "LOJA X",
            "",
            "",
            "12/3 NF",
            true
        ),
        "VLR REF RECEBTO LOJA X DOC 12/3"
    );
    assert_eq!(
        h(
            "ADIANTAMENTO A FORNECEDOR",
            "LOJA X",
            "",
            "",
            "DESC_DOC",
            false
        ),
        "VLR REF ADIANTAMENTO LOJA X"
    );
    assert_eq!(
        h("3.3.04.0007 - JUROS E IOF(S)", "BANCO", "", "", "", false),
        "VLR REF JUROS E IOF BANCO"
    );
    assert_eq!(
        h(
            "TRANSFERENCIA DE BANCO/BANCO",
            "",
            "[3-GAR] BANCO SANTANDER",
            "",
            "",
            false
        ),
        "VLR REF TRANSFERENCIA ENTRE BANCOS - BANCO SANTANDER"
    );
    assert_eq!(
        h(
            "3.3.04.0007 - [X] RO - TARIFAS(S)",
            "",
            "",
            "PACOTE",
            "",
            false
        ),
        "VLR REF TARIFAS - PACOTE"
    );
    assert_eq!(
        h(
            "RENDIMENTO DE APLICACAO",
            "",
            "",
            "RENDIMENTO DE APLICACAO",
            "",
            true
        ),
        "VLR REF RENDIMENTO DE APLICACAO"
    );
    assert_eq!(
        texto_historico("X", "N", "", "", "", true, "Pago à"),
        "PAGO A N"
    );
}

#[test]
fn valores() {
    assert_eq!(val("1.234,56"), 1234.56);
    assert_eq!(val("-17.271,18"), -17271.18);
    assert_eq!(val(" 12 abc"), 12.0);
    assert_eq!(arred(1.005), 1.01);
    assert_eq!(arred(-2.675), -2.68);
}

fn base() -> Vec<L<'static>> {
    vec![
        (
            1,
            0,
            0.0,
            1385.92,
            "2.1.01.0002 - FORNECEDORES",
            "",
            "DOC 1",
            "FERTEX LTDA",
            "61956",
            1,
        ),
        (
            1,
            0,
            500.0,
            0.0,
            "1.1.02.0015 - FATURAMENTO GABARDINE(S)",
            "",
            "",
            "LOJA X",
            "77",
            2,
        ),
        (
            2,
            0,
            0.0,
            10000.0,
            "TRANSFERENCIA DE BANCO/BANCO",
            "[3-GAR] BANCO SANTANDER",
            "",
            "",
            "",
            3,
        ),
        (
            2,
            0,
            0.0,
            12.5,
            "3.3.04.0007 - JUROS E IOF",
            "",
            "",
            "",
            "",
            4,
        ),
        (
            2,
            0,
            0.0,
            7.0,
            "3.3.04.0007 - JUROS E IOF",
            "",
            "",
            "",
            "",
            5,
        ),
    ]
}

#[test]
fn importa_e_confere_o_saldo() {
    let c = cfg();
    let p = planilha(&base(), 1000.0);
    let i = importar(&c, "a.xlsx", &p, Some(&banco(false))).unwrap();
    assert_eq!(i.linhas.len(), 5);
    assert_eq!(i.saldo_inicial, 1000.0);
    assert_eq!(i.linhas[0].chave_nome, "FERTEX LTDA");
    // saldo que não fecha
    let mut q = p.clone();
    let n = q.len() - 1;
    q[n][8] = Num(1.0);
    assert!(importar(&c, "a", &q, None)
        .unwrap_err()
        .0
        .contains("o saldo não fecha"));
    // outro banco
    let mut q = p.clone();
    q[1][0] = t("[3-GAR] BANCO SANTANDER [13000000-6]");
    assert!(importar(&c, "a", &q, Some(&banco(false)))
        .unwrap_err()
        .0
        .contains("o arquivo tem o banco"));
    // agrupado
    let mut q = p.clone();
    q[2][12] = t("D I V E R S O S");
    assert!(importar(&c, "a", &q, None)
        .unwrap_err()
        .0
        .contains("agrupado"));
    // coluna que falta
    let mut q = p;
    q[0][13] = t("Outra");
    assert!(importar(&c, "a", &q, None)
        .unwrap_err()
        .0
        .contains("N LANC. INTERNO"));
}

#[test]
fn outra_empresa_e_compensacao() {
    let c = cfg();
    let mut l = base();
    l[0].1 = 9; // compensado em 09/09
    let mut p = planilha(&l, 0.0);
    p[2][1] = Int(1);
    let i = importar(&c, "a", &p, Some(&banco(true))).unwrap();
    assert_eq!(i.linhas[0].data, Some(d(9)));
    assert_eq!(i.linhas[1].chave_nome, "LOJA X (E=1)");
    let i = importar(&c, "a", &p, Some(&banco(false))).unwrap();
    assert_eq!(i.linhas[0].data, Some(d(1)));
}

#[test]
fn contas_e_situacoes_sem_ofx() {
    let c = cfg();
    let mut l = base();
    l.push((3, 0, 0.0, 50.0, "9.9.99.9999 - TARIFA", "", "", "", "", 6));
    l.push((
        3,
        0,
        0.0,
        80.0,
        "2.1.01.0002 - FORNECEDORES",
        "",
        "",
        "NOVO",
        "",
        7,
    ));
    let i = importar(&c, "a", &planilha(&l, 0.0), Some(&banco(false))).unwrap();
    let r = processar(&c, &banco(false), &i, None, &HashSet::new(), "09/2026");
    let s: Vec<&str> = r.lancs.iter().map(|l| l.situacao.as_str()).collect();
    assert_eq!(s, ["OK", "OK", "OK", "OK", "OK", "IGNORAR", "FALTA CONTA"]);
    assert_eq!(
        (
            r.lancs[0].debito_conta.as_str(),
            r.lancs[0].credito_conta.as_str()
        ),
        ("536082", "11")
    );
    assert_eq!(
        (
            r.lancs[1].debito_conta.as_str(),
            r.lancs[1].credito_conta.as_str()
        ),
        ("11", "1712")
    );
    assert_eq!(r.lancs[1].regra, "1.1.02.0015 - FATURAMENTO GABARDINE(S)|*");
    assert_eq!(r.contagem(), (5, 1, 1, 80.0));
    // conta sintética, fora do plano e igual à do banco
    let mut c2 = cfg();
    c2.contas[0].conta = "1".into();
    c2.contas[1].conta = "999".into();
    c2.contas[2].conta = "11".into();
    let r = processar(&c2, &banco(false), &i, None, &HashSet::new(), "09/2026");
    assert_eq!(r.lancs[0].situacao, "CONTA SINTETICA");
    assert_eq!(r.lancs[1].situacao, "CONTA NAO ESTA NO PLANO");
    assert_eq!(r.lancs[2].situacao, "DEBITO = CREDITO");
    // regra duplicada
    let mut c3 = cfg();
    let mut dup = c3.contas[0].clone();
    dup.conta = "1712".into();
    c3.contas.push(dup);
    let r = processar(&c3, &banco(false), &i, None, &HashSet::new(), "09/2026");
    assert_eq!(r.lancs[0].situacao, "REGRA DUPLICADA");
}

#[test]
fn conciliacao_com_o_ofx() {
    let c = cfg();
    let mut l = base();
    // PIX que o banco credita um dia antes do sistema
    l.push((
        16,
        0,
        70000.0,
        0.0,
        "1.1.02.0015 - FATURAMENTO GABARDINE(S)",
        "",
        "",
        "FABENSE",
        "",
        6,
    ));
    // juros recebidos lançados com o sinal trocado: no banco são dois créditos
    l.push((
        17,
        0,
        0.0,
        300.0,
        "2.1.01.0002 - FORNECEDORES",
        "",
        "",
        "FERTEX LTDA",
        "",
        7,
    ));
    let i = importar(&c, "a", &planilha(&l, 0.0), Some(&banco(false))).unwrap();
    let o = ofx(&[
        (1, -1385.92, "BOLETO PAGO FERTEX", "a1"),
        (1, 500.0, "PIX LOJA X", "a2"),
        (2, -10000.0, "TED SANTANDER", "a3"),
        (2, -19.5, "JUROS E IOF", "a4"), // = 12,50 + 7,00 do sistema
        (15, 70000.0, "PIX FABENSE", "a5"),
        (17, 120.0, "TIT DESC PG MAIOR", "a6"),
        (17, 180.0, "TIT DESC PG MAIOR", "a7"),
        (20, 0.01, "RENDIMENTO LIQUIDO DE CONTAMAX", "a8"),
        (21, -118.11, "TAR/CUSTAS COBRANCA", "a9"),
        (30, 5.0, "ESTORNO", "b1"),
    ]);
    let r = processar(&c, &banco(false), &i, Some(&o), &HashSet::new(), "09/2026");
    let conc: Vec<String> = r.lancs.iter().map(|l| texto_conc(l, Some(&o))).collect();
    assert_eq!(
        conc[..7],
        [
            "conciliado",
            "conciliado",
            "conciliado",
            "conciliado (agrupado)",
            "conciliado (agrupado)",
            "conciliado (banco em 15/09)",
            "SEM PAR NO OFX"
        ]
    );
    // gerados pelo OFX: 2 TIT DESC, rendimento, tarifa (saída = ajuste), estorno (entrada = ajuste)
    let g: Vec<(&str, &str, &str, &str)> = r.lancs[7..]
        .iter()
        .map(|l| {
            (
                l.debito_conta.as_str(),
                l.credito_conta.as_str(),
                l.texto.as_str(),
                l.situacao.as_str(),
            )
        })
        .collect();
    assert_eq!(
        g,
        [
            ("11", "1712", "VLR REF TIT DESC PG MAIOR", "OK"),
            ("11", "1712", "VLR REF TIT DESC PG MAIOR", "OK"),
            ("11", "2859", "VLR REF RENDIMENTO DE APLICACAO", "OK"),
            (
                "4701",
                "11",
                "VLR REF AJUSTE DE DIFERENCA COM O EXTRATO (SAIDA) - TAR/CUSTAS COBRANCA",
                "OK"
            ),
            (
                "11",
                "1712",
                "VLR REF AJUSTE DE DIFERENCA COM O EXTRATO (ENTRADA) - ESTORNO",
                "OK"
            ),
        ]
    );
    // dias: 15 e 16 têm a data trocada; 17 tem o sinal trocado (o sistema não bate até "não lançar")
    let dif: Vec<(u32, f64)> = r
        .dias
        .iter()
        .filter(|d| d.diferenca() != 0.0)
        .map(|d| (d.data.day(), d.diferenca()))
        .collect();
    assert_eq!(dif, [(15, -70000.0), (16, 70000.0), (17, -300.0)]);
    // "não lançar" o débito errado e o estorno do OFX
    let nao: HashSet<String> = ["S:7".to_string(), "O:b1".to_string()].into();
    let r = processar(&c, &banco(false), &i, Some(&o), &nao, "09/2026");
    assert!(r.lancs[6].nao_lancar && !r.lancs[6].no_txt());
    assert_eq!(texto_conc(&r.lancs[6], Some(&o)), "não lançar");
    assert_eq!(texto_conc_ofx(&r.ofx[9], &r.lancs), "não lançar");
    let dif: Vec<u32> = r
        .dias
        .iter()
        .filter(|d| d.diferenca() != 0.0)
        .map(|d| d.data.day())
        .collect();
    assert_eq!(dif, [15, 16, 30]);
    // TXT
    let txt = montar_txt(&c, &banco(false), &r);
    assert_eq!(txt.len(), 1);
    assert_eq!(
        txt[0].nome,
        "215 - Pagamentos e Recebimentos - ITAU - 202609.txt"
    );
    assert_eq!(
        txt[0].linhas[0],
        "01/09/2026;536082;;11;;1385,92;VLR REF PAGTO FERTEX LTDA NF 61956;215"
    );
    assert_eq!(
        txt[0].linhas[2],
        "02/09/2026;15;;11;;10000,00;VLR REF TRANSFERENCIA ENTRE BANCOS - BANCO SANTANDER;215"
    );
    assert_eq!(txt[0].linhas.len(), 10);
    let (trava, avisos) = conferir_para_gerar(&c, &i, Some(&o), &r);
    assert!(trava.is_empty(), "{trava:?}");
    assert!(
        avisos
            .iter()
            .any(|a| a.contains("4 lançamento(s) gerado(s)")),
        "{avisos:?}"
    );
}

#[test]
fn rendimento_que_o_sistema_ja_lancou_nao_duplica() {
    let c = cfg();
    let mut l = base();
    l.push((
        20,
        0,
        0.01,
        0.0,
        "RENDIMENTO DE APLICACAO",
        "",
        "",
        "",
        "",
        6,
    ));
    let i = importar(&c, "a", &planilha(&l, 0.0), Some(&banco(false))).unwrap();
    let o = ofx(&[(20, 0.01, "REND PAGO APLIC AUT", "r1")]);
    let r = processar(&c, &banco(false), &i, Some(&o), &HashSet::new(), "09/2026");
    assert_eq!(r.lancs.len(), 6);
    assert_eq!(r.ofx[0], ConcOfx::Igual(5));
}

#[test]
fn ofx_fora_do_mes_nao_gera() {
    let c = cfg();
    let i = importar(&c, "a", &planilha(&base(), 0.0), Some(&banco(false))).unwrap();
    let mut o = ofx(&[(5, 10.0, "X", "x1")]);
    o.linhas[0].data = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
    let r = processar(&c, &banco(false), &i, Some(&o), &HashSet::new(), "09/2026");
    assert_eq!(r.ofx[0], ConcOfx::ForaDoMes);
    assert_eq!(r.lancs.len(), 5);
}

#[test]
fn le_o_ofx() {
    let o = ofx(&[(1, -1.5, "Pagto à vista", "z"), (2, 3.0, "", "z")]);
    assert_eq!(o.conta, "0500000253");
    assert_eq!(o.inicio, Some(d(1)));
    assert_eq!(o.linhas[0].memo, "PAGTO A VISTA");
    assert_eq!(o.linhas[0].valor, -1.5);
    assert_eq!(o.repetidos, 1);
    assert_ne!(o.linhas[0].fitid, o.linhas[1].fitid);
    assert!(mesma_conta("0500000253", "500000253"));
    assert!(!mesma_conta("", ""));
}

#[test]
fn txt_gravado_em_ansi_sem_quebra_no_fim() {
    let dir = std::env::temp_dir().join(format!("impext_{}", std::process::id()));
    let t = Txt {
        nome: "a.txt".into(),
        linhas: vec!["x;1".into(), "y;2".into()],
        total: 0.0,
    };
    let p = gravar_txt(&dir.display().to_string(), &[t]).unwrap();
    assert_eq!(std::fs::read(&p[0]).unwrap(), b"x;1\r\ny;2");
    std::fs::remove_dir_all(dir).ok();
}

/// As contas gravadas sem a data do cadastro, que muda a cada vez (e tem de estar lá).
fn sem_data(contas: &Value) -> Value {
    let mut v = contas.clone();
    for c in v.as_array_mut().unwrap() {
        assert!(c.as_object_mut().unwrap().remove("cadastrada").is_some());
    }
    v
}

#[test]
fn grava_a_conta_no_cadastro() {
    let dir = std::env::temp_dir().join(format!("impext_cad_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arq = dir.join("importacao_extrato.json");
    std::fs::write(&arq, "{\n \"codigo_sistema\": \"3\",\n \"contas\": [\n  {\n   \"historico\": \"B\",\n   \"nome\": \"\",\n   \"conta\": \"1\"\n  }\n ]\n}\n").unwrap();
    gravar_conta(&arq, "a hist", "Nome", "123", None).unwrap();
    gravar_conta(&arq, "B", "", "9", None).unwrap();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&arq).unwrap()).unwrap();
    assert_eq!(
        sem_data(&v["contas"]),
        json!([{"historico": "A HIST", "nome": "NOME", "conta": "123"}, {"historico": "B", "nome": "", "conta": "9"}])
    );
    gravar_conta(&arq, "B", "", "", None).unwrap();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&arq).unwrap()).unwrap();
    assert_eq!(v["contas"].as_array().unwrap().len(), 1);
    // tela "Contas cadastradas": lista o arquivo da empresa, muda e apaga
    let c = contas_da_empresa(&arq).unwrap();
    assert_eq!(
        c.iter()
            .map(|r| (r.historico.as_str(), r.nome.as_str(), r.conta.as_str()))
            .collect::<Vec<_>>(),
        [("A HIST", "NOME", "123")]
    );
    gravar_conta(&arq, "A HIST", "NOME", "456", None).unwrap();
    assert_eq!(contas_da_empresa(&arq).unwrap()[0].conta, "456");
    assert!(contas_da_empresa(&dir.join("nao_existe.json"))
        .unwrap()
        .is_empty());
    let plano: HashMap<String, String> =
        [("456".into(), "A".into()), ("4".into(), "S".into())].into();
    assert_eq!(conta_recusada("456", Some(&plano)), None);
    assert_eq!(conta_recusada("ignorar", Some(&plano)), None);
    assert_eq!(
        conta_recusada("4", Some(&plano)).as_deref(),
        Some("CONTA SINTETICA")
    );
    assert_eq!(
        conta_recusada("999", Some(&plano)).as_deref(),
        Some("CONTA NAO ESTA NO PLANO")
    );
    assert_eq!(
        conta_recusada("12a", None).as_deref(),
        Some("CONTA INVALIDA")
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn decisoes_no_historico() {
    let mut h = json!({});
    let ids: HashSet<String> = ["S:1".to_string()].into();
    guardar_decisoes(&mut h, "Gabardine", "09/2026", "itau", &ids);
    assert_eq!(decisoes(&h, "Gabardine", "09/2026", "itau"), ids);
    assert!(
        h.get("Gabardine").is_none(),
        "a Home não pode achar um 'feito' pelas decisões"
    );
}

#[test]
fn so_com_o_ofx_tudo_vem_do_extrato() {
    let mut c = cfg();
    c.ofx.push(RegraOfx {
        textos: vec!["TARIFA".into()],
        chave: "TARIFA BANCARIA".into(),
        com_memo: true,
        entrada: Some(false),
    });
    c.contas.push(Regra {
        historico: "TARIFA BANCARIA".into(),
        nome: String::new(),
        conta: "4698".into(),
        prefixo: String::new(),
        ..Default::default()
    });
    let o = ofx(&[
        (3, -38.5, "TARIFA PACOTE", "a"),
        (4, 5.0, "ESTORNO TARIFA", "b"),
        (5, 12.77, "REND PAGO APLIC AUT", "c"),
    ]);
    let vazio = Importado::default();
    let r = processar(
        &c,
        &banco(false),
        &vazio,
        Some(&o),
        &HashSet::new(),
        "09/2026",
    );
    assert_eq!(r.lancs.len(), 3);
    assert!(r.lancs.iter().all(|l| l.conc == Conc::DoOfx));
    // a regra de tarifa é só de saída: a saída acha a conta, o estorno (entrada) fica no ajuste
    assert_eq!(r.lancs[0].historico, "TARIFA BANCARIA");
    assert_eq!(r.lancs[0].situacao, OK);
    assert_eq!(r.lancs[1].historico, c.ofx_entrada);
    assert_eq!(r.lancs[2].historico, "RENDIMENTO DE APLICACAO");
    let (_, avisos) = conferir_para_gerar(&c, &vazio, Some(&o), &r);
    assert!(avisos
        .iter()
        .any(|a| a.contains("só com os lançamentos do OFX")));
    let txt = montar_txt(&c, &banco(false), &r);
    assert!(txt[0].linhas[0].starts_with("03/09/2026;4698;;"));
}

#[test]
fn grava_a_contrapartida_do_extrato() {
    let dir = std::env::temp_dir().join(format!("impext_ofx_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arq = dir.join("importacao_extrato.json");
    std::fs::write(&arq, "{\n \"codigo_sistema\": \"3\"\n}\n").unwrap();
    let h = gravar_regra_ofx(&arq, "Tarifa pacote", false, "", "4698").unwrap();
    assert_eq!(h, "TARIFA PACOTE");
    gravar_regra_ofx(&arq, "TARIFA PACOTE", true, "Estorno de tarifa", "4701").unwrap();
    // de novo, a mesma (substitui)
    gravar_regra_ofx(&arq, "TARIFA PACOTE", false, "", "4699").unwrap();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&arq).unwrap()).unwrap();
    assert_eq!(
        v["ofx"]["regras"],
        json!([
            {"id": "tela_entrada_tarifa_pacote", "texto": ["TARIFA PACOTE"], "tipo": "entrada", "chave": "ESTORNO DE TARIFA"},
            {"id": "tela_saida_tarifa_pacote", "texto": ["TARIFA PACOTE"], "tipo": "saida", "chave": "TARIFA PACOTE"}
        ])
    );
    assert_eq!(
        sem_data(&v["contas"]),
        json!([
            {"historico": "ESTORNO DE TARIFA", "nome": "", "conta": "4701", "lado": "credito"},
            {"historico": "TARIFA PACOTE", "nome": "", "conta": "4699", "lado": "debito"}
        ])
    );
    assert!(gravar_regra_ofx(&arq, "", true, "", "1").is_err());
    assert!(gravar_regra_ofx(&arq, "X", true, "", "").is_err());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn coluna_e_com_varias_empresas() {
    // (C D F: 1, 2 e 3 são a matriz e as filiais, com as mesmas contas)
    let mut p = planilha(
        &[
            (1, 0, 0.0, 10.0, "H", "", "", "FORN", "1", 1),
            (2, 0, 0.0, 20.0, "H", "", "", "FORN", "2", 2),
        ],
        100.0,
    );
    p[2][1] = Int(2);
    let mut c = cfg();
    let nomes = |c: &Config| -> Vec<String> {
        importar(c, "x.xls", &p, None)
            .unwrap()
            .linhas
            .into_iter()
            .map(|l| l.chave_nome)
            .collect()
    };
    assert_eq!(nomes(&c), ["FORN", "FORN (E=2)"]);
    c.codigo_sistema = "3, 2".into();
    assert_eq!(nomes(&c), ["FORN", "FORN"]);
    c.codigo_sistema = "*".into();
    assert_eq!(nomes(&c), ["FORN", "FORN"]);
    c.codigo_sistema = "1".into();
    assert_eq!(nomes(&c), ["FORN (E=3)", "FORN (E=2)"]);
}

#[test]
fn banco_da_filial_vai_com_o_codigo_da_filial() {
    let c = cfg();
    let o = ofx(&[(3, -38.5, "TARIFA PACOTE", "a")]);
    let mut b = banco(false);
    let r = processar(
        &c,
        &b,
        &Importado::default(),
        Some(&o),
        &HashSet::new(),
        "09/2026",
    );
    assert!(montar_txt(&c, &b, &r)[0].linhas[0].ends_with(";215"));
    b.filial = "16".into();
    let t = montar_txt(&c, &b, &r);
    assert!(t[0].linhas[0].ends_with(";16"));
    assert_eq!(
        t[0].nome,
        "215 - Pagamentos e Recebimentos - ITAU - 202609.txt"
    );
    let dados = json!({"estabelecimentos": [{"id": "matriz", "filial": "15"}, {"id": "rio_preto", "filial": "16"}]});
    assert_eq!(filial_do_estabelecimento(&dados, "rio_preto"), "16");
    assert_eq!(filial_do_estabelecimento(&dados, ""), "");
    assert_eq!(filial_do_estabelecimento(&dados, "outro"), "");
}

#[test]
fn ofx_nas_subpastas_e_ofc_do_mes() {
    let dir = std::env::temp_dir().join(format!("impext_achar_{}", std::process::id()));
    let mes = dir.join("2026").join("09-2026").join("EXTRATO");
    std::fs::create_dir_all(mes.join("CANTINA")).unwrap();
    std::fs::create_dir_all(dir.join("2026").join("EXTRATOS SISTEMA")).unwrap();
    let arq = |dia: &str, n: usize| {
        let mut s = String::from("<OFC>\n<ACCTFROM>\n<ACCTID>0005000000009\n</ACCTFROM>\n");
        for i in 0..n {
            s += &format!("<STMTTRN>\n<DTPOSTED>{dia}\n<TRNAMT>-1.00\n<FITID>{i}\n<MEMO>SAQUE ATM\n</STMTTRN>\n");
        }
        s
    };
    // o do ano passado (mesma conta) e o do mês, numa subpasta, em .ofc
    std::fs::write(mes.join("caixaset.ofx"), arq("20250901", 5)).unwrap();
    std::fs::write(
        mes.join("CANTINA").join("CAIXA LOJA.ofc"),
        arq("20260901", 2),
    )
    .unwrap();
    let mut c = cfg();
    c.pasta = dir.display().to_string();
    c.extratos = "EXTRATO".into();
    c.arquivo_sistema = "*".into();
    c.sistema_no_ano = "EXTRATOS SISTEMA".into();
    let mut b = banco(false);
    b.conta_ofx = "5000000009".into();
    let a = achar_arquivos(&c, &b, "09/2026");
    assert!(a.ofx.unwrap().ends_with("CAIXA LOJA.ofc"));
    assert_eq!(a.sistema, None);
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    assert!(pasta_sistema(&c, "09/2026").ends_with("EXTRATOS SISTEMA"));
    c.sistema_no_ano.clear();
    assert_eq!(pasta_sistema(&c, "09/2026"), pasta_extratos(&c, "09/2026"));
    // relatório do sistema numa subpasta do mês (Cd: RELATORIOS)
    c.pasta_sistema = "RELATORIOS".into();
    assert_eq!(
        pasta_sistema(&c, "09/2026"),
        caminho::juntar(&pasta_do_mes(&c, "09/2026"), &["RELATORIOS"])
    );
    std::fs::remove_dir_all(dir).ok();
}

/// Relatório "Relação Das Contas a Pagar Baixadas" do RP One (Cd Produtos), com as colunas na ordem do arquivo
/// real e nomes inventados: (conta, descrição, razão social, doc, parcela, valor, juros, descontos, vinculadas,
/// valor líquido, dia da baixa, espécie, cta baixa, descrição cta baixa).
#[allow(clippy::type_complexity)]
fn pagar_baixadas(
    linhas: &[(
        &str,
        &str,
        &str,
        &str,
        &str,
        f64,
        f64,
        f64,
        f64,
        f64,
        u32,
        &str,
        &str,
        &str,
    )],
) -> Vec<Vec<Celula>> {
    let cab = [
        "Conta",
        "Descrição Conta",
        "Razão Social Entidade",
        "CNPJ/CPF",
        "St",
        "Número Dcto",
        "Parcela",
        "Valor",
        "Juros",
        "Acréscimos",
        "Descontos",
        "Líquido",
        "Líquido",
        "Vinculadas",
        "Dt Vinc",
        "Valor Líquido",
        "Valor Contábil",
        "Lcto",
        "Mvto",
        "Emissão",
        "Vcto",
        "Prazo",
        "Atraso",
        "Tx Juros",
        "Aut. Pgto",
        "Autorizada",
        "Baixa",
        "Espécie",
        "Desc. Espécie",
        "Cta Baixa",
        "Descrição Cta Baixa",
    ];
    let mut v = vec![
        vec![t("RP One - Enterprise"), Vazia, t("Emissão: 06/11/26")],
        vec![t("Relação Das Contas a Pagar Baixadas")],
        vec![t("Unidade(s): 001")],
        vec![t("Baixa: 01/10/26 a 31/10/26")],
        cab.iter().map(|c| t(c)).collect(),
    ];
    for &(conta, desc, nome, doc, parc, valor, juros, desc_, vinc, liq, dia, esp, cta, dcta) in
        linhas
    {
        let mut l = vec![Vazia; cab.len()];
        l[0] = t(conta);
        l[1] = t(desc);
        l[2] = t(nome);
        l[4] = t("B");
        l[5] = t(doc);
        l[6] = t(parc);
        l[7] = Num(-valor);
        l[8] = Num(juros);
        l[9] = Num(0.0);
        l[10] = Num(desc_);
        l[11] = Num(liq + vinc);
        l[13] = Num(vinc);
        l[15] = Num(liq);
        l[16] = Num(valor);
        l[26] = Data(NaiveDate::from_ymd_opt(2026, 10, dia).unwrap());
        l[28] = t(esp);
        l[29] = t(cta);
        l[30] = t(dcta);
        v.push(l);
    }
    v.push(vec![]);
    v.push(vec![
        t(""),
        t(""),
        t(""),
        t(""),
        t(""),
        t(""),
        t(""),
        Num(999.0),
    ]);
    v.push(vec![t("Filtros: Conta # 211920")]);
    v
}

#[test]
fn le_o_relatorio_de_contas_pagas() {
    const SICOOB: &str = "Banco Sicoob Ag-1 Conta 95.678-9 LJ 01";
    let p = pagar_baixadas(&[
        (
            "211101",
            "Fornecedores de Mercadorias p/ Revenda",
            "Doceria Alfa Ltda",
            "36326",
            "1/1",
            1574.0,
            0.0,
            0.0,
            0.0,
            1574.0,
            27,
            "",
            "111301",
            SICOOB,
        ),
        (
            "211101",
            "Fornecedores de Mercadorias p/ Revenda",
            "Hortifruti Beta Ltda",
            "5459",
            "1/1",
            188.0,
            4.38,
            0.0,
            0.0,
            192.38,
            2,
            "",
            "111301",
            SICOOB,
        ),
        (
            "211922",
            "Outras Contas à Pagar",
            "Outras Contas à Pagar",
            "2010",
            "1/1",
            500.0,
            0.0,
            0.0,
            0.0,
            500.0,
            20,
            "Plano Recuperação Judicial",
            "111301",
            SICOOB,
        ),
        (
            "211101",
            "Fornecedores de Mercadorias p/ Revenda",
            "Gama Distribuidora Ltda",
            "6627580",
            "1/1",
            8444.77,
            152.58,
            0.0,
            1608.18,
            6989.17,
            16,
            "",
            "111301",
            SICOOB,
        ),
        (
            "211102",
            "Fornecedores de Mercadorias p/ Consumo",
            "Eletro Delta Ltda",
            "12013",
            "1/1",
            43.23,
            0.0,
            0.0,
            0.0,
            43.23,
            8,
            "Material de Uso",
            "0",
            "",
        ),
        (
            "211104",
            "Fornecedores de Serviços",
            "Grafica Epsilon",
            "77",
            "1/1",
            100.0,
            0.0,
            0.0,
            0.0,
            100.0,
            9,
            "",
            "111302",
            "Banco Itau Conta 1234-5",
        ),
    ]);
    assert!(e_pagar_baixadas(&p));
    let mut c = cfg();
    c.contas = vec![Regra {
        historico: norm("Doceria Alfa Ltda"),
        nome: String::new(),
        conta: "5000".into(),
        prefixo: String::new(),
        ..Default::default()
    }];
    let mut b = banco(false);
    b.contabil = "13".into();
    b.sistema = SICOOB.into();
    // sem banco escolhido: acha os dois bancos do arquivo
    let todos = importar(&c, "a", &p, None).unwrap();
    assert_eq!(
        todos.bancos,
        [norm(SICOOB), norm("Banco Itau Conta 1234-5")]
    );
    let i = importar(&c, "a", &p, Some(&b)).unwrap();
    assert!(i.so_pagamentos);
    assert_eq!(i.linhas.len(), 4);
    assert_eq!(i.debitos, arred(1574.0 + 192.38 + 500.0 + 6989.17));
    assert_eq!(
        i.linhas[1].data,
        Some(NaiveDate::from_ymd_opt(2026, 10, 2).unwrap())
    );
    // a conta é pela razão social
    assert_eq!(i.linhas[2].historico, "OUTRAS CONTAS A PAGAR");
    assert_eq!(i.linhas[2].chave_nome, "");
    assert!(i
        .avisos
        .iter()
        .any(|a| a.contains("1 título(s) de outros bancos")));
    assert!(i
        .avisos
        .iter()
        .any(|a| a.contains("1 título(s) sem conta de baixa")));
    assert!(i.avisos.iter().any(|a| a.contains("vinculadas 1.608,18")));
    c.plano = None;
    let r = processar(&c, &b, &i, None, &HashSet::new(), "10/2026");
    let l = &r.lancs[0];
    assert_eq!(l.situacao, OK);
    assert_eq!(
        (l.debito_conta.as_str(), l.credito_conta.as_str()),
        ("5000", "13")
    );
    assert_eq!(l.texto, "VLR REF PAGTO DOCERIA ALFA LTDA NF 36326");
    assert_eq!(r.lancs[2].situacao, FALTA_CONTA);
    // sem o `sistema`, o banco é achado pelo número da conta na descrição
    b.sistema.clear();
    b.conta_ofx = "1234-5".into();
    let itau = importar(&c, "a", &p, Some(&b)).unwrap();
    assert_eq!(itau.linhas.len(), 1);
    assert_eq!(itau.banco, norm("Banco Itau Conta 1234-5"));
    // banco que não está no arquivo
    b.sistema = "BANCO XYZ".into();
    assert!(importar(&c, "a", &p, Some(&b))
        .unwrap_err()
        .0
        .contains("nenhum título baixado"));
}

/// Extrato da Stone (aba "Extrato" do app), do mais novo para o mais velho, com dados de mentira:
/// (movimentação, tipo, valor, antes, depois, tarifa, data, destino, origem).
type LinhaStone<'a> = (
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
);

fn stone_planilha(linhas: &[LinhaStone]) -> Vec<Vec<Celula>> {
    let cab = [
        "Movimentação",
        "Tipo",
        "Valor",
        "Saldo antes",
        "Saldo depois",
        "Tarifa",
        "Data",
        "Nosso Número",
        "Situação",
        "Destino",
        "Destino Documento",
        "Destino Instituição",
        "Destino Agência",
        "Destino Conta",
        "Origem",
        "Origem Documento",
        "Origem Instituição",
        "Origem Agência",
        "Origem Conta",
    ];
    let mut v = vec![cab.iter().map(|c| t(c)).collect::<Vec<_>>()];
    for (mov, tipo, valor, antes, depois, tarifa, data, destino, origem) in linhas {
        let stone = |nome: &str| {
            vec![
                t(nome),
                t("00.000.000/0001-00"),
                t("Stone Instituição de Pagamento S.A."),
                t("0001"),
                t("123456-7"),
            ]
        };
        let outro = |nome: &str| {
            vec![
                t(nome),
                t("***.000.000-**"),
                t("Banco Qualquer S.A."),
                t("Desconhecido"),
                t("Desconhecido"),
            ]
        };
        let mut l = vec![
            t(mov),
            t(tipo),
            t(valor),
            t(antes),
            t(depois),
            t(tarifa),
            t(data),
            Vazia,
            t("FINISHED"),
        ];
        if mov.starts_with("Cd") {
            l.extend(stone(destino));
            l.extend(outro(origem));
        } else {
            l.extend(outro(destino));
            l.extend(stone(origem));
        }
        v.push(l);
    }
    // linhas em branco no fim, como o app exporta
    v.push(vec![Vazia; 19]);
    v
}

fn stone_exemplo() -> Vec<Vec<Celula>> {
    stone_planilha(&[
        (
            "Crédito",
            "Transação",
            "50,00",
            "R$ 0,00",
            "R$ 49,75",
            "R$ 0,25",
            "30/09/2026 18:00",
            "LOJA",
            "CLIENTE B",
        ),
        (
            "Débito",
            "Valor Bloqueado",
            "-10,00",
            "R$ 10,00",
            "R$ 0,00",
            "R$ 0,00",
            "20/09/2026 00:30",
            "Desconhecido",
            "LOJA",
        ),
        (
            "Débito",
            "Pix",
            "-19,90",
            "R$ 29,90",
            "R$ 10,00",
            "Grátis",
            "05/09/2026 09:00",
            "EMPRESA DE MENTIRA LTDA",
            "LOJA",
        ),
        (
            "Crédito",
            "Recebível de Cartão",
            "10,00",
            "R$ 19,90",
            "R$ 29,90",
            "R$ 0,00",
            "04/09/2026 10:00",
            "LOJA",
            "Desconhecido",
        ),
        (
            "Crédito",
            "Transação",
            "20,00",
            "R$ 0,00",
            "R$ 19,90",
            "R$ 0,10",
            "04/09/2026 09:00",
            "LOJA",
            "CLIENTE A",
        ),
        (
            "Débito",
            "Pix",
            "-5,00",
            "R$ 5,00",
            "R$ 0,00",
            "Grátis",
            "01/09/2026 08:00",
            "EMPRESA DE MENTIRA LTDA",
            "LOJA",
        ),
    ])
}

#[test]
fn le_o_extrato_da_stone() {
    let p = stone_exemplo();
    assert!(stone::e_stone(&p));
    assert!(!stone::e_stone(&planilha(&base(), 100.0)));
    let s = stone::ler("STONE.xlsx", &p).unwrap();
    assert_eq!(s.ofx.conta, "123456-7");
    assert_eq!((s.saldo_inicial, s.saldo_final), (5.0, 49.75));
    assert_eq!((s.ofx.inicio, s.ofx.fim), (Some(d(1)), Some(d(30))));
    let l: Vec<(NaiveDate, f64, &str)> = s
        .ofx
        .linhas
        .iter()
        .map(|l| (l.data, l.valor, l.memo.as_str()))
        .collect();
    // crédito pelo valor cheio e a tarifa do dia à parte, depois dos movimentos do dia
    assert_eq!(
        l,
        vec![
            (d(1), -5.0, "STONE PIX EMPRESA DE MENTIRA LTDA"),
            (d(4), 20.0, "STONE TRANSACAO CLIENTE A"),
            (d(4), 10.0, "STONE RECEBIVEL DE CARTAO"),
            (d(4), -0.10, stone::TARIFA),
            (d(5), -19.9, "STONE PIX EMPRESA DE MENTIRA LTDA"),
            (d(20), -10.0, "STONE VALOR BLOQUEADO"),
            (d(30), 50.0, "STONE TRANSACAO CLIENTE B"),
            (d(30), -0.25, stone::TARIFA),
        ]
    );
    let soma: f64 = s.ofx.linhas.iter().map(|l| l.valor).sum();
    assert_eq!(arred(s.saldo_inicial + soma), s.saldo_final);
    assert_eq!(s.saldos_dia[&d(5)], 10.0);
    // saldo que não fecha (linha faltando no meio) recusa
    let mut cortada = stone_exemplo();
    cortada.remove(3);
    assert!(stone::ler("x.xlsx", &cortada)
        .unwrap_err()
        .0
        .contains("saldo não fecha"));
}

#[test]
fn stone_sem_sistema_vira_lancamentos_do_extrato() {
    let mut c = cfg();
    c.plano = None;
    for (id, texto, entrada, chave) in [
        ("rec", "STONE TRANSACAO", true, "RECEBIMENTO PIX STONE"),
        ("car", "STONE RECEBIVEL", true, "RECEBIMENTO CARTAO STONE"),
        (
            "blo",
            "STONE VALOR BLOQUEADO",
            false,
            "VALOR BLOQUEADO STONE",
        ),
        ("tar", "TARIFA STONE", false, "TARIFA STONE"),
        (
            "pix",
            "STONE PIX EMPRESA DE MENTIRA",
            false,
            "PIX DA STONE PARA A CR",
        ),
    ] {
        let _ = id;
        c.ofx.push(RegraOfx {
            textos: vec![texto.into()],
            chave: chave.into(),
            com_memo: entrada,
            entrada: Some(entrada),
        });
    }
    for (h, conta) in [
        ("RECEBIMENTO PIX STONE", "103"),
        ("RECEBIMENTO CARTAO STONE", "103"),
        ("VALOR BLOQUEADO STONE", "900"),
        ("TARIFA STONE", "4698"),
        ("PIX DA STONE PARA A CR", "13"),
    ] {
        c.contas.push(Regra {
            historico: h.into(),
            nome: String::new(),
            conta: conta.into(),
            prefixo: String::new(),
            ..Default::default()
        });
    }
    let mut b = banco(false);
    b.contabil = "3251".into();
    b.sistema = String::new();
    b.stone = true;
    assert!(so_extrato(&b));
    let o = stone::ler("STONE.xlsx", &stone_exemplo()).unwrap().ofx;
    let r = processar(
        &c,
        &b,
        &Importado::default(),
        Some(&o),
        &HashSet::new(),
        "09/2026",
    );
    assert_eq!(r.lancs.len(), 8);
    assert!(r.lancs.iter().all(|l| l.situacao == OK), "{:#?}", r.lancs);
    let txt = montar_txt(&c, &b, &r);
    let linhas = &txt[0].linhas;
    assert_eq!(
        linhas[0],
        "01/09/2026;13;;3251;;5,00;VLR REF PIX DA STONE PARA A CR;215"
    );
    assert_eq!(
        linhas[1],
        "04/09/2026;3251;;103;;20,00;VLR REF RECEBIMENTO PIX STONE - STONE TRANSACAO CLIENTE A;215"
    );
    assert_eq!(
        linhas[3],
        "04/09/2026;4698;;3251;;0,10;VLR REF TARIFA STONE;215"
    );
}

/// "Pagamentos por Data de Pagamento (Sintético)" do SCOM (filial da Cd), no desenho do arquivo real: o valor
/// grande escorrega para a coluna "Fil" e Outros fica uma coluna depois do título. (fornecedor, portador, dia,
/// duplicata, vlr. baixado, outros, valor na coluna Fil)
fn pagamentos_scom(
    linhas: &[(&str, &str, u32, &str, f64, f64, bool)],
    total: f64,
) -> Vec<Vec<Celula>> {
    let mut cab = vec![Vazia; 24];
    for (i, n) in [
        (0, "Fornecedor"),
        (12, "Portador"),
        (14, "Dt.Pgto"),
        (16, "Duplicata"),
        (19, "Fil"),
        (20, "Vlr. Baixado"),
        (21, "*Outros"),
        (23, "*Desembolso"),
    ] {
        cab[i] = t(n);
    }
    let mut v = vec![
        vec![t("AGROLAR MATERIAIS DE CONSTRUÇÃO"), Vazia, t("Página 1 de 1")],
        vec![t("Pagamentos por Data de Pagamento (Sintético)")],
        vec![t("[ 000391 - SICOOB-97 ] [ 000001 - CD PRODUT ] [ Tipos: Títulos, Cheques, Cartões ] [ Dt. Pagto. Ini: 01/10/2026 ]")],
        cab,
    ];
    for &(forn, port, dia, dup, baixado, outros, na_fil) in linhas {
        let mut l = vec![Vazia; 24];
        l[0] = t(forn);
        l[12] = t(port);
        l[14] = Num(f64::from(46295 + dia));
        l[16] = t(dup);
        l[18] = Num(1.0);
        l[if na_fil { 19 } else { 20 }] = Num(baixado);
        l[22] = Num(outros);
        l[23] = Num(arred(baixado - outros));
        v.push(l);
    }
    let mut tot = vec![Vazia; 24];
    tot[18] = t("TOTAL");
    tot[19] = Num(999.0);
    tot[21] = Num(0.0);
    tot[23] = Num(total);
    v.push(tot);
    v.push(vec![t(
        "SCOM V.6.0.30.10 Emitido por: 010 - X em 06/11/2026 10:11",
    )]);
    v
}

#[test]
fn le_o_relatorio_de_pagamentos_do_scom() {
    let linhas = [
        (
            "31301 - AMEV ALFA LTDA",
            "BOLETO",
            1,
            "013005/001/2",
            862.89,
            0.0,
            false,
        ),
        (
            "00260 - CD PRODUTOS ALIMENTICIOS LTDA",
            "PIX",
            2,
            "21020261/XX/1",
            22399.69,
            0.0,
            true,
        ),
        (
            "28976 - ATLAS BETA LTDA",
            "CARTEIRA",
            3,
            "1/1",
            3325.1,
            3325.1,
            false,
        ),
        (
            "28421 - SICOOB GAMA",
            "DESPESAS BANCARIAS",
            3,
            "885983/XX/1",
            12.4,
            0.0,
            false,
        ),
    ];
    let p = pagamentos_scom(&linhas, 862.89 + 22399.69 + 12.4);
    assert!(e_pagamentos_scom(&p));
    assert!(!e_pagar_baixadas(&p));
    let mut c = cfg();
    c.contas = vec![Regra {
        historico: norm("AMEV ALFA LTDA"),
        nome: String::new(),
        conta: "5000".into(),
        prefixo: String::new(),
        ..Default::default()
    }];
    let mut b = banco(false);
    b.contabil = "4675".into();
    b.sistema = String::new();
    b.conta_ofx = "97.345-7".into();
    let i = importar(&c, "a", &p, Some(&b)).unwrap();
    assert!(i.so_pagamentos);
    assert_eq!(i.bancos, ["SICOOB-97"]);
    assert_eq!(i.linhas.len(), 3);
    assert_eq!(i.debitos, arred(862.89 + 22399.69 + 12.4));
    assert_eq!(
        i.linhas[0].data,
        Some(NaiveDate::from_ymd_opt(2026, 10, 1).unwrap())
    );
    assert_eq!(i.linhas[1].debito, 22399.69);
    assert_eq!(i.linhas[1].historico, "CD PRODUTOS ALIMENTICIOS LTDA");
    assert!(i
        .avisos
        .iter()
        .any(|a| a.starts_with("1 título(s) pagos sem sair do banco") && a.contains("3.325,10")));
    c.plano = None;
    let r = processar(&c, &b, &i, None, &HashSet::new(), "10/2026");
    let l = &r.lancs[0];
    assert_eq!(l.situacao, OK);
    assert_eq!(
        (l.debito_conta.as_str(), l.credito_conta.as_str()),
        ("5000", "4675")
    );
    assert_eq!(l.texto, "VLR REF PAGTO AMEV ALFA LTDA NF 13005");
    assert_eq!(r.lancs[1].situacao, FALTA_CONTA);
    // pelo nome do filtro, quando o cadastro tem o `sistema`
    b.sistema = "SICOOB-97".into();
    assert!(importar(&c, "a", &p, Some(&b)).is_ok());
    // outro banco (o 95.678-9 da matriz) não aceita
    b.sistema = String::new();
    b.conta_ofx = "95.678-9".into();
    assert!(importar(&c, "a", &p, Some(&b))
        .unwrap_err()
        .0
        .contains("nenhum título baixado"));
    // total que não bate: recusa
    let p = pagamentos_scom(&linhas, 100.0);
    assert!(importar(&c, "a", &p, None)
        .unwrap_err()
        .0
        .contains("não bate com o TOTAL"));
}

/// Banco sem `sistema` (Sicoob 97.345-7 da Cd): o relatório tem de ter o número da conta. O "Pago em caixa" do SCOM
/// ("TESOURARI", sem número) era pego antes do relatório do banco e a conciliação mostrava outra coisa (15/12/2026).
#[test]
fn banco_sem_sistema_so_aceita_relatorio_com_o_numero_da_conta() {
    let linhas = [(
        "31301 - AMEV ALFA LTDA",
        "BOLETO",
        1,
        "013005/001/2",
        862.89,
        0.0,
        false,
    )];
    let mut caixa = pagamentos_scom(&linhas, 862.89);
    caixa[2] = vec![t(
        "[ 000010 - TESOURARI ] [ 000001 - CD PRODUT ] [ Dt. Pagto. Ini: 01/10/2026 ]",
    )];
    let c = cfg();
    let mut b = banco(false);
    b.sistema = String::new();
    b.conta_ofx = "97.345-7".into();
    assert!(importar(&c, "a", &caixa, Some(&b))
        .unwrap_err()
        .0
        .contains("nenhum título baixado"));
    assert!(importar(&c, "a", &pagamentos_scom(&linhas, 862.89), Some(&b)).is_ok());
    // na busca do arquivo: pelo número da conta (inteiro ou o começo), ou pelo `sistema` quando tem
    let nomes = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(!do_banco(&b, "", &nomes(&["TESOURARI"])));
    assert!(do_banco(&b, "", &nomes(&["SICOOB-97"])));
    assert!(do_banco(&b, "", &nomes(&["BANCO SICOOB CONTA 973457"])));
    assert!(!do_banco(
        &b,
        "",
        &nomes(&["BANCO SICOOB AG-3059 CONTA 95.678-9 LJ 01"])
    ));
    b.sistema = "SICOOB-97".into();
    assert!(do_banco(&b, "SICOOB-97", &nomes(&["SICOOB-97"])));
    assert!(!do_banco(&b, "SICOOB-97", &nomes(&["TESOURARI"])));
}

/// O relatório real do SCOM com o cadastro de verdade (os dois ficam fora do repo):
/// `CENTRAL_DADOS=pasta SCOM_EMPRESA=id SCOM_BANCO=id SCOM_REAL=arquivo.xls cargo test -p automacoes --lib scom_real -- --nocapture`.
#[test]
fn scom_real() {
    let Ok(arq) = std::env::var("SCOM_REAL") else {
        return;
    };
    let var = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("falta a variável {n}"));
    let base = Path::new(&var("CENTRAL_DADOS")).join("Importação de Extrato");
    let c = empresa_do_cadastro(&base, &var("SCOM_EMPRESA")).unwrap();
    let banco = var("SCOM_BANCO");
    let b = c.bancos.iter().find(|b| b.id == banco).unwrap();
    let i = importar_arquivo(&c, &arq, Some(b)).unwrap();
    let r = processar(&c, b, &i, None, &HashSet::new(), "10/2026");
    let falta: Vec<&Lanc> = r.lancs.iter().filter(|l| l.situacao != OK).collect();
    eprintln!(
        "{} linhas, {} / {:?} / filial {} / {} sem conta ({})",
        i.linhas.len(),
        dinheiro(i.debitos),
        i.avisos,
        b.filial,
        falta.len(),
        dinheiro(falta.iter().map(|l| l.valor().abs()).sum())
    );
    for l in &falta {
        eprintln!("  {} {} {}", l.situacao, l.nome, l.debito);
    }
}

#[test]
fn dia_do_extrato_que_zera_nao_some_sem_o_sistema() {
    // Stone da filial, 05/10/2026: dois recebíveis e o Pix do total no mesmo dia (soma zero) e nada no sistema
    let c = cfg();
    let o = ofx(&[
        (5, 67.56, "RECEBIVEL", "a"),
        (5, 97.51, "RECEBIVEL", "b"),
        (5, -165.07, "PIX CR", "c"),
        (6, 10.0, "RECEBIVEL", "d"),
    ]);
    let r = processar(
        &c,
        &banco(false),
        &Importado::default(),
        Some(&o),
        &HashSet::new(),
        "09/2026",
    );
    assert_eq!(r.lancs.len(), 4);
    assert!(r.lancs.iter().all(|l| l.conc == Conc::DoOfx));
}

// ---------------------------------------------------------------- Sisplan

/// Uma página do relatório do Sisplan: a conta, os saldos e as linhas (dia, documento, classe em uma ou duas
/// linhas, observação, crédito, débito, saldo).
type LinhaSisplan<'a> = (
    u32,
    &'a str,
    &'a [&'a str],
    &'a str,
    &'a str,
    &'a str,
    &'a str,
);

fn pagina_sisplan(
    conta: &str,
    inicial: &str,
    fim: &str,
    linhas: &[LinhaSisplan],
) -> Vec<sisplan::Pedaco> {
    let mut v = Vec::new();
    let mut por = |topo: f64, x0: f64, x1: f64, t: &str| {
        v.push(sisplan::Pedaco {
            topo,
            x0,
            x1,
            texto: t.into(),
        })
    };
    por(48.6, 780.0, 822.0, "03/11/2026");
    por(
        76.1,
        249.0,
        590.0,
        "Relatório de Extrato do Conta Corrente Agrupado por conta",
    );
    por(120.0, 18.5, 50.2, "Conta:");
    por(120.0, 87.0, 300.0, conta);
    por(120.0, 778.2, 822.6, inicial);
    por(120.0, 682.2, 743.8, "Saldo Inicial:");
    por(137.0, 18.5, 56.0, "Dt. Cont.");
    por(137.0, 72.8, 122.2, "Documento");
    por(137.0, 144.8, 217.3, "Classe Gerencial");
    por(137.0, 315.1, 371.6, "Observações");
    por(137.0, 798.1, 822.6, "Saldo");
    por(137.0, 712.0, 739.9, "Débito");
    por(137.0, 640.7, 672.1, "Crédito");
    let mut y = 151.0;
    for (dia, doc, classe, obs, c, d, s) in linhas {
        por(y, 632.1, 672.1, c);
        por(y, 722.5, 740.0, d);
        por(y, 782.6, 822.6, s);
        por(y, 18.5, 63.5, &format!("{dia:02}/07/2026"));
        for (i, t) in classe.iter().enumerate() {
            por(y + 10.5 * i as f64, 144.8, 300.0, t);
        }
        if !obs.is_empty() {
            por(y, 315.1, 315.1 + 5.3 * obs.len() as f64, obs);
        }
        por(y, 72.8, 102.8, doc);
        y += 26.0;
    }
    por(y, 682.0, 740.0, "Saldo Final:");
    por(y, 782.6, 822.6, fim);
    v
}

const TRANSF: &[&str] = &["TRANSF ENTRE CONTAS MESMA", "EMPRESA"];

fn sisplan_do_itau(fim: &str) -> Vec<sisplan::Pedaco> {
    pagina_sisplan(
        "12345-6 - ITAU - EMPRESA MODELO",
        "1.000,00",
        fim,
        &[
            (
                1,
                "300001",
                TRANSF,
                "RECEBIMENTO CARTAO CIELO",
                "500,00",
                "0,00",
                "1.500,00",
            ),
            (
                2,
                "000045",
                &["OUTRAS EMBALAGENS"],
                "MODELO SISTEMAS DE ARMAZENAGEM, COMERCIO DE EQUIPAMENTOS PARA LOGISTICA E SERVICO",
                "0,00",
                "100,00",
                "1.400,00",
            ),
            (
                2,
                "200001-01",
                &["PRODUTO PARA REVENDA"],
                "FORNECEDOR MODELO LTDA - AP NR:000123",
                "0,00",
                "1.500,00",
                "-100,00",
            ),
            (
                2,
                "200001-01",
                &["PRODUTO PARA REVENDA"],
                "FORNECEDOR MODELO LTDA - AP NR:000123",
                "0,00",
                "1.500,00",
                "-1.600,00",
            ),
            (
                3,
                "1001C-1/2",
                &["VENDA NACIONAL"],
                "",
                "300,00",
                "0,00",
                "-1.300,00",
            ),
        ],
    )
}

fn cfg_sisplan() -> Config {
    let mut c = cfg();
    let regra = |h: &str, n: &str, c: &str| Regra {
        historico: h.into(),
        nome: n.into(),
        conta: c.into(),
        prefixo: String::new(),
        ..Default::default()
    };
    c.plano = None;
    c.contas = vec![
        regra(
            "TRANSF ENTRE CONTAS MESMA",
            "RECEBIMENTO CARTAO CIELO",
            "2001",
        ),
        regra("PRODUTO PARA REVENDA", "FORNECEDOR MODELO LTDA", "3001"),
        regra("VENDA NACIONAL", "*", "4001"),
    ];
    c
}

#[test]
fn sisplan_le_o_relatorio_e_monta_o_historico() {
    let i = sisplan::ler_pedacos("a.pdf", &[sisplan_do_itau("-1.300,00")])
        .unwrap()
        .unwrap();
    assert_eq!(i.banco, "12345-6 - ITAU - EMPRESA MODELO");
    assert_eq!((i.saldo_inicial, i.saldo_final), (1000.0, -1300.0));
    assert_eq!((i.creditos, i.debitos, i.linhas.len()), (800.0, 3100.0, 5));
    // a classe fica só com a primeira linha, e a observação comprida (que passa por cima dos valores), inteira
    assert_eq!(i.linhas[0].historico, "TRANSF ENTRE CONTAS MESMA");
    assert!(i.linhas[1].obs.ends_with("PARA LOGISTICA E SERVICO"));
    assert_eq!(i.linhas[2].chave_nome, "FORNECEDOR MODELO LTDA");
    // o mesmo documento, dia e valor duas vezes: cada um com o seu número (a decisão "não lançar" é por ele)
    assert_ne!(i.linhas[2].interno, i.linhas[3].interno);

    let (c, b) = (cfg_sisplan(), banco(false));
    let r = processar(&c, &b, &i, None, &HashSet::new(), "07/2026");
    assert_eq!(
        r.lancs[2].texto,
        "PGTO FORNECEDOR MODELO LTDA - AP NR:000123 PRODUTO PARA REVENDA"
    );
    assert_eq!(r.lancs[4].texto, "RCTO VENDA NACIONAL");
    assert_eq!(r.lancs[1].situacao, FALTA_CONTA);
    assert_eq!(
        (
            r.lancs[0].debito_conta.as_str(),
            r.lancs[0].credito_conta.as_str()
        ),
        ("11", "2001")
    );
}

#[test]
fn sisplan_recusa_saldo_que_nao_fecha_e_outro_pdf() {
    let e = sisplan::ler_pedacos("a.pdf", &[sisplan_do_itau("999,00")])
        .unwrap()
        .unwrap_err();
    assert!(e.0.contains("o saldo não fecha"), "{}", e.0);
    let mut p = sisplan_do_itau("-1.300,00");
    let i = p.iter().position(|x| x.texto == "1.400,00").unwrap();
    p[i].texto = "1.400,01".into();
    let e = sisplan::ler_pedacos("a.pdf", &[p]).unwrap().unwrap_err();
    assert!(e.0.contains("na linha de 02/07/2026"), "{}", e.0);
    p = sisplan_do_itau("-1.300,00");
    p.retain(|x| !x.texto.starts_with("Relatório"));
    assert!(sisplan::ler_pedacos("a.pdf", &[p]).is_none());
}

#[test]
fn sisplan_completa_o_valor_que_a_observacao_cobriu() {
    let ler = |de: &str, para: &str| {
        let mut p = sisplan_do_itau("-1.300,00");
        let i = p
            .iter()
            .position(|x| x.texto == de && x.x1 < 750.0)
            .unwrap();
        p[i].texto = para.into();
        sisplan::ler_pedacos("a.pdf", &[p]).unwrap()
    };
    // o algarismo coberto some: o "0,00" do crédito, o começo do débito e o do crédito
    for (de, para) in [
        ("0,00", ",00"),
        ("1.500,00", ".500,00"),
        ("100,00", "00,00"),
        ("500,00", "00,00"),
    ] {
        let i = ler(de, para).unwrap_or_else(|e| panic!("{de} -> {para}: {}", e.0));
        assert_eq!((i.creditos, i.debitos), (800.0, 3100.0), "{de} -> {para}");
    }
    // o que não completa o que está escrito continua recusado
    for (de, para) in [("100,00", "20,00"), ("100,00", "900,00"), ("0,00", "5,00")] {
        assert!(ler(de, para).is_err(), "{de} -> {para}");
    }
}

#[test]
fn sisplan_junta_os_pedacos_do_valor_e_do_cliente() {
    // o cliente vem em outro pedaço, por cima do valor: "1.23" + ",56" é 1.234,56 e "21,43" é 3.421,43
    let ler = |pedacos: &[(f64, &str)], saldo: &str| {
        let mut p = pagina_sisplan(
            "12345-6 - DESC - FUNDO MODELO",
            "-9.000,00",
            saldo,
            &[(
                1,
                "1001-1",
                &["VENDA NACIONAL"],
                "COBRANCA ESCRITURAL. ",
                "7,77",
                "0,00",
                saldo,
            )],
        );
        let i = p.iter().position(|x| x.texto == "7,77").unwrap();
        let base = p.remove(i);
        for (antes, t) in pedacos {
            p.push(sisplan::Pedaco {
                topo: base.topo,
                x0: base.x1 - antes - 10.0,
                x1: base.x1 - antes,
                texto: t.to_string(),
            });
        }
        p.push(sisplan::Pedaco {
            topo: base.topo,
            x0: base.x0 - 150.0,
            x1: base.x1 + 5.0,
            texto: "CLIENTE MODELO LTDA - AP NR: 1001-1".into(),
        });
        sisplan::ler_pedacos("a.pdf", &[p]).unwrap()
    };
    let i = ler(&[(15.0, "1.23"), (0.0, ",56")], "-7.765,44").unwrap();
    assert_eq!(i.linhas[0].credito, 1234.56);
    assert_eq!(
        i.linhas[0].chave_nome,
        "COBRANCA ESCRITURAL. CLIENTE MODELO LTDA"
    );
    let i = ler(&[(0.0, "21,43")], "-5.578,57").unwrap();
    assert_eq!(i.linhas[0].credito, 3421.43);
    assert!(ler(&[(0.0, "21,43")], "-5.578,58").is_err());
}

fn regra(historico: &str, nome: &str, conta: &str) -> Regra {
    Regra {
        historico: historico.into(),
        nome: nome.into(),
        conta: conta.into(),
        prefixo: String::new(),
        ..Default::default()
    }
}

#[test]
fn desconto_de_duplicatas_tem_as_contas_a_parte_dos_bancos() {
    let saldos = ["-900,00", "-905,00", "-805,00"];
    let i = sisplan::ler_pedacos(
        "a.pdf",
        &[pagina_sisplan(
            "12345-6 - DESC - FUNDO MODELO",
            "-1.000,00",
            saldos[2],
            &[
                (
                    1,
                    "1-1",
                    &["VENDA NACIONAL"],
                    "COBRANCA ESCRITURAL. CLIENTE MODELO LTDA - AP NR: 1-1",
                    "100,00",
                    "0,00",
                    saldos[0],
                ),
                (
                    2,
                    "",
                    &["JUROS RECEBIDOS"],
                    "JUROS FUNDO",
                    "0,00",
                    "5,00",
                    saldos[1],
                ),
                (
                    3,
                    "",
                    TRANSF,
                    "TRANSFERENCIA RECOMPRA FUNDO",
                    "100,00",
                    "0,00",
                    saldos[2],
                ),
            ],
        )],
    )
    .unwrap()
    .unwrap();
    let mut c = cfg_sisplan();
    // a mesma chave nos dois cadastros: cada um usa a sua
    c.contas = vec![
        regra("VENDA NACIONAL", "CLIENTE MODELO LTDA", "15"),
        regra("JUROS RECEBIDOS", "*", "15"),
    ];
    c.contas_desconto = vec![regra("VENDA NACIONAL", "CLIENTE MODELO LTDA", "4698")];
    c.arquivo_empresa = "importacao_extrato.json".into();
    c.arquivo_desconto = "desconto_duplicatas.json".into();
    let mut fundo = banco(false);
    fundo.desconto = true;
    let r = processar(&c, &fundo, &i, None, &HashSet::new(), "09/2026");
    assert_eq!(r.lancs[0].conta, "4698");
    assert_eq!(r.lancs[0].situacao, OK);
    // os juros só têm conta no cadastro dos bancos: ficam pendentes
    assert!(r.lancs[1].pendente() && r.lancs[1].conta.is_empty());
    // o desconto e a recompra já saem no TXT do banco
    assert_eq!(r.lancs[2].situacao, JA_LANCADO);
    assert_eq!(c.arquivo_de(&fundo), c.arquivo_desconto);

    let b = banco(false);
    let r = processar(&c, &b, &i, None, &HashSet::new(), "09/2026");
    assert_eq!(r.lancs[1].conta, "15");
    assert!(r.lancs.iter().all(|l| l.conta != "4698"));
    assert_eq!(c.arquivo_de(&b), c.arquivo_empresa);
}

/// O relatório do `sisplan_do_itau` como o Sisplan exporta em CSV (só as colunas usadas e mais algumas).
fn csv_sisplan() -> String {
    let linha = |lanc: &str,
                 dia: u32,
                 doc: &str,
                 classe: &str,
                 obs: &str,
                 op: &str,
                 v: &str,
                 s: &str| {
        format!(
            "\"CONTA\";{lanc};\"{doc}\";\"12345-6\";\"ITAU - EMPRESA MODELO\";{v};{s};{dia:02}/07/2026;\"{classe}\";\"{op}\";1000;\"{obs}\"\r\n"
        )
    };
    let compra = "FORNECEDOR MODELO LTDA - AP NR:000123";
    [
        "Tipo;Lancamento;Numero;Conta;Desc_Conta;Valor;Saldo;DtCont;DesGrupo;Operacao;SaldoIni;Obs\r\n".to_string(),
        linha("1", 1, "300001", "TRANSF ENTRE CONTAS MESMA EMPRESA", "RECEBIMENTO CARTAO CIELO", "+", "500", "1500"),
        linha("2", 2, "000045", "OUTRAS EMBALAGENS", "MODELO SISTEMAS DE ARMAZENAGEM, COMERCIO DE EQUIPAMENTOS PARA LOGISTICA E SERVICO", "-", "100", "1400"),
        linha("3", 2, "200001-01", "PRODUTO PARA REVENDA", compra, "-", "1500", "-100"),
        linha("4", 2, "200001-01", "PRODUTO PARA REVENDA", compra, "-", "1500", "-1600"),
        linha("5", 3, "1001C-1/2", "VENDA NACIONAL", "", "+", "300", "-1300"),
    ]
    .concat()
}

#[test]
fn sisplan_csv_da_o_mesmo_que_o_pdf() {
    let pdf = sisplan::ler_pedacos("a.pdf", &[sisplan_do_itau("-1.300,00")])
        .unwrap()
        .unwrap();
    let csv = sisplan::ler_csv("a.csv", &csv_sisplan(), false)
        .unwrap()
        .unwrap();
    assert_eq!(csv.banco, pdf.banco);
    assert_eq!(
        (
            csv.saldo_inicial,
            csv.saldo_final,
            csv.creditos,
            csv.debitos
        ),
        (
            pdf.saldo_inicial,
            pdf.saldo_final,
            pdf.creditos,
            pdf.debitos
        )
    );
    let sem_id = |i: &Importado| {
        let mut l = i.linhas.clone();
        l.iter_mut().for_each(|l| l.interno.clear());
        l
    };
    assert_eq!(sem_id(&csv), sem_id(&pdf));
}

#[test]
fn sisplan_csv_com_a_data_da_coluna_do_banco() {
    // baixado (DtCont) seis dias depois do dia em que o banco pagou (DtLanc)
    let t = csv_sisplan()
        .replace(";DtCont;", ";DtLanc;DtCont;")
        .replace(";03/07/2026;", ";03/07/2026;09/07/2026;")
        .replace(";01/07/2026;", ";01/07/2026;01/07/2026;")
        .replace(";02/07/2026;", ";02/07/2026;02/07/2026;");
    let arq = std::env::temp_dir().join(format!("sisplan_dt_lanc_{}.csv", std::process::id()));
    std::fs::write(&arq, t).unwrap();
    let ultima = |dt_lanc: bool| {
        let b = Banco {
            sistema: String::new(),
            dt_lanc,
            ..banco(false)
        };
        let i = sisplan::importar(&arq.display().to_string(), Some(&b)).unwrap();
        assert_eq!(i.saldo_final, -1300.0);
        i.linhas[4].data.unwrap().format("%d/%m/%Y").to_string()
    };
    let datas = (ultima(false), ultima(true));
    std::fs::remove_file(&arq).unwrap();
    assert_eq!(datas, ("09/07/2026".into(), "03/07/2026".into()));
    // sem a coluna pedida, não é o relatório
    assert!(sisplan::ler_csv("a.csv", &csv_sisplan(), true).is_none());
}

#[test]
fn sisplan_csv_corta_a_classe_como_o_pdf() {
    for (classe, linha) in [
        ("COMISSAO DE COBRANCA TERCERIZADA", "COMISSAO DE COBRANCA"),
        (
            "TARIFA DE ANTECIPACAO DE CARTAO",
            "TARIFA DE ANTECIPACAO DE",
        ),
        (
            "ALIMENTACAO/PASSAGEM/HOSPEDAGEM DE COLECAO",
            "ALIMENTACAO/PASSAGEM/HOSPEDA",
        ),
        ("CONTRIBUICAO CONFEDERATIVA", "CONTRIBUICAO CONFEDERATIVA"),
        (
            "JUROS DESCONTO/ANTECIPACAO DE BOLETOS",
            "JUROS DESCONTO/ANTECIPACAO",
        ),
    ] {
        let t = csv_sisplan().replace("VENDA NACIONAL", classe);
        let i = sisplan::ler_csv("a.csv", &t, false).unwrap().unwrap();
        assert_eq!(i.linhas[4].historico, linha);
    }
}

#[test]
fn sisplan_csv_recusa_o_que_nao_confere() {
    let com =
        |de: &str, para: &str| sisplan::ler_csv("a.csv", &csv_sisplan().replace(de, para), false);
    let e = com(";1400;", ";1400,01;").unwrap().unwrap_err();
    assert!(e.0.contains("na linha de 02/07/2026"), "{}", e.0);
    let e = com(
        "\"12345-6\";\"ITAU - EMPRESA MODELO\";300;",
        "\"999\";\"OUTRO\";300;",
    )
    .unwrap()
    .unwrap_err();
    assert!(e.0.contains("mais de uma conta"), "{}", e.0);
    // o milhar de quem salvou no Excel
    assert!(com(";1500;-100;", ";1.500,00;-100,00;").unwrap().is_ok());
    // outro CSV
    assert!(com("SaldoIni", "Outra").is_none());
}

#[test]
fn sisplan_com_csv_na_pasta_o_pdf_nem_e_aberto() {
    let dir = std::env::temp_dir().join(format!("sisplan_csv_{}", std::process::id()));
    let mes = dir.join("2026").join("07-2026").join("RELATORIOS");
    std::fs::create_dir_all(&mes).unwrap();
    std::fs::write(mes.join("a ruim.pdf"), "não é pdf").unwrap();
    std::fs::write(mes.join("itau.csv"), csv_sisplan()).unwrap();
    std::fs::write(mes.join("cartao.csv"), "Data;Valor\r\n01/07/2026;10\r\n").unwrap();
    let mut c = cfg_sisplan();
    c.sisplan = true;
    c.pasta = dir.display().to_string();
    c.pasta_sistema = ".".into();
    let mut b = banco(false);
    b.sem_extrato = true;
    b.sistema = "12345-6 - ITAU - EMPRESA MODELO".into();
    let a = achar_arquivos(&c, &b, "07/2026");
    assert!(a.sistema.unwrap().ends_with("itau.csv"));
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn sisplan_acha_o_mes_na_pasta_da_outra_empresa() {
    let dir = std::env::temp_dir().join(format!("sisplan_outra_{}", std::process::id()));
    let outra = dir.join("OUTRA").join("2026").join("EXTRATOS-SISTEMA");
    let mes = dir.join("EMPRESA").join("2026").join("07-2026");
    std::fs::create_dir_all(&outra).unwrap();
    std::fs::create_dir_all(&mes).unwrap();
    // a descrição da conta vem inteira no CSV e cortada no PDF, de onde saiu o cadastro
    let csv = csv_sisplan().replace("EMPRESA MODELO", "EMPRESA MODELO MICROEMP");
    std::fs::write(outra.join("a 06.csv"), csv.replace("/07/2026", "/06/2026")).unwrap();
    std::fs::write(outra.join("b 07.csv"), &csv).unwrap();
    let mut c = cfg_sisplan();
    c.sisplan = true;
    c.pasta = dir.join("EMPRESA").display().to_string();
    c.pasta_sistema = ".".into();
    c.outra_pasta_sistema = dir
        .join("OUTRA")
        .join("{aaaa}")
        .join("EXTRATOS-SISTEMA")
        .display()
        .to_string();
    let mut b = banco(false);
    b.sem_extrato = true;
    b.sistema = "12345-6 - ITAU - EMPRESA MODELO".into();
    let achado = |comp: &str| achar_arquivos(&c, &b, comp).sistema;
    let a = achado("07/2026").unwrap();
    assert!(a.ends_with("b 07.csv"), "{a}");
    assert!(sisplan::importar(&a, Some(&b)).is_ok());
    assert!(achado("06/2026").unwrap().ends_with("a 06.csv"));
    assert_eq!(achado("08/2026"), None);
    // sem o relatório lá, vale o da pasta do mês
    std::fs::remove_file(outra.join("b 07.csv")).unwrap();
    std::fs::write(mes.join("itau.csv"), &csv).unwrap();
    assert!(achado("07/2026").unwrap().ends_with("itau.csv"));
    // outra conta que só começa igual não serve
    b.sistema = "12345-6 - ITAU - EMPRESA MOD".into();
    assert!(sisplan::importar(&mes.join("itau.csv").display().to_string(), Some(&b)).is_err());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn sisplan_transferencia_do_cartao_sai_so_no_txt_do_banco() {
    // o relatório do cartão traz a mesma transferência que o do banco: a contrapartida é o próprio cartão
    let i = sisplan::ler_pedacos(
        "a.pdf",
        &[pagina_sisplan(
            "00001 - CONTA CARTAO CIELO LOJA - EMPRESA MODELO",
            "500,00",
            "200,00",
            &[
                (
                    1,
                    "1002C-1/2",
                    &["VENDA NACIONAL"],
                    "",
                    "200,00",
                    "0,00",
                    "700,00",
                ),
                (
                    1,
                    "300001",
                    TRANSF,
                    "RECEBIMENTO CARTAO CIELO",
                    "0,00",
                    "500,00",
                    "200,00",
                ),
            ],
        )],
    )
    .unwrap()
    .unwrap();
    let mut b = banco(false);
    b.contabil = "2001".into();
    let r = processar(&cfg_sisplan(), &b, &i, None, &HashSet::new(), "07/2026");
    assert_eq!(r.lancs[0].situacao, OK);
    assert_eq!(r.lancs[1].situacao, JA_LANCADO);
    assert!(!r.lancs[1].pendente() && !r.lancs[1].no_txt());
}

#[test]
fn conta_so_do_banco_vale_antes_da_conta_da_empresa() {
    let mut c = cfg_sisplan();
    let i = sisplan::ler_pedacos("a.pdf", &[sisplan_do_itau("-1.300,00")])
        .unwrap()
        .unwrap();
    let mut b = banco(false);
    b.contas = vec![Regra {
        historico: "VENDA NACIONAL".into(),
        nome: "*".into(),
        conta: "9999".into(),
        prefixo: String::new(),
        ..Default::default()
    }];
    c.bancos = vec![b.clone()];
    let conta = |b: &Banco| {
        let r = processar(&c, b, &i, None, &HashSet::new(), "07/2026");
        r.lancs[4].conta.clone()
    };
    assert_eq!(conta(&b), "9999");
    assert_eq!(conta(&banco(false)), "4001");
}

#[test]
fn situacao_de_cada_banco() {
    use super::tela::bancos::{situacao, Lido, Situacao};
    let c = cfg_sisplan();
    let ler = || {
        sisplan::ler_pedacos("a.pdf", &[sisplan_do_itau("-1.300,00")])
            .unwrap()
            .unwrap()
    };
    let ver = |c: &Config, b: &Banco, l: &Lido| situacao(c, b, l, &HashSet::new(), "07/2026");
    let mut b = banco(false);
    // sem o relatório, ou sem o OFX de uma conta que tem extrato
    assert_eq!(ver(&c, &b, &Lido::default()), Situacao::FaltaArquivo);
    let l = Lido {
        imp: Some(ler()),
        ofx: None,
    };
    assert_eq!(ver(&c, &b, &l), Situacao::FaltaArquivo);
    // conta sem extrato: vale só o relatório, e o que não tem conta no cadastro é pendente
    b.sem_extrato = true;
    let r = processar(&c, &b, &ler(), None, &HashSet::new(), "07/2026");
    assert!(r.contagem().2 > 0);
    assert_eq!(ver(&c, &b, &l), Situacao::Pendentes(r.contagem().2));
    let mut todas = c.clone();
    for l in r.lancs.iter().filter(|l| l.pendente()) {
        todas.contas.push(Regra {
            historico: l.historico.clone(),
            nome: l.chave_nome.clone(),
            conta: "5001".into(),
            prefixo: String::new(),
            ..Default::default()
        });
    }
    assert_eq!(ver(&todas, &b, &l), Situacao::Pronto);
}

/// As linhas do dia aberto somam o que a aba Dias mostra, com cada caso da conciliação.
#[test]
fn conciliacao_do_dia_soma_o_dia() {
    use super::tela::dia::itens_do_dia;
    let c = cfg();
    let linha = |interno: &str, dia: u32, valor: f64, hist: &str| LinhaSistema {
        interno: interno.into(),
        data: Some(d(dia)),
        credito: valor.max(0.0),
        debito: (-valor).max(0.0),
        historico: norm(hist),
        ..Default::default()
    };
    let juros = "3.3.04.0007 - JUROS E IOF";
    let imp = Importado {
        linhas: vec![
            linha("1", 1, -10.0, juros),
            linha("2", 1, -10.0, juros), // repetido
            linha("3", 2, -50.0, juros), // no banco em 3/9
            linha("4", 4, -30.0, juros), // com o 5, um só no banco
            linha("5", 4, -20.0, juros),
            linha("6", 5, -7.0, "9.9.99.9999 - TARIFA"), // IGNORAR
        ],
        ..Default::default()
    };
    let o = ofx(&[
        (1, -10.0, "IOF", "a"),
        (3, -50.0, "IOF", "b"),
        (4, -50.0, "IOF", "c"),
        (5, 8.0, "REND PAGO", "e"),
    ]);
    let ver = |fora: &[&str]| {
        let fora: HashSet<String> = fora.iter().map(|s| s.to_string()).collect();
        let r = processar(&c, &banco(false), &imp, Some(&o), &fora, "09/2026");
        for dia in &r.dias {
            let v = itens_do_dia(&r, &o, dia.data);
            let soma = |f: fn(&super::tela::dia::ItemDia) -> Option<f64>| {
                arred(v.iter().filter_map(f).sum::<f64>())
            };
            assert_eq!(soma(|i| i.banco), dia.ofx, "{}", dia.data);
            assert_eq!(soma(|i| i.dominio), dia.sistema, "{}", dia.data);
            if dia.diferenca() != 0.0 {
                assert!(v.iter().any(|i| i.difere), "{}", dia.data);
            }
        }
        r
    };
    let r = ver(&[]);
    let v = itens_do_dia(&r, &o, d(1));
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].banco, v[0].dominio), (Some(-10.0), Some(-10.0)));
    assert!(v[1].aviso.contains("repetido"), "{}", v[1].aviso);
    assert!(itens_do_dia(&r, &o, d(2))[0].aviso.contains("03/09"));
    assert!(itens_do_dia(&r, &o, d(3))[0].aviso.contains("02/09"));
    // tirar o repetido fecha o dia; tirar o que só o OFX tem abre
    let id = v[1].id.clone();
    let r = ver(&[&id, "O:e"]);
    let dif = |n: u32| {
        let x = r.dias.iter().find(|x| x.data == d(n)).unwrap();
        x.diferenca()
    };
    assert_eq!((dif(1), dif(5)), (0.0, -8.0));
    let v = itens_do_dia(&r, &o, d(1));
    assert_eq!((v[1].dominio, v[1].fora), (None, Some(-10.0)));
}

#[test]
fn observacoes_no_historico() {
    let ids: HashSet<String> = ["S:1".to_string()].into();
    let obs: BTreeMap<String, String> = [("S:2".into(), "banco no dia seguinte".into())].into();
    let mut h = json!({});
    guardar_decisoes(&mut h, "Gabardine", "09/2026", "itau", &ids);
    guardar_observacoes(&mut h, "Gabardine", "09/2026", "itau", &obs);
    assert_eq!(observacoes(&h, "Gabardine", "09/2026", "itau"), obs);
    assert_eq!(decisoes(&h, "Gabardine", "09/2026", "itau"), ids);
    assert!(observacoes(&h, "Gabardine", "10/2026", "itau").is_empty());
    assert!(h.get("Gabardine").is_none());
}

/// Empresa de mentira com dois bancos e `"contas_por_banco"` só quando `separadas`.
fn cadastro_de_dois_bancos(nome: &str, separadas: bool) -> (std::path::PathBuf, Cadastro) {
    let raiz = std::env::temp_dir().join(format!("impext_{nome}_{}", std::process::id()));
    std::fs::remove_dir_all(&raiz).ok();
    let emp = raiz.join("cadastro/empresas/modelo");
    std::fs::create_dir_all(&emp).unwrap();
    std::fs::create_dir_all(raiz.join("cadastro/geral")).unwrap();
    let gravar = |p: std::path::PathBuf, v: Value| nucleo::json::gravar(&p, &v).unwrap();
    gravar(
        raiz.join("cadastro/geral/importacao_extrato.json"),
        json!({"ofx": {"regras": [
            {"id": "rendimento", "texto": ["REND PAGO"], "chave": "RENDIMENTO"}
        ]}}),
    );
    gravar(
        emp.join("empresa.json"),
        json!({"nome": "Modelo", "pasta": "", "automacoes": ["importacao_extrato"]}),
    );
    gravar(
        emp.join("bancos.json"),
        json!([
            {"id": "um", "banco": "BANCO UM", "contabil": "11"},
            {"id": "dois", "banco": "BANCO DOIS", "contabil": "12",
             "contas": [{"historico": "APLICACAO", "nome": "", "conta": "68"}]}
        ]),
    );
    let mut regras = json!({
        "contas": [
            {"historico": "APLICACAO", "nome": "", "conta": "67"},
            {"historico": "RENDIMENTO", "nome": "", "conta": "500"},
            {"historico": "TARIFA", "nome": "*", "conta": "389", "prefixo": "TAR"}
        ],
        "ofx": {"regras": [
            {"id": "tela_saida_tarifa", "texto": ["TARIFA"], "tipo": "saida", "chave": "TARIFA"}
        ]}
    });
    if separadas {
        regras["contas_por_banco"] = json!(true);
    }
    gravar(emp.join("importacao_extrato.json"), regras);
    let cad = Cadastro::da_raiz(&raiz);
    (raiz, cad)
}

fn ler_modelo(cad: &Cadastro) -> Config {
    let (todas, erros) = cad.empresas();
    assert!(erros.is_empty());
    config(cad, &todas[0]).unwrap()
}

fn conta_do_extrato(c: &Config, banco: usize, valor: f64, memo: &str) -> String {
    let dia = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
    sugerir_do_extrato(c, &c.bancos[banco], dia, valor, memo).conta
}

#[test]
fn contas_separadas_mudam_so_no_banco_escolhido() {
    let (raiz, cad) = cadastro_de_dois_bancos("separadas", true);
    let empresa = raiz.join("cadastro/empresas/modelo/importacao_extrato.json");
    let antes = std::fs::read(&empresa).unwrap();
    let c = ler_modelo(&cad);
    // os dois começam com as contas da empresa, e a que o banco já tinha no bancos.json vale por cima
    for b in [0, 1] {
        assert_eq!(conta_do_extrato(&c, b, -30.0, "TARIFA PACOTE"), "389");
        assert_eq!(conta_do_extrato(&c, b, 5.0, "REND PAGO"), "500");
        assert_eq!(c.contas_cadastradas(&c.bancos[b]).unwrap().len(), 3);
        assert!(!c.arquivo_de(&c.bancos[b]).exists());
    }
    let aplicacao = |c: &Config, b: usize| {
        let v = c.contas_cadastradas(&c.bancos[b]).unwrap();
        v.iter()
            .find(|r| r.historico == "APLICACAO")
            .map(|r| r.conta.clone())
    };
    assert_eq!(aplicacao(&c, 0).as_deref(), Some("67"));
    assert_eq!(aplicacao(&c, 1).as_deref(), Some("68"));

    // no segundo: muda uma conta, apaga outra e cria uma regra do extrato
    let arq = c.arquivo_para_gravar(&c.bancos[1]).unwrap();
    gravar_conta(arq, "TARIFA", "*", IGNORAR, None).unwrap();
    gravar_conta(arq, "APLICACAO", "", "", None).unwrap();
    gravar_regra_ofx(arq, "SEGURO", false, "", "700").unwrap();
    let c = ler_modelo(&cad);
    assert_eq!(conta_do_extrato(&c, 1, -30.0, "TARIFA PACOTE"), IGNORAR);
    assert_eq!(conta_do_extrato(&c, 1, -9.0, "SEGURO"), "700");
    assert_eq!(conta_do_extrato(&c, 1, 5.0, "REND PAGO"), "500");
    // a apagada não volta pela lista da empresa nem pelo bancos.json
    assert_eq!(aplicacao(&c, 1), None);
    // o primeiro e o arquivo da empresa ficam como estavam
    assert_eq!(conta_do_extrato(&c, 0, -30.0, "TARIFA PACOTE"), "389");
    assert_eq!(conta_do_extrato(&c, 0, -9.0, "SEGURO"), "");
    assert_eq!(aplicacao(&c, 0).as_deref(), Some("67"));
    assert_eq!(std::fs::read(&empresa).unwrap(), antes);
    // gravar de novo não recomeça o arquivo do banco
    c.arquivo_para_gravar(&c.bancos[1]).unwrap();
    assert_eq!(
        conta_do_extrato(&ler_modelo(&cad), 1, -9.0, "SEGURO"),
        "700"
    );
    std::fs::remove_dir_all(raiz).ok();
}

#[test]
fn sem_a_opcao_os_bancos_continuam_com_as_contas_da_empresa() {
    let (raiz, cad) = cadastro_de_dois_bancos("juntas", false);
    let c = ler_modelo(&cad);
    assert!(c.bancos.iter().all(|b| b.proprio.is_none()));
    let arq = c.arquivo_para_gravar(&c.bancos[1]).unwrap();
    assert_eq!(arq, c.arquivo_empresa);
    gravar_conta(arq, "TARIFA", "*", "390", None).unwrap();
    let c = ler_modelo(&cad);
    assert_eq!(conta_do_extrato(&c, 0, -30.0, "TARIFA"), "390");
    std::fs::remove_dir_all(raiz).ok();
}

#[test]
fn conta_de_fornecedor_vale_para_todos_os_bancos() {
    let (raiz, cad) = cadastro_de_dois_bancos("fornecedores", true);
    let empresa = raiz.join("cadastro/empresas/modelo/importacao_extrato.json");
    let mut d: Value = nucleo::json::ler(&empresa).unwrap();
    d["contas_fornecedores"] = json!(["9001", "9002"]);
    d["contas"].as_array_mut().unwrap().extend([
        json!({"historico": "*", "nome": "FORNECEDOR MODELO LTDA", "conta": "9001"}),
        // regra da classe inteira, mesmo com conta de fornecedor: é de cada banco
        json!({"historico": "VIAGEM", "nome": "*", "conta": "9002"}),
    ]);
    nucleo::json::gravar(&empresa, &d).unwrap();
    let ver = |c: &Config, b: usize, h: &str, n: &str| {
        Regras::do_banco(c, &c.bancos[b])
            .achar(h, n)
            .map(|(_, r)| r.conta.clone())
            .unwrap_or_default()
    };
    let gravar = |b: usize, h: &str, n: &str, conta: &str, marcado: Option<bool>| {
        let c = ler_modelo(&cad);
        c.gravar(&c.bancos[b], h, n, conta, marcado, None).unwrap()
    };
    const F: &str = "FORNECEDOR MODELO LTDA";
    // o nome do fornecedor continua valendo antes da classe, mesmo com a classe no arquivo do banco
    assert!(!gravar(0, "VIAGEM", "*", "9001", None));
    let c = ler_modelo(&cad);
    assert_eq!(ver(&c, 0, "VIAGEM", F), "9001");
    assert_eq!(ver(&c, 0, "VIAGEM", "OUTRO"), "9001");
    assert_eq!(ver(&c, 1, "VIAGEM", "OUTRO"), "9002");

    // conta da lista: todos os bancos, também o que já tinha arquivo
    assert!(gravar(1, "*", F, "9002", None));
    let c = ler_modelo(&cad);
    assert_eq!(
        (ver(&c, 0, "X", F), ver(&c, 1, "X", F)),
        ("9002".into(), "9002".into())
    );
    assert!(Config::e_comum(&c.bancos[0], &regra("*", F, "9002")));
    // fora da lista e sem marcar: só no banco; IGNORAR nunca é de todos, nem marcado
    assert!(!gravar(1, "SITE", "NOVO LTDA", "9003", None));
    assert!(!gravar(1, "*", F, IGNORAR, Some(true)));
    let c = ler_modelo(&cad);
    assert_eq!(ver(&c, 0, "SITE", "NOVO LTDA"), "");
    assert_eq!(
        (ver(&c, 0, "X", F), ver(&c, 1, "X", F)),
        ("9002".into(), IGNORAR.into())
    );
    // marcada como fornecedor: entra na lista, vale para todos e a do banco sai da frente
    assert!(gravar(1, "SITE", "NOVO LTDA", "9004", Some(true)));
    let c = ler_modelo(&cad);
    assert!(c.fornecedores.contains("9004"));
    assert_eq!(ver(&c, 0, "SITE", "NOVO LTDA"), "9004");
    assert_eq!(ver(&c, 1, "SITE", "NOVO LTDA"), "9004");
    // desmarcada: só no banco
    assert!(!gravar(0, "SITE", "NOVO LTDA", "9001", Some(false)));
    assert_eq!(ver(&ler_modelo(&cad), 1, "SITE", "NOVO LTDA"), "9004");
    // apagar a do banco volta para a de todos; apagar a de todos tira dos dois
    assert!(!gravar(1, "*", F, "", None));
    assert_eq!(ver(&ler_modelo(&cad), 1, "X", F), "9002");
    assert!(gravar(1, "*", F, "", None));
    let c = ler_modelo(&cad);
    assert_eq!(
        (ver(&c, 0, "X", F), ver(&c, 1, "X", F)),
        (String::new(), String::new())
    );
    std::fs::remove_dir_all(raiz).ok();
}

fn linhas_de(texto: &[&[&str]]) -> Vec<Vec<Celula>> {
    let celula = |t: &&str| match t.strip_prefix('=') {
        Some(n) => Celula::Num(n.parse().unwrap()),
        None if t.is_empty() => Celula::Vazia,
        None => Celula::Texto(t.to_string()),
    };
    texto
        .iter()
        .map(|l| l.iter().map(celula).collect())
        .collect()
}

fn vendas_da_cielo(total: &str) -> Vec<Vec<Celula>> {
    linhas_de(&[
        &["Detalhado de vendas Cielo"],
        &[
            "Quantidade de vendas",
            "Valor bruto",
            "Taxa/tarifa",
            "Valor líquido",
        ],
        &["=4", total, "=-17", "R$\u{a0}483,00"],
        &[
            "Data da venda",
            "Hora da venda",
            "Estabelecimento",
            "CPF/CNPJ do estabelecimento",
            "Forma de pagamento",
            "Quantidade total de parcelas",
            "Bandeira",
            "Valor bruto",
            "Taxa/tarifa",
            "Valor líquido",
            "Status da venda",
        ],
        &[
            "01/07/2026",
            "12:00",
            "111",
            "",
            "Crédito parcelado loja",
            "05",
            "Visa",
            "=200",
            "=-10",
            "=190",
            "Aprovada",
        ],
        &[
            "01/07/2026",
            "12:00",
            "111",
            "",
            "Débito à vista",
            "",
            "Elo",
            "=100",
            "=-2",
            "=98",
            "Aprovada",
        ],
        &[
            "01/07/2026",
            "12:00",
            "111",
            "",
            "Débito à vista",
            "",
            "Elo",
            "=100",
            "=-2",
            "=98",
            "Contestada total",
        ],
        &[
            "02/07/2026",
            "13:00",
            "222",
            "",
            "Débito à vista",
            "",
            "Elo",
            "=100",
            "=-3",
            "=97",
            "Não aprovada",
        ],
    ])
}

#[test]
fn vendas_da_operadora_no_lugar_do_relatorio_do_sistema() {
    use super::vendas::{importar, Operadora};
    let mut c = cfg_sisplan();
    c.contas = vec![
        regra("VENDA NACIONAL", "*", "142"),
        regra("COMISSAO DE CARTAO", "*", "345"),
    ];
    let mut b = banco(false);
    b.vendas = Some(Operadora::Cielo);
    b.sem_extrato = true;
    let i = importar("c.xlsx", &vendas_da_cielo("R$\u{a0}500,00"), &b).unwrap();
    // a cancelada fica de fora, a contestada entra, e as duas iguais têm ids diferentes
    assert_eq!((i.linhas.len(), i.creditos, i.debitos), (3, 400.0, 0.0));
    assert_eq!(i.avisos.len(), 3);
    assert_ne!(i.linhas[1].interno, i.linhas[2].interno);
    let r = processar(&c, &b, &i, None, &HashSet::new(), "07/2026");
    assert_eq!(r.contagem().2, 0);
    assert_eq!(r.lancs[0].conta, "142");
    assert_eq!(
        r.lancs[0].texto,
        "RCTO CARTAO CIELO CREDITO PARCELADO LOJA 5X VISA VENDA NACIONAL"
    );
    // com a taxa: uma linha por venda, a débito da despesa
    b.vendas_taxa = true;
    let i = importar("c.xlsx", &vendas_da_cielo("R$\u{a0}500,00"), &b).unwrap();
    assert_eq!((i.linhas.len(), i.debitos), (6, 14.0));
    let r = processar(&c, &b, &i, None, &HashSet::new(), "07/2026");
    assert_eq!(
        (r.lancs[1].conta.as_str(), r.lancs[1].debito),
        ("345", 10.0)
    );
    // só o estabelecimento do banco; o total que não fecha é recusado
    b.vendas_codigo = "333".into();
    assert!(importar("c.xlsx", &vendas_da_cielo("R$\u{a0}500,00"), &b).is_err());
    b.vendas_codigo.clear();
    assert!(importar("c.xlsx", &vendas_da_cielo("R$\u{a0}501,00"), &b).is_err());
    b.vendas = Some(Operadora::Stone);
    assert!(importar("c.xlsx", &vendas_da_cielo("R$\u{a0}500,00"), &b).is_err());

    let stone = linhas_de(&[
        &[
            "DOCUMENTO",
            "STONECODE",
            "DATA DA VENDA",
            "BANDEIRA",
            "PRODUTO",
            "STONE ID",
            "N DE PARCELAS",
            "VALOR BRUTO",
            "VALOR LIQUIDO",
            "ULTIMO STATUS",
        ],
        &[
            "",
            "9",
            "31/07/2026 12:00",
            "MasterCard",
            "Credito",
            "77",
            "6",
            "1.649,500000",
            "1.564,805206",
            "Aprovada",
        ],
    ]);
    let i = importar("s.xlsx", &stone, &b).unwrap();
    assert_eq!((i.creditos, i.debitos), (1649.5, 84.69));
    assert_eq!(i.linhas[0].obs, "CARTAO STONE CREDITO 6X MASTERCARD");
}

#[test]
fn taxa_que_o_banco_ja_lancou_nao_entra_de_novo() {
    use super::vendas::{importar, marcar_ja_no_banco, Operadora};
    let mut c = cfg_sisplan();
    c.contas = vec![
        regra("VENDA NACIONAL", "*", "142"),
        regra("COMISSAO DE CARTAO", "*", "345"),
    ];
    let mut b = banco(false);
    b.vendas = Some(Operadora::Stone);
    b.vendas_taxa = true;
    let cab: &[&str] = &[
        "STONECODE",
        "DATA DA VENDA",
        "BANDEIRA",
        "PRODUTO",
        "STONE ID",
        "N DE PARCELAS",
        "VALOR BRUTO",
        "VALOR LIQUIDO",
        "ULTIMO STATUS",
    ];
    let v = |d: &'static str, id: &'static str, liq: &'static str| {
        vec![
            "9", d, "VISA", "Credito", id, "1", "100,00", liq, "Aprovada",
        ]
    };
    let vendas = [
        v("02/07/2026 10:00", "1", "95,00"),
        v("10/07/2026 10:00", "2", "94,00"),
        v("11/07/2026 10:00", "3", "93,00"),
        v("20/07/2026 10:00", "4", "92,00"),
        v("20/07/2026 11:00", "5", "91,00"),
        v("20/07/2026 12:00", "6", "90,00"),
    ];
    let linhas: Vec<&[&str]> = std::iter::once(cab)
        .chain(vendas.iter().map(|l| l.as_slice()))
        .collect();
    let mut i = importar("s.xlsx", &linhas_de(&linhas), &b).unwrap();
    let dia = |d| NaiveDate::from_ymd_opt(2026, 7, d).unwrap();
    // 13/07: sexta e sábado juntos; 15/07: taxa que não é de venda nenhuma; 01/07: venda de junho
    // 21/07: só duas das três vendas do dia, com um centavo do arredondamento
    let no_banco = [
        (dia(1), 7.0),
        (dia(13), 13.0),
        (dia(15), 50.0),
        (dia(21), 18.01),
    ];
    marcar_ja_no_banco(&mut i, "BANCO", &no_banco, Some(dia(31)));
    assert_eq!(i.avisos.len(), 1, "{:?}", i.avisos);
    let r = processar(&c, &b, &i, None, &HashSet::new(), "07/2026");
    let taxas: Vec<(f64, &str)> = r
        .lancs
        .iter()
        .filter(|l| l.debito > 0.0)
        .map(|l| (l.debito, l.situacao.as_str()))
        .collect();
    assert_eq!(
        taxas,
        [
            (5.0, OK),
            (6.0, JA_LANCADO),
            (7.0, JA_LANCADO),
            (8.0, JA_LANCADO),
            (9.0, OK),
            (10.0, JA_LANCADO)
        ]
    );
    // sem o mês seguinte, avisa que as últimas vendas podem estar nele
    marcar_ja_no_banco(&mut i, "BANCO", &[], Some(dia(20)));
    assert!(i.avisos[1].contains("mês seguinte"));
}

const NOVA_PAGINA: &[&[&str]] = &[
    &["", "", "Extrato da Conta"],
    &[
        "DATA",
        "LANÇAMENTO",
        "TÍTULO",
        "RAZÃO SOCIAL",
        "HISTÓRICO",
        "ORIGEM",
        "CRÉDITO",
        "DÉBITO",
        "SALDO",
    ],
];

/// O Extrato de Caixas / Bancos em duas páginas, com o saldo final e o total dados.
fn caixas_bancos_exemplo(saldo: &str, total: &str) -> Vec<Vec<Celula>> {
    let mut v: Vec<&[&str]> = vec![
        &["", "", "", "EXTRATO DE CAIXAS / BANCOS"],
        &["Período de 01/09/2026 a 30/09/2026"],
        &["", "7 - BANCO ITAÚ"],
        &["SALDO INICIAL", "CRÉDITOS", "DÉBITOS", "SALDO FINAL"],
        &["1.000,00", "3.500,00", "1.300,00", "3.200,00"],
    ];
    v.extend(&NOVA_PAGINA[1..]);
    v.extend::<[&[&str]; 3]>([
        &[
            "01/09/2026",
            "10/1",
            "5/1",
            "TECMOBIL MOVEIS E …",
            "CT-e 5/1, Motorista: …",
            "Conhecimento de Frete",
            "3.000,00",
            "",
            "4.000,00",
        ],
        &[
            "02/09/2026",
            "11",
            "",
            "GABARDINE LTDA …",
            "TRANSF outro banco ",
            "Transferência entre Contas",
            "500,00",
            "",
            "4.500,00",
        ],
        &[
            "02/09/2026",
            "12",
            "",
            "GABARDINE LTDA …",
            "pag salario",
            "Lancamento Manual",
            "",
            "1.000,00",
            "3.500,00",
        ],
    ]);
    v.extend(NOVA_PAGINA);
    let fim: [&[&str]; 3] = [
        &[
            "03/09/2026",
            "13",
            "",
            "GABARDINE LTDA …",
            "acerto",
            "Lancamento Manual",
            "",
            "300,00",
            saldo,
        ],
        &[
            "4 movimentos",
            "",
            "",
            "",
            "TOTAL DO PERÍODO",
            "",
            "3.500,00",
            "1.300,00",
            total,
        ],
        &["Emitido em 01/10/2026", "", "Página 2"],
    ];
    v.extend(fim);
    linhas_de(&v)
}

#[test]
fn le_o_extrato_de_caixas_e_bancos() {
    let mut c = cfg();
    c.plano = None;
    c.nomes_por_historico = vec!["GABARDINE LTDA".into()];
    c.regras_sistema = caixas_bancos::ler_regras(&json!({"regras_sistema": [
        {"nome": "Gabardine Ltda", "texto": "transf", "tipo": "entrada", "chave": "TRANSFERENCIA"},
        {"texto": ["SALARIO"], "chave": "SALARIOS"},
        {"nome": "TECMOBIL", "texto": "ACERTO", "chave": "OUTRO"},
    ]}));
    c.contas = vec![
        regra("TECMOBIL MOVEIS E ESTOFADOS LTDA", "", "100"),
        regra("SALARIOS", "", "187"),
        regra("GABARDINE LTDA", "", "999"),
    ];
    let mut b = banco(false);
    b.sistema = "7 - BANCO ITAÚ".into();
    b.contas = vec![regra("TRANSFERENCIA", "", JA_LANCADO)];
    let i = importar(
        &c,
        "x.xlsx",
        &caixas_bancos_exemplo("3.200,00", "3.200,00"),
        Some(&b),
    )
    .unwrap();
    assert_eq!(
        (i.linhas.len(), i.saldo_inicial, i.saldo_final),
        (4, 1000.0, 3200.0)
    );
    assert_eq!((i.creditos, i.debitos, i.repetidos), (3500.0, 1300.0, 0));
    let r = processar(&c, &b, &i, None, &HashSet::new(), "09/2026");
    let obtido: Vec<(&str, &str)> = r
        .lancs
        .iter()
        .map(|l| (l.conta.as_str(), l.situacao.as_str()))
        .collect();
    // o "acerto" da própria empresa não pega a conta gravada só com o nome dela
    assert_eq!(
        obtido,
        [
            ("100", OK),
            (JA_LANCADO, JA_LANCADO),
            ("187", OK),
            ("", FALTA_CONTA)
        ]
    );
    assert_eq!(
        r.lancs[0].texto,
        "VLR REF TECMOBIL MOVEIS E ESTOFADOS LTDA CTE 5/1"
    );
    assert_eq!(
        (
            r.lancs[3].historico.as_str(),
            r.lancs[3].chave_nome.as_str()
        ),
        ("ACERTO", "GABARDINE LTDA")
    );
    // dois nomes com o mesmo começo e contas diferentes: fica pendente
    c.contas
        .push(regra("TECMOBIL MOVEIS E COLCHOES", "", "101"));
    let exemplo = caixas_bancos_exemplo("3.200,00", "3.200,00");
    let dois = importar(&c, "x.xlsx", &exemplo, Some(&b)).unwrap();
    assert_eq!(dois.linhas[0].historico, "TECMOBIL MOVEIS E");
    // a conta escolhida na tela para esse par passa a valer
    c.contas.push(regra("ACERTO", "GABARDINE LTDA", "55"));
    let r = processar(&c, &b, &i, None, &HashSet::new(), "09/2026");
    assert_eq!(r.lancs[3].conta, "55");
}

#[test]
fn extrato_de_caixas_e_bancos_recusa_o_que_nao_fecha() {
    let c = cfg();
    let falha =
        |cel: &[Vec<Celula>], b: Option<&Banco>| importar(&c, "x.xlsx", cel, b).unwrap_err().0;
    let certo = caixas_bancos_exemplo("3.200,00", "3.200,00");
    assert!(importar(&c, "x.xlsx", &certo, None).is_ok());
    assert!(falha(&caixas_bancos_exemplo("3.201,00", "3.201,00"), None).contains("saldo não fecha"));
    assert!(falha(&caixas_bancos_exemplo("3.200,00", "3.201,00"), None).contains("TOTAL DO PER"));
    assert!(falha(&certo[..certo.len() - 2], None).contains("cortado"));
    let mut b = banco(false);
    b.sistema = "6 - SICOOB".into();
    assert!(falha(&certo, Some(&b)).contains("7 - BANCO ITAU"));
    let mut dois = certo.clone();
    dois.insert(12, vec![t("6 - SICOOB")]);
    assert!(falha(&dois, None).contains("mais de um banco"));
}

#[test]
fn pasta_por_assunto_e_depois_por_mes() {
    let s = |sub: &str| subpasta("/e", "09/2026", sub).replace('\\', "/");
    assert_eq!(s("EXTRATOS"), "/e/2026/09-2026/EXTRATOS");
    assert_eq!(s("EXTRATOS/{aaaa}/{mm}-{aaaa}"), "/e/EXTRATOS/2026/09-2026");
}

#[test]
fn ofx_com_o_nome_fora_do_memo() {
    let texto = "<ACCTID>0500000253<STMTTRN><DTPOSTED>20260910<TRNAMT>-50.00<FITID>1<NAME>FAV.: TECMOBIL<MEMO>PIX EMITIDO</STMTTRN>";
    let o = ler_ofx("x.ofx", texto.as_bytes()).unwrap();
    assert_eq!(
        (o.linhas[0].memo.as_str(), o.linhas[0].nome.as_str()),
        ("PIX EMITIDO", "FAV.: TECMOBIL")
    );
    let mut c = cfg();
    c.ofx.push(RegraOfx {
        textos: vec!["TECMOBIL".into()],
        chave: "TIT DESC PG MAIOR".into(),
        com_memo: true,
        entrada: None,
    });
    let gerado = |b: &Banco| {
        let r = processar(
            &c,
            b,
            &Importado::default(),
            Some(&o),
            &HashSet::new(),
            "09/2026",
        );
        (r.lancs[0].conta.clone(), r.lancs[0].obs.clone())
    };
    let mut b = banco(false);
    assert_eq!(gerado(&b), ("4701".into(), "PIX EMITIDO".into()));
    b.ofx_nome = true;
    assert_eq!(
        gerado(&b),
        ("1712".into(), "PIX EMITIDO FAV.: TECMOBIL".into())
    );
}

// ---------------------------------------------------------------- ProFrotas

/// Período, abastecimento, posto, total, id, postergado, observação e lavagem.
fn planilha_profrotas(linhas: &[[&str; 8]]) -> Vec<Vec<Celula>> {
    let cab: &[&str] = &[
        "Período",
        "Data Transação",
        "Data Abastecimento",
        "Nome do Posto ",
        "Placa",
        "Arla 32 - Granel - Quantidade",
        "Vlr Unitário do Serviço (R$)",
        "Vlr Total do Serviço (R$)",
        "Lavagem - Quantidade",
        "Vlr Unitário do Serviço (R$)",
        "Vlr Total do Serviço (R$)",
        "Vlr Total da Transação (R$)",
        "ID da transação",
        "Postergado",
        "Observações",
    ];
    let mut v = linhas_de(&[cab]);
    for [per, data, posto, total, id, post, obs, lavagem] in linhas {
        let l: &[&str] = &[
            per, data, data, posto, "AAA0A00", "10,0000", "3,000", "30,00", "1", "-", lavagem,
            total, id, post, obs,
        ];
        v.extend(linhas_de(&[l]));
    }
    // o modelo do ProFrotas deixa linhas vazias no fim
    v.push(vec![Celula::Vazia; 15]);
    v
}

fn banco_profrotas() -> Banco {
    let mut b = banco(false);
    b.id = "profrotas".into();
    b.banco = "PROFROTAS".into();
    b.nome_txt = "PROFROTAS".into();
    b.sistema = "PROFROTAS".into();
    b.profrotas = true;
    b.sem_extrato = true;
    b
}

const VOLTOU: &str = "Abastecimento original do período 22-31 AGO. ";

#[test]
fn profrotas_so_o_que_foi_cobrado_e_com_a_data_no_mes() {
    use super::profrotas::{juntar, ler};
    let ler = |c: &[Vec<Celula>]| ler("x.xlsx", c).unwrap().unwrap();
    let ago = ler(&planilha_profrotas(&[
        [
            "22-31 AGO",
            "31/08/2026",
            "Posto Um Ltda",
            "100,10",
            "1",
            "Sim",
            " ",
            "-",
        ],
        [
            "22-31 AGO",
            "28/08/2026",
            "Posto Dois Ltda",
            "50,00",
            "2",
            "Sim",
            " ",
            "-",
        ],
        [
            "22-31 AGO",
            "27/08/2026",
            "Posto Dois Ltda",
            "70,00",
            "3",
            "Não",
            "-",
            "-",
        ],
    ]));
    let s1 = ler(&planilha_profrotas(&[
        [
            "22-31 AGO",
            "31/08/2026",
            "Posto Um Ltda",
            "100,10",
            "1",
            "Não",
            VOLTOU,
            "-",
        ],
        [
            "01-07 SET",
            "07/09/2026",
            "Posto Três Ltda",
            "1.200,00",
            "4",
            "Sim",
            " ",
            "-",
        ],
    ]));
    let s2 = ler(&planilha_profrotas(&[
        [
            "01-07 SET",
            "07/09/2026",
            "Posto Três Ltda",
            "1.200,00",
            "4",
            "Não",
            "Abastecimento original do período 01-07 SET. ",
            "-",
        ],
        [
            "08-14 SET",
            "10/09/2026",
            "Posto Um Ltda",
            "300,00",
            "5",
            "Não",
            "-",
            "25,00",
        ],
        [
            "08-14 SET",
            "14/09/2026",
            "Posto Um Ltda",
            "80,00",
            "6",
            "Sim",
            " ",
            "-",
        ],
    ]));
    assert_eq!(s1.ciclo.nome, "01-07 SET");
    let b = banco_profrotas();
    let i = juntar(vec![s2.clone(), s1.clone(), s2], &[ago], &b).unwrap();
    assert_eq!((i.linhas.len(), i.debitos), (3, 1600.1));
    // o boleto de cada ciclo; a planilha em dobro conta uma vez
    assert!(i.avisos[0].starts_with("Ciclo 01-07 SET: 1 abastecimento(s), boleto de 100,10"));
    assert!(i.avisos[1].starts_with("Ciclo 08-14 SET: 2 abastecimento(s), boleto de 1.500,00 (2"));
    let tem = |t: &str| i.avisos.iter().filter(|a| a.contains(t)).count();
    assert_eq!(tem("Falta a planilha do ciclo"), 2);
    // o de agosto que não voltou, e o do último ciclo que fica para o próximo
    assert_eq!((tem("ainda não voltou"), tem("próxima cobrança")), (1, 1));
    assert_eq!(tem("POSTO DOIS LTDA de 28/08/2026"), 1);

    let mut c = cfg_sisplan();
    c.empresa = "Tecmobil".into();
    c.contas = vec![regra("COMBUSTIVEL PROFROTAS", "*", "345")];
    let r = processar(&c, &b, &i, None, &HashSet::new(), "09/2026");
    // com lavagem junto, a conta fica para a pessoa dizer
    assert_eq!(r.contagem().2, 1);
    let t = montar_txt(&c, &b, &r);
    assert_eq!(t.len(), 1);
    assert!(t[0].nome.ends_with(" - PROFROTAS - 202609.txt"));
    // o de agosto entra no primeiro dia do ciclo; o de setembro, na data dele
    assert!(t[0].linhas[0]
        .starts_with("01/09/2026;345;;11;;100,10;PGTO POSTO UM LTDA - PROFROTAS TECMOBIL;"));
    assert!(t[0].linhas[1].starts_with("07/09/2026;345;;11;;1200,00;PGTO POSTO TRES LTDA"));
}

#[test]
fn profrotas_recusa_o_que_nao_entende() {
    use super::profrotas::ler;
    let linha = [
        "01-07 SET",
        "02/09/2026",
        "Posto",
        "10,00",
        "1",
        "Não",
        "-",
        "-",
    ];
    let com = |i: usize, t: &'static str| {
        let mut l = linha;
        l[i] = t;
        ler("x.xlsx", &planilha_profrotas(&[l]))
    };
    assert!(com(0, "01-07 SET").unwrap().is_some());
    for (i, t) in [(0, "setembro"), (1, "-"), (3, "-"), (4, "-"), (5, "Talvez")] {
        assert!(com(i, t).is_err(), "{i} {t}");
    }
    assert_eq!(
        ler("x.xlsx", &linhas_de(&[&["Data", "Valor"]])).unwrap(),
        None
    );
    // só com o que voltou, o ciclo é o do nome do arquivo; dezembro cobrado em janeiro é do ano novo
    let volta = [
        "22-31 DEZ",
        "30/12/2026",
        "Posto",
        "10,00",
        "1",
        "Não",
        VOLTOU,
        "-",
    ];
    let c = planilha_profrotas(&[volta]);
    let p = ler("Frota - 01-07 JAN.xlsx", &c).unwrap().unwrap();
    assert_eq!(p.ciclo.inicio, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
    assert!(ler("Frota.xlsx", &c).is_err());
}

#[test]
fn profrotas_data_trocada_a_mao_entra_no_primeiro_dia_do_ciclo() {
    use super::profrotas::{juntar, ler};
    let mut c = planilha_profrotas(&[
        [
            "22-31 AGO",
            "26/08/2026",
            "Posto",
            "10,00",
            "1",
            "Não",
            VOLTOU,
            "-",
        ],
        [
            "22-30 SET",
            "27/09/2026",
            "Posto",
            "20,00",
            "2",
            "Não",
            "-",
            "-",
        ],
    ]);
    c[1][2] = Celula::Data(NaiveDate::from_ymd_opt(2026, 9, 26).unwrap());
    let p = ler("x.xlsx", &c).unwrap().unwrap();
    let i = juntar(vec![p], &[], &banco_profrotas()).unwrap();
    assert_eq!(i.linhas[0].data, NaiveDate::from_ymd_opt(2026, 9, 22));
    assert_eq!(i.linhas[1].data, NaiveDate::from_ymd_opt(2026, 9, 27));
}

#[test]
fn contas_cadastradas_por_lado_e_das_mais_novas() {
    let dir = std::env::temp_dir().join(format!("impext_lado_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arq = dir.join("importacao_extrato.json");
    let d = json!({"contas": [
        {"historico": "A ANTIGA", "nome": "", "conta": "1"},
        {"historico": "B ANTIGA", "nome": "", "conta": "2"},
        {"historico": "C", "nome": "", "conta": "3", "lado": "debito", "cadastrada": "2026-01-02T10:00:00"},
    ]});
    nucleo::json::gravar(&arq, &d).unwrap();
    gravar_conta(&arq, "Z", "", "9", Some(true)).unwrap();
    let ordem = || {
        let mut v = contas_da_empresa(&arq).unwrap();
        mais_novas_primeiro(&mut v);
        v
    };
    let nomes = |v: &[Regra]| v.iter().map(|r| r.historico.clone()).collect::<Vec<_>>();
    // a nova na frente e as sem data no fim, por nome
    assert_eq!(nomes(&ordem()), ["Z", "C", "A ANTIGA", "B ANTIGA"]);
    assert_eq!(lados(&ordem()[0], &[], &[]), (true, false));
    assert_eq!(lados(&ordem()[1], &[], &[]), (false, true));
    assert_eq!(lados(&ordem()[2], &[], &[]), (false, false));
    // corrigir a conta mantém o lado e sobe a linha
    std::thread::sleep(std::time::Duration::from_millis(1100));
    gravar_conta(&arq, "C", "", "33", None).unwrap();
    let v = ordem();
    assert_eq!(nomes(&v)[..2], ["C", "Z"]);
    assert_eq!((v[0].conta.as_str(), v[0].lado), ("33", Some(false)));
    // a antiga ganha o lado pela regra do extrato
    let ofx = [RegraOfx {
        textos: vec!["A".into()],
        chave: "A ANTIGA".into(),
        com_memo: true,
        entrada: Some(false),
    }];
    assert_eq!(lados(&v[2], &ofx, &[]), (false, true));
    std::fs::remove_dir_all(dir).ok();
}
