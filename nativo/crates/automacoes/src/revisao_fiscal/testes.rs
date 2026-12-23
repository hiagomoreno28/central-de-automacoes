use super::*;
use crate::balancete::ler_balancete_texto;
use std::collections::HashMap;

fn linha(deb: &str, cred: &str, valor: &str) -> Vec<String> {
    ["31/08/2026", deb, "", cred, "", valor, "HIST", "202"]
        .iter()
        .map(|x| x.to_string())
        .collect()
}

fn bal(linhas: &[&str]) -> Balancete {
    let mut t = String::from("Empresa: TESTE LTDA\nPeríodo: 01/08/2026 - 31/08/2026\n");
    for l in linhas {
        t.push_str(l);
        t.push('\n');
    }
    ler_balancete_texto("bal.pdf", &t)
}

fn achar<'a>(aps: &'a [Apontamento], conta: &str) -> Vec<&'a Apontamento> {
    aps.iter().filter(|a| a.conta.starts_with(conta)).collect()
}

#[test]
fn soma_os_txt_por_conta() {
    let f = Fiscal {
        origem: ICMS,
        arquivos: vec![],
        avisos: vec![],
        linhas: vec![
            linha("119", "2260", "6000,00"),
            linha("80", "119", "6000,00"),
            linha("2240", "80", "10000,00"),
            linha("119", "2260", "0,10"),
        ],
    };
    let e = esperado(&[f]);
    let por: HashMap<&str, (f64, f64)> = e
        .iter()
        .map(|x| (x.conta.as_str(), (x.debito, x.credito)))
        .collect();
    assert_eq!(e[0].conta, "119");
    assert_eq!(por["119"], (6000.1, 6000.0));
    assert_eq!(por["2260"], (0.0, 6000.1));
    assert_eq!(por["80"], (6000.0, 10000.0));
    assert_eq!(por["2240"], (10000.0, 0.0));
}

#[test]
fn movimento_confere_falta_dobro_e_a_mais() {
    let esperados = vec![
        Esperado {
            conta: "2240".into(),
            debito: 10000.0,
            credito: 0.0,
            origens: vec![ICMS],
        },
        Esperado {
            conta: "2260".into(),
            debito: 0.0,
            credito: 6000.0,
            origens: vec![ICMS],
        },
        Esperado {
            conta: "80".into(),
            debito: 6000.0,
            credito: 10000.0,
            origens: vec![ICMS],
        },
        Esperado {
            conta: "2241".into(),
            debito: 1650.0,
            credito: 0.0,
            origens: vec![CONTRIBUICOES],
        },
        Esperado {
            conta: "115".into(),
            debito: 1000.0,
            credito: 0.0,
            origens: vec![CONTRIBUICOES],
        },
        Esperado {
            conta: "2242".into(),
            debito: 7600.0,
            credito: 0.0,
            origens: vec![CONTRIBUICOES],
        },
    ];
    let b = bal(&[
        "2240  3.1.1.02.00003  ICMS S/ VENDAS  0,00  10.000,00  0,00  10.000,00D",
        "2260  4.1.1.02.00003  ICMS S/ COMPRAS  0,00  0,00  12.000,00  12.000,00C",
        "80  2.1.4.01.00003  ICMS A RECOLHER  3.500,00C  9.500,00  10.000,00  4.000,00C",
        "115  1.1.3.01.00001  PIS A RECUPERAR  0,00  900,00  0,00  900,00D",
        "2242  3.1.1.02.00001  COFINS S/ VENDAS  0,00  7.700,00  0,00  7.700,00D",
    ]);
    let aps = conferir_movimento(&esperados, &b, "08/2026", 0.01);
    let a = achar(&aps, "2240");
    assert_eq!((a.len(), a[0].sev), (1, INFO));
    let a = achar(&aps, "2260");
    assert_eq!(a[0].sev, ERRO);
    assert!(a[0].problema.contains("o dobro"), "{}", a[0].problema);
    assert!(a[0].sugestao.contains("duas vezes"));
    let a = achar(&aps, "80 ");
    assert_eq!(a.len(), 2);
    assert_eq!(a[0].sev, INFO, "débito a mais no passivo = pagamento");
    assert!(
        a[0].problema.contains("3.500,00 a mais"),
        "{}",
        a[0].problema
    );
    assert_eq!(a[1].sev, INFO);
    let a = achar(&aps, "2241");
    assert_eq!(a[0].sev, ERRO);
    assert!(a[0].problema.contains("nada lançado (a conta nem aparece"));
    assert!(a[0]
        .sugestao
        .contains("EFD Contribuições de 08/2026 não importado"));
    let a = achar(&aps, "115");
    assert_eq!(a[0].sev, ERRO);
    assert!(a[0].problema.contains("faltam 100,00"), "{}", a[0].problema);
    assert_eq!(a[0].valor, Some(-100.0));
    let a = achar(&aps, "2242");
    assert_eq!(a[0].sev, ATENCAO, "a mais numa conta de resultado");
}

