//! Balancete exportado em Excel pelo Domínio (.xls): leitura das linhas e preferência na pasta do mês.
use automacoes::balancete as b;
use automacoes::conciliacao::Celula::{self, Num, Texto, Vazia};
use automacoes::revisao_fiscal::localizar_balancete;

fn t(s: &str) -> Celula {
    Texto(s.into())
}

/// As primeiras linhas do balancete consolidado da C D F (08/2026), como o calamine lê o .xls.
fn linhas() -> Vec<Vec<Celula>> {
    let conta = |cod: f64, cl: &str, d: &str, ant: f64, deb: f64, cred: f64, at: f64| {
        vec![
            Num(cod),
            t(cl),
            Vazia,
            t(d),
            Vazia,
            Vazia,
            Vazia,
            Num(ant),
            Vazia,
            Num(deb),
            Vazia,
            Num(cred),
            Vazia,
            Num(at),
            Vazia,
        ]
    };
    vec![
        vec![
            t("Empresa:"),
            t("C & F EMPREENDIMENTOS ELETRICOS - MATRIZ"),
            Vazia,
            t("Folha:"),
            Num(1.0),
        ],
        vec![
            t("C.N.P.J.:"),
            t("03.111.666/0001-05"),
            Vazia,
            t("Número livro:"),
            Num(1.0),
        ],
        vec![t("Período:"), t("01/08/2026 - 31/08/2026")],
        vec![t("CONSOLIDADO (Empresas: 15,16,17,19)")],
        vec![],
        vec![t("BALANCETE")],
        vec![
            t("Código"),
            t("Classificação"),
            Vazia,
            t("Descrição da conta"),
            Vazia,
            Vazia,
            Vazia,
            t("Saldo Anterior"),
            Vazia,
            t("Débito"),
            Vazia,
            t("Crédito"),
            Vazia,
            t("Saldo Atual"),
            Vazia,
        ],
        conta(2.0, "2", "PASSIVO", -1000.0, 50.0, 80.0, -1030.0),
        conta(
            188.0,
            "2.1",
            "   PRÓ-LABORE A PAGAR",
            -2885.38,
            3242.0,
            3242.0,
            -2885.38,
        ),
        conta(
            30.0,
            "2.2",
            "   ICMS A RECUPERAR",
            95817.87,
            0.0,
            12000.51,
            83817.36,
        ),
        conta(5.0, "2.3", "   ZERADA", 0.0, 0.0, 0.0, 0.0),
        vec![
            t("Total"),
            Vazia,
            Vazia,
            Vazia,
            Vazia,
            Vazia,
            Vazia,
            Num(1.0),
        ],
    ]
}

#[test]
fn le_o_balancete_do_excel_do_dominio() {
    let bal = b::ler_balancete_planilha("BALANCETE.xls", &linhas());
    assert_eq!(
        bal.cab,
        vec![
            (
                "Empresa".into(),
                "C & F EMPREENDIMENTOS ELETRICOS - MATRIZ".into()
            ),
            ("C.N.P.J.".into(), "03.111.666/0001-05".into()),
            ("Período".into(), "01/08/2026 - 31/08/2026".into()),
            ("Consolidado".into(), "15,16,17,19".into()),
        ]
    );
    assert_eq!(b::competencia(&bal), Some((8, 2026)));
    assert_eq!(bal.contas.len(), 4);
    let c = &bal.contas[1];
    assert_eq!(c.codigo, "188");
    assert_eq!(c.classificacao, "2.1");
    assert_eq!(c.descricao, "PRÓ-LABORE A PAGAR");
    assert_eq!(c.saldo_anterior, (2885.38, "C".to_string()));
    assert_eq!((c.debito, c.credito), (3242.0, 3242.0));
    assert!(c.analitica);
    assert!(!bal.contas[0].analitica);
    assert_eq!(bal.contas[2].saldo_atual, (83817.36, "D".to_string()));
    assert_eq!(bal.contas[3].saldo_atual, (0.0, String::new()));
    assert_eq!(
        b::avaliar_cruzamento("[30].credito", &bal.contas).ok(),
        Some(12000.51)
    );
}

#[test]
fn planilha_pela_extensao() {
    assert!(b::eh_planilha(r"C:\x\BALANCETE 08-2026.XLS"));
    assert!(b::eh_planilha("bal.xlsx"));
    assert!(!b::eh_planilha("bal.pdf"));
}

#[test]
fn excel_na_pasta_do_mes_vem_antes_do_pdf() {
    let raiz = std::env::temp_dir().join(format!("bal_excel_{}", std::process::id()));
    let mes = raiz.join("2026/08-2026");
    std::fs::create_dir_all(&mes).unwrap();
    let nomes = vec!["BALANCETE".to_string()];
    let pasta = raiz.display().to_string();

    std::fs::write(mes.join("BALANCETE 08-2026.pdf"), b"").unwrap();
    let (arq, aviso) = localizar_balancete(&pasta, "08/2026", &nomes).unwrap();
    assert!(arq.ends_with("BALANCETE 08-2026.pdf"), "{arq}");
    assert!(aviso.is_none());

    std::fs::write(mes.join("Balancete CEF.xls"), b"").unwrap();
    let (arq, aviso) = localizar_balancete(&pasta, "08/2026", &nomes).unwrap();
    assert!(arq.ends_with("Balancete CEF.xls"), "{arq}");
    assert!(
        aviso.is_none(),
        "PDF junto do Excel não é 'mais de um balancete'"
    );

    std::fs::remove_dir_all(&raiz).ok();
    let e = localizar_balancete(&pasta, "08/2026", &nomes).unwrap_err();
    assert!(e.0.starts_with("Pasta do mês não encontrada"), "{e}");
}