fn liq(papel: &str, conta: Option<&str>) -> Liquidacao {
    Liquidacao {
        papel: papel.into(),
        nome: papel.to_uppercase(),
        conta: conta.map(String::from),
    }
}

#[test]
fn pagamento_do_mes_anterior() {
    let b = bal(&[
        // pago (3.500 de pagamento + 6.000 da compensação da apuração)
        "80  2.1.4.01.00003  ICMS A RECOLHER  3.500,00C  9.500,00  10.000,00  4.000,00C",
        // sem pagamento: só a compensação; o saldo só cresce
        "81  2.1.4.01.00002  PIS A RECOLHER  500,00C  1.000,00  1.650,00  1.150,00C",
        // pago em parte
        "1772  2.1.4.01.00001  COFINS A RECOLHER  3.000,00C  1.000,00  3.000,00  5.000,00C",
        // pago em duplicidade
        "90  2.1.4.01.00009  INSS A RECOLHER  1.000,00C  2.000,00  0,00  1.000,00D",
        // primeiro mês com saldo
        "91  2.1.4.01.00010  FGTS A PAGAR  0,00  0,00  800,00  800,00C",
    ]);
    let esperados = vec![
        Esperado {
            conta: "80".into(),
            debito: 6000.0,
            credito: 10000.0,
            origens: vec![ICMS],
        },
        Esperado {
            conta: "81".into(),
            debito: 1000.0,
            credito: 1650.0,
            origens: vec![CONTRIBUICOES],
        },
    ];
    let regras = vec![
        liq("icms_recolher", Some("2.1.4.01.00003")),
        liq("pis_recolher", Some("81")),
        liq("cofins_recolher", Some("COFINS A RECOLHER")),
        liq("inss_recolher", Some("90")),
        liq("fgts_pagar", Some("91")),
        liq("ipi_recolher", None),
        liq("irrf_recolher", Some("999")),
    ];
    let aps = conferir_liquidacao(&regras, &b, &esperados, "08/2026", 0.01);
    let a = achar(&aps, "80 ");
    assert_eq!((a.len(), a[0].sev), (1, INFO));
    assert!(a[0].problema.contains("saldo de 07/2026 pago em 08/2026"));
    let a = achar(&aps, "81 ");
    assert_eq!(a[0].sev, ATENCAO);
    assert!(
        a[0].problema.contains("sem pagamento em 08/2026"),
        "{}",
        a[0].problema
    );
    assert!(a[0].problema.contains("só cresce (500,00 → 1.150,00)"));
    let a = achar(&aps, "1772");
    assert_eq!(a[0].sev, ATENCAO);
    assert!(
        a[0].problema.contains("pago 1.000,00 de 3.000,00"),
        "{}",
        a[0].problema
    );
    assert_eq!(a[0].valor, Some(2000.0));
    let a = achar(&aps, "90 ");
    assert_eq!(a.len(), 2);
    assert_eq!(a[0].sev, ATENCAO);
    assert!(a[0].problema.contains("saldo devedor de 1.000,00"));
    assert_eq!(a[1].sev, INFO, "o saldo anterior foi pago (e mais)");
    let a = achar(&aps, "91 ");
    assert_eq!(a[0].sev, INFO);
    assert!(a[0].problema.contains("800,00 a recolher"));
    let a = achar(&aps, "IPI_RECOLHER");
    assert!(a[0].problema.contains("Não configurado ({ipi_recolher}"));
    let a = achar(&aps, "IRRF_RECOLHER (999)");
    assert!(a[0].problema.contains("não aparece no balancete"));
}

#[test]
fn regras_com_as_contas_e_o_quando() {
    let r: Value = serde_json::from_str(include_str!(
        "../../../../../cadastro/geral/revisao_fiscal.json"
    ))
    .unwrap();
    let contas: Map<String, Value> = serde_json::from_value(json!({
        "icms_recolher": {"codigo": "80", "classificacao": "2.1.4.01.00003"},
        "pis_recolher": "81",
    }))
    .unwrap();
    let g = regras_de(&r, &contas, None);
    assert_eq!(g.tolerancia, 0.01);
    assert_eq!(g.nomes_balancete, vec!["BALANCETE"]);
    let papeis: Vec<(&str, Option<&str>)> = g
        .liquidacao
        .iter()
        .map(|l| (l.papel.as_str(), l.conta.as_deref()))
        .collect();
    assert_eq!(
        papeis,
        vec![
            ("icms_recolher", Some("2.1.4.01.00003")),
            ("ipi_recolher", None),
            ("pis_recolher", Some("81")),
            ("cofins_recolher", None),
            ("inss_recolher", None),
            ("fgts_pagar", None),
        ]
    );
}

// ---------------------------------------------------------------- a revisão inteira, com o cadastro

const CNPJ: &str = "12.345.678/0001-90";

fn texto_icms() -> String {
    format!(
        "REGISTROS FISCAIS DA APURAÇÃO DO ICMS - OPERAÇÕES PRÓPRIAS\n\
         CONTRIBUINTE: TESTE LTDA\nCNPJ: {CNPJ}\nINSCRIÇÃO ESTADUAL: 123\n\
         PERÍODO DE APURAÇÃO: 01/08/2026 a 31/08/2026\n\
         VALOR TOTAL DOS DÉBITOS POR SAÍDAS E PRESTAÇÕES COM DÉBITO DO IMPOSTO 10.000,00\n\
         VALOR TOTAL DOS AJUSTES A DÉBITO (DECORRENTES DO DOCUMENTO FISCAL) 0,00\n\
         VALOR TOTAL DOS AJUSTES A DÉBITO DO IMPOSTO 0,00\n\
         VALOR TOTAL DOS ESTORNOS DE CRÉDITOS 0,00\n\
         VALOR TOTAL DOS CRÉDITOS POR ENTRADAS E AQUISIÇÕES COM CRÉDITO DO IMPOSTO 6.000,00\n\
         VALOR TOTAL DOS AJUSTES A CRÉDITO (DECORRENTES DO DOCUMENTO FISCAL) 0,00\n\
         VALOR TOTAL DOS AJUSTES A CRÉDITO DO IMPOSTO 0,00\n\
         VALOR TOTAL DOS ESTORNOS DE DÉBITOS 0,00\n\
         VALOR TOTAL DO SALDO CREDOR DO PERÍODO ANTERIOR 0,00\n\
         VALOR DO SALDO DEVEDOR 4.000,00\n\
         VALOR TOTAL DAS DEDUÇÕES 0,00\n\
         VALOR TOTAL DO ICMS A RECOLHER 4.000,00\n\
         VALOR TOTAL DO SALDO CREDOR A TRANSPORTAR PARA O PERÍODO SEGUINTE 0,00\n\
         VALORES RECOLHIDOS OU A RECOLHER, EXTRA-APURAÇÃO 0,00\n"
    )
}

fn texto_recibo() -> String {
    format!(
        "RECIBO DE ENTREGA DE ESCRITURAÇÃO FISCAL DIGITAL - CONTRIBUIÇÕES\n\
         CONTRIBUINTE: TESTE LTDA\nCNPJ: {CNPJ}\nTIPO: ORIGINAL\n\
         PERÍODO DE APURAÇÃO: 01/08/2026 a 31/08/2026\n\
         REGIME NÃO-CUMULATIVO PIS/PASEP COFINS\n\
         CRÉDITO DISPONÍVEL R$ 1.000,00 R$ 4.600,00\n\
         CONTRIBUIÇÃO APURADA R$ 1.650,00 R$ 7.600,00\n\
         CRÉDITOS DESCONTADOS R$ 1.000,00 R$ 4.600,00\n\
         RETENÇÕES E OUTRAS DEDUÇÕES R$ 0,00 R$ 0,00\n\
         CONTRIBUIÇÃO A RECOLHER R$ 650,00 R$ 3.000,00\n\
         SALDO DE CRÉDITOS PARA PERÍODOS FUTUROS R$ 0,00 R$ 0,00\n"
    )
}

const TEXTO_BALANCETE: &str = "Empresa: TESTE LTDA\nPeríodo: 01/08/2026 - 31/08/2026\n\
    80  2.1.4.01.00003  ICMS A RECOLHER  3.500,00C  9.500,00  10.000,00  4.000,00C\n\
    81  2.1.4.01.00002  PIS A RECOLHER  500,00C  1.000,00  1.650,00  1.150,00C\n\
    115  1.1.3.01.00001  PIS A RECUPERAR  0,00  1.000,00  1.000,00  0,00\n\
    116  1.1.3.01.00002  COFINS A RECUPERAR  0,00  4.600,00  4.600,00  0,00\n\
    119  1.1.3.01.00003  ICMS A RECUPERAR  0,00  6.000,00  6.000,00  0,00\n\
    1772  2.1.4.01.00001  COFINS A RECOLHER  2.000,00C  6.600,00  7.600,00  3.000,00C\n\
    2240  3.1.1.02.00003  ICMS S/ VENDAS  0,00  10.000,00  0,00  10.000,00D\n\
    2241  3.1.1.02.00004  PIS S/ VENDAS  0,00  1.650,00  0,00  1.650,00D\n\
    2242  3.1.1.02.00001  COFINS S/ VENDAS  0,00  7.600,00  0,00  7.600,00D\n\
    2260  4.1.1.02.00003  ICMS S/ COMPRAS  0,00  0,00  12.000,00  12.000,00C\n\
    3193  4.1.1.02.00005  PIS S/ COMPRAS  0,00  0,00  1.000,00  1.000,00C\n\
    3194  4.1.1.02.00006  COFINS S/ COMPRAS  0,00  0,00  4.600,00  4.600,00C\n";

/// Uma raiz de mentira: cadastro/geral (o do repo) e uma empresa com as duas EFDs e a revisão.
fn raiz_de_teste(nome: &str) -> PathBuf {
    let raiz = std::env::temp_dir().join(format!("revfiscal_{nome}_{}", std::process::id()));
    std::fs::remove_dir_all(&raiz).ok();
    let geral_repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../cadastro/geral");
    let geral = raiz.join("cadastro/geral");
    std::fs::create_dir_all(&geral).unwrap();
    for arq in [
        "efd_icms.json",
        "efd_contribuicoes.json",
        "revisao_fiscal.json",
        "papeis.json",
    ] {
        std::fs::copy(geral_repo.join(arq), geral.join(arq)).unwrap();
    }
    let pasta = raiz.join("clientes/TESTE");
    let mes = pasta.join("2026/08-2026");
    std::fs::create_dir_all(&mes).unwrap();
    for arq in [
        "EFD ICMS.pdf",
        "RECIBO EFD CONTRIBUICOES.pdf",
        "BALANCETE 08-2026.pdf",
    ] {
        std::fs::write(mes.join(arq), b"%PDF").unwrap();
    }
    let emp = raiz.join("cadastro/empresas/teste");
    std::fs::create_dir_all(&emp).unwrap();
    let empresa = json!({
        "id": "teste",
        "nome": "Teste",
        "pasta": pasta.display().to_string(),
        "codigo_dominio": "1",
        "estabelecimentos": [{"id": "matriz", "nome": "MATRIZ", "cnpj": CNPJ, "filial": "1", "matriz": true}],
        "automacoes": ["efd_icms", "efd_contribuicoes", "revisao_fiscal"]
    });
    let c = |codigo: &str, clas: &str| json!({"codigo": codigo, "classificacao": clas});
    let contas = json!({
        "icms_recuperar": c("119", "1.1.3.01.00003"),
        "icms_sobre_compras": c("2260", "4.1.1.02.00003"),
        "icms_sobre_vendas": c("2240", "3.1.1.02.00003"),
        "icms_recolher": c("80", "2.1.4.01.00003"),
        "pis_recuperar": "115",
        "pis_sobre_compras": "3193",
        "pis_sobre_vendas": "2241",
        "pis_recolher": c("81", "2.1.4.01.00002"),
        "cofins_recuperar": "116",
        "cofins_sobre_compras": "3194",
        "cofins_sobre_vendas": "2242",
        "cofins_recolher": c("1772", "2.1.4.01.00001"),
    });
    nucleo::json::gravar(&emp.join("empresa.json"), &empresa).unwrap();
    nucleo::json::gravar(&emp.join("contas.json"), &contas).unwrap();
    raiz
}

fn ler_icms(arq: &str) -> Result<String, efd_icms::Erro> {
    assert!(arq.ends_with("EFD ICMS.pdf"), "{arq}");
    Ok(texto_icms())
}

fn ler_recibo(arq: &str) -> Result<efd_contribuicoes::Recibo, efd_contribuicoes::Erro> {
    efd_contribuicoes::ler_recibo_texto(&texto_recibo(), &caminho::nome(arq))
}

fn ler_bal(arq: &str) -> Result<Balancete, String> {
    assert!(arq.contains("BALANCETE"), "{arq}");
    Ok(ler_balancete_texto(arq, TEXTO_BALANCETE))
}

#[test]
fn revisao_inteira_com_o_cadastro() {
    let raiz = raiz_de_teste("inteira");
    let base = raiz.join("Revisão/Fiscal");
    std::fs::create_dir_all(&base).unwrap();
    let (cad, emp) = empresa_do_cadastro(&base, "Teste").unwrap();
    let ler = Leitores {
        icms: &ler_icms,
        recibo: &ler_recibo,
        balancete: &ler_bal,
    };
    let r = revisar(&cad, &emp, "08/2026", None, &ler).unwrap();
    assert!(r.balancete.caminho.ends_with("BALANCETE 08-2026.pdf"));
    assert_eq!(r.fiscais.len(), 2);
    let erros: Vec<String> = r
        .apontamentos
        .iter()
        .filter(|a| a.sev == ERRO)
        .map(|a| format!("{} | {}", a.conta, a.problema))
        .collect();
    assert_eq!(erros.len(), 1, "{erros:#?}");
    assert!(erros[0].starts_with(
        "2260 ICMS S/ COMPRAS | Crédito no balancete 12.000,00 x EFD ICMS 6.000,00: o dobro"
    ));
    let atencao: Vec<String> = r
        .apontamentos
        .iter()
        .filter(|a| a.sev == ATENCAO)
        .map(|a| format!("{} | {}", a.conta, a.problema))
        .collect();
    assert_eq!(atencao.len(), 1, "{atencao:#?}");
    assert!(atencao[0].starts_with(
        "81 PIS A RECOLHER | PIS a recolher: saldo de 07/2026 (500,00) sem pagamento"
    ));
    // COFINS: saldo anterior 2.000 pago (6.600 de débitos − 4.600 da compensação)
    assert!(r.apontamentos.iter().any(|a| a.conta.starts_with("1772")
        && a.problema == "COFINS a recolher: saldo de 07/2026 pago em 08/2026"));
    assert!(r
        .apontamentos
        .iter()
        .any(|a| a.conta == "INSS a recolher" && a.problema.starts_with("Não configurado")));

    // histórico (o "feito" da Home) e CSV
    let arq = base.join(HISTORICO);
    let mut hist = json!({});
    gravar_historico(&mut hist, &arq, "Teste", "08/2026", &r, "05/12/2026 15:00").unwrap();
    let lido: Value = serde_json::from_str(&std::fs::read_to_string(&arq).unwrap()).unwrap();
    assert_eq!(lido["Teste"]["08/2026"]["erros"], json!(1));
    assert_eq!(
        linhas_historico(&lido, "Teste"),
        vec![[
            "08/2026".to_string(),
            "1".into(),
            "1".into(),
            "05/12/2026 15:00".into()
        ]]
    );
    let csv = linhas_csv(&r);
    assert_eq!(
        csv[csv
            .iter()
            .position(|l| l.first().map(String::as_str) == Some("Gravidade"))
            .unwrap()
            + 1][0],
        ERRO
    );
    std::fs::remove_dir_all(&raiz).ok();
}

#[test]
fn sem_pdf_da_efd_a_revisao_continua() {
    let raiz = raiz_de_teste("sem_pdf");
    let mes = raiz.join("clientes/TESTE/2026/08-2026");
    std::fs::remove_file(mes.join("EFD ICMS.pdf")).unwrap();
    let (cad, emp) = empresa_do_cadastro(&raiz.join("Revisão/Fiscal"), "teste").unwrap();
    let ler = Leitores {
        icms: &ler_icms,
        recibo: &ler_recibo,
        balancete: &ler_bal,
    };
    let r = revisar(&cad, &emp, "08/2026", None, &ler).unwrap();
    assert_eq!(r.fiscais.len(), 1);
    assert!(r.apontamentos.iter().any(|a| a.sev == ATENCAO
        && a.grupo == ICMS
        && a.problema
            .starts_with("EFD ICMS não conferida: Nenhum PDF de apuração")));
    // sem o TXT do ICMS esperado, o débito da compensação conta como pagamento: 9.500 ≥ 3.500
    assert!(!r
        .apontamentos
        .iter()
        .any(|a| a.sev == ERRO && a.grupo == ICMS));

    // balancete de outro mês
    let r = revisar(
        &cad,
        &emp,
        "07/2026",
        Some(&mes.join("BALANCETE 08-2026.pdf").display().to_string()),
        &ler,
    );
    let r = r.unwrap();
    assert!(r
        .apontamentos
        .iter()
        .any(|a| a.sev == ERRO && a.problema == "O balancete é de 08/2026, não de 07/2026"));
    std::fs::remove_dir_all(&raiz).ok();
}

#[test]
fn balancete_que_falta_e_competencia_invalida() {
    let raiz = raiz_de_teste("falta");
    let mes = raiz.join("clientes/TESTE/2026/08-2026");
    std::fs::remove_file(mes.join("BALANCETE 08-2026.pdf")).unwrap();
    let (cad, emp) = empresa_do_cadastro(&raiz.join("Revisão/Fiscal"), "Teste").unwrap();
    let ler = Leitores {
        icms: &ler_icms,
        recibo: &ler_recibo,
        balancete: &ler_bal,
    };
    let e = revisar(&cad, &emp, "08/2026", None, &ler).unwrap_err();
    assert!(e.0.starts_with("Nenhum balancete (PDF ou Excel) em"), "{e}");
    let e = revisar(&cad, &emp, "13/2026", None, &ler).unwrap_err();
    assert!(e.0.starts_with("Competência inválida"));
    let Err(e) = empresa_do_cadastro(&raiz.join("Revisão/Fiscal"), "Outra") else {
        panic!("achou a empresa Outra");
    };
    assert!(e.contains("não está no cadastro"));
    std::fs::remove_dir_all(&raiz).ok();
}
