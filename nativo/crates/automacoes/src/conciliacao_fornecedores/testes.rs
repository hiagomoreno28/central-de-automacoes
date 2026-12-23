//! Testes da regra (só existe em Rust): razões montados na mão, um caso por apontamento.

use super::*;
use crate::conciliacao::{Conta, Mov};

fn d(t: &str) -> NaiveDate {
    NaiveDate::parse_from_str(t, "%d/%m/%Y").unwrap()
}

fn mov(data: &str, valor: f64, hist: &str, cpart: &str) -> Mov {
    Mov {
        data: d(data),
        valor,
        historico: hist.into(),
        doc: String::new(),
        saldo: None,
        cpart: cpart.into(),
    }
}

fn conta(nome: &str, saldo_anterior: f64, movs: Vec<Mov>) -> Conta {
    Conta {
        nome: nome.into(),
        saldo_anterior,
        movs,
    }
}

fn razao(contas: Vec<Conta>) -> Razao {
    Razao {
        info: Vec::new(),
        contas,
    }
}

fn cfg() -> Config {
    Config {
        papeis: Papeis {
            adiantamento: vec!["527".into()],
            juros: vec!["372".into()],
            sem_nf: vec!["6".into(), "12171".into()],
            ignorar: Vec::new(),
        },
        ..Config::default()
    }
}

fn tipos(r: &Resultado) -> Vec<(Nivel, Tipo, String)> {
    r.apontamentos
        .iter()
        .map(|a| (a.nivel, a.tipo, a.contas.clone()))
        .collect()
}

/// Em cada grupo, saldo = dívidas em aberto − baixas em aberto (o casamento nunca cria nem some com dinheiro).
fn confere_saldos(r: &Resultado) {
    for g in &r.grupos {
        let abertos: i64 = g
            .itens
            .iter()
            .map(|i| if i.divida { i.aberto } else { -i.aberto })
            .sum();
        assert_eq!(abertos, g.saldo(), "{}", g.nome);
        assert!(g
            .itens
            .iter()
            .all(|i| i.aberto >= 0 && i.aberto <= i.total()));
    }
}

#[test]
fn textos_do_razao() {
    assert_eq!(nf("PAGTO FULANO LTDA NF 001234"), "1234");
    assert_eq!(nf("VLR REF NF. 55 DE FULANO"), "55");
    assert_eq!(nf("COMPRA CONF. NOTA FISCAL Nº 77"), "77");
    assert_eq!(nf("N.F. 9 - MATERIAL"), "9");
    assert_eq!(nf("NFE 321"), "321");
    assert_eq!(nf("PAGTO ALUGUEL"), "");
    assert_eq!(codigo("527 - ADIANTAMENTO A FORNECEDORES"), "527");
    assert_eq!(codigo("FORNECEDOR SEM CODIGO"), "");
    assert_eq!(
        descricao("1234 - 2.1.1.01.0003 - MADEIRAS SUL LTDA"),
        "MADEIRAS SUL LTDA"
    );
    assert_eq!(chave_nome("Madeiras Sul Ltda - ME"), "madeiras sul");
    assert_eq!(chave_nome("MADEIRAS SUL"), "madeiras sul");
    assert_eq!(chave_nome("Comércio S/A"), "comercio");
    assert!(mesma_conta("0527", "527"));
    assert!(!mesma_conta("", ""));
    assert!(casa_padrao(
        "Razão Fornecedores 10-2026.xls",
        "*RAZ*FORNEC*.xls*"
    ));
    assert!(!casa_padrao("Razao Bancos.xls", "*RAZ*FORNEC*.xls*"));
    assert_eq!(ler_lista("6, 12171 ;  99"), vec!["6", "12171", "99"]);
    assert_eq!(fim_da_competencia("02/2028"), Some(d("29/02/2028")));
    assert_eq!(fim_da_competencia("13/2026"), None);
}

#[test]
fn tudo_casado_sem_apontamento() {
    let r = razao(vec![conta(
        "1001 - MADEIRAS SUL LTDA",
        -500.0,
        vec![
            mov(
                "02/10/2026",
                -1200.0,
                "COMPRA CONF NF 10 MADEIRAS SUL",
                "11",
            ),
            mov("05/10/2026", 500.0, "PAGTO MADEIRAS SUL", "11"),
            mov("08/10/2026", -300.0, "COMPRA CONF NF 11", "11"),
            mov("09/10/2026", -450.0, "COMPRA CONF NF 12", "11"),
            mov("20/10/2026", 1200.0, "PAGTO MADEIRAS SUL NF 10", "11"),
            // um pagamento das NFs 11 e 12 juntas
            mov("30/10/2026", 750.0, "PAGTO MADEIRAS SUL", "11"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(tipos(&res), vec![]);
    assert_eq!(
        resumo(&res),
        "Tudo certo: 1 fornecedor(es) sem apontamento."
    );
    let it = &res.grupos[0].itens;
    assert_eq!(it[0].tipo, TipoItem::SaldoAnterior);
    assert_eq!(it[0].casado, Casado::PeloValor);
    assert_eq!(it[1].casado, Casado::PelaNota); // NF 10
    assert!(it
        .iter()
        .filter(|i| i.nf == "11" || i.nf == "12")
        .all(|i| i.casado == Casado::PelaSoma));
    assert_eq!(res.contas[0].saldo_final, 0.0);
    confere_saldos(&res);
}

#[test]
fn nf_paga_duas_vezes() {
    let r = razao(vec![conta(
        "1002 - FERRAGENS ABC",
        0.0,
        vec![
            mov("01/10/2026", -2000.0, "COMPRA NF 500 FERRAGENS ABC", ""),
            mov("10/10/2026", 2000.0, "PAGTO FERRAGENS ABC NF 500", "11"),
            mov("12/10/2026", 2000.0, "PAGTO FERRAGENS ABC NF 500", "15"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(
        tipos(&res),
        vec![
            (Nivel::Erro, Tipo::Duplicidade, "1002".into()),
            (Nivel::Atencao, Tipo::SaldoDevedor, "1002".into())
        ]
    );
    assert_eq!(res.apontamentos[0].valor, 2000.0);
    assert!(res.apontamentos[1]
        .sugestao
        .contains("D 527 / C 1002 2.000,00"));
    confere_saldos(&res);
}

#[test]
fn mesmo_valor_pago_duas_vezes_sem_nf() {
    let r = razao(vec![conta(
        "1003 - TRANSPORTES RAPIDO",
        0.0,
        vec![
            mov("01/10/2026", -830.0, "FRETE CONF CTE", ""),
            mov("15/10/2026", 830.0, "PAGTO TRANSPORTES RAPIDO", "11"),
            mov("16/10/2026", 830.0, "PAGTO TRANSPORTES RAPIDO", "11"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(
        tipos(&res),
        vec![
            (Nivel::Atencao, Tipo::Duplicidade, "1003".into()),
            (Nivel::Atencao, Tipo::SaldoDevedor, "1003".into())
        ]
    );
}

#[test]
fn mesmo_valor_todo_mes_nao_e_duplicidade() {
    let r = razao(vec![conta(
        "1004 - IMOBILIARIA CENTRO",
        0.0,
        vec![
            mov("01/08/2026", -3000.0, "ALUGUEL 08/2026", ""),
            mov("05/08/2026", 3000.0, "PAGTO ALUGUEL", "11"),
            mov("01/09/2026", -3000.0, "ALUGUEL 09/2026", ""),
            mov("05/09/2026", 3000.0, "PAGTO ALUGUEL", "11"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "09/2026").unwrap();
    assert_eq!(tipos(&res), vec![]);
}

#[test]
fn nota_antiga_e_saldo_anterior() {
    let r = razao(vec![conta(
        "1005 - QUIMICA NORTE",
        -1000.0,
        vec![
            mov("10/06/2026", -450.0, "COMPRA NF 77", ""),
            mov("10/10/2026", -100.0, "COMPRA NF 90", ""),
            mov("15/10/2026", 100.0, "PAGTO NF 90", "11"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(
        tipos(&res),
        vec![
            (Nivel::Atencao, Tipo::NotaAntiga, "1005".into()),
            (Nivel::Atencao, Tipo::NotaAntiga, "1005".into())
        ]
    );
    assert!(res.apontamentos[0]
        .texto
        .starts_with("Saldo anterior de R$ 1.000,00"));
    assert!(res.apontamentos[1]
        .texto
        .starts_with("NF 77 de 10/06/2026 em aberto há 143 dias"));
    assert_eq!(em_aberto(&res).len(), 2);
    let l = linha_aberto(&res, 0, em_aberto(&res)[1].1);
    assert_eq!(l[4], "77");
    assert_eq!(l[6], "143");
    confere_saldos(&res);
}

#[test]
fn pagamento_sem_nota_e_diferenca_pequena() {
    let r = razao(vec![
        conta(
            "1006 - PADARIA DO BAIRRO",
            0.0,
            vec![mov("10/10/2026", 85.0, "PAGTO PADARIA DO BAIRRO", "11")],
        ),
        conta(
            "1007 - PAPELARIA MODELO",
            0.0,
            vec![
                mov("01/10/2026", -200.0, "COMPRA NF 5", ""),
                mov("20/10/2026", 203.5, "PAGTO NF 5", "11"),
            ],
        ),
    ]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(
        tipos(&res),
        vec![
            (Nivel::Atencao, Tipo::SemNota, "1006".into()),
            (Nivel::Atencao, Tipo::DiferencaPequena, "1007".into())
        ]
    );
    assert!(res.apontamentos[0]
        .sugestao
        .starts_with("Sem NF: transferir para 6 ou 12171."));
    assert_eq!(
        res.apontamentos[1].sugestao,
        "Se foi juros ou diferença paga a mais: D 372 / C 1007 3,50."
    );
}

#[test]
fn juros_lancado_fecha_o_fornecedor() {
    // pago a mais vai para juros: D fornecedor / C banco; depois D 372 / C fornecedor
    let r = razao(vec![conta(
        "1007 - PAPELARIA MODELO",
        0.0,
        vec![
            mov("01/10/2026", -200.0, "COMPRA NF 5", ""),
            mov("20/10/2026", 203.5, "PAGTO NF 5", "11"),
            mov("20/10/2026", -3.5, "JUROS PAGTO NF 5", "372"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(tipos(&res), vec![]);
    assert_eq!(res.grupos[0].itens[2].tipo, TipoItem::Juros);
}

#[test]
fn adiantamento_com_nota_provavel_e_esquecido() {
    let r = razao(vec![
        conta(
            "527 - ADIANTAMENTO A FORNECEDORES",
            0.0,
            vec![
                mov("05/08/2026", 5000.0, "ADIANTAMENTO MOVEIS FINOS", "11"),
                mov("10/06/2026", 700.0, "ADIANTAMENTO DIVERSOS", "11"),
                mov("10/09/2026", 1200.0, "ADIANTAMENTO METAIS UNIAO", "11"),
                mov("01/10/2026", -1200.0, "BAIXA ADIANT NF 33", "1009"),
            ],
        ),
        conta(
            "1008 - MOVEIS FINOS LTDA",
            0.0,
            vec![mov("02/10/2026", -5000.0, "COMPRA NF 4500", "")],
        ),
        conta(
            "1009 - METAIS UNIAO",
            0.0,
            vec![
                mov("01/10/2026", -1200.0, "COMPRA NF 33", ""),
                mov("01/10/2026", 1200.0, "BAIXA ADIANT NF 33", "527"),
            ],
        ),
    ]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(
        tipos(&res),
        vec![
            (Nivel::Atencao, Tipo::AdiantamentoAberto, "527".into()),
            (Nivel::Atencao, Tipo::BaixaFaltando, "527".into()),
        ]
    );
    assert_eq!(
        res.apontamentos[1].sugestao,
        "Baixar no mês da NF: D 1008 / C 527 5.000,00."
    );
    assert!(res.apontamentos[0].texto.contains("ADIANTAMENTO DIVERSOS"));
    assert_eq!(res.grupos[2].itens[1].tipo, TipoItem::BaixaAdiantamento);
    confere_saldos(&res);
}

#[test]
fn duas_contas_do_mesmo_fornecedor() {
    let r = razao(vec![
        conta(
            "1010 - ACO FORTE LTDA",
            0.0,
            vec![mov("05/10/2026", 400.0, "PAGTO ACO FORTE", "11")],
        ),
        conta(
            "1011 - ACO FORTE",
            0.0,
            vec![mov("02/10/2026", -400.0, "COMPRA NF 8", "")],
        ),
    ]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    // juntas, as duas contas se casam: só sobra o aviso das duas contas
    assert_eq!(
        tipos(&res),
        vec![(Nivel::Atencao, Tipo::DuasContas, "1010 / 1011".into())]
    );
    assert_eq!(
        res.apontamentos[0].sugestao,
        "Acertar entre as contas: D 1011 / C 1010 400,00 e usar uma conta só."
    );
    assert_eq!(res.grupos.len(), 1);
}

#[test]
fn mesmo_fornecedor_pelo_cadastro_e_ignorar() {
    let mut c = cfg();
    c.mesmo_fornecedor = vec![vec!["1012".into(), "1013".into()]];
    c.papeis.ignorar = vec!["1014".into()];
    let r = razao(vec![
        conta(
            "1012 - JOAO DA SILVA",
            0.0,
            vec![mov("02/10/2026", -90.0, "COMPRA NF 1", "")],
        ),
        conta(
            "1013 - J SILVA ME",
            0.0,
            vec![mov("03/10/2026", 90.0, "PAGTO", "11")],
        ),
        conta(
            "1014 - OUTRA",
            0.0,
            vec![mov("03/10/2026", 90.0, "PAGTO", "11")],
        ),
    ]);
    let res = analisar(&r, &c, "10/2026").unwrap();
    assert_eq!(res.grupos[0].contas, vec!["1012", "1013"]);
    assert_eq!(res.grupos[1].papel, Papel::Ignorada);
    assert_eq!(
        tipos(&res),
        vec![(Nivel::Atencao, Tipo::DuasContas, "1012 / 1013".into())]
    );
}

#[test]
fn pago_antes_da_nota_e_sem_nf_de_fornecedor() {
    let r = razao(vec![
        conta(
            "1015 - VIDRACARIA CRISTAL",
            0.0,
            vec![
                mov("25/09/2026", 640.0, "PAGTO VIDRACARIA CRISTAL", "11"),
                mov("03/10/2026", -640.0, "COMPRA NF 210", ""),
            ],
        ),
        conta(
            "6 - FUNDO FIXO",
            100.0,
            vec![mov(
                "10/10/2026",
                55.0,
                "PAGTO VIDRACARIA CRISTAL SEM NF",
                "",
            )],
        ),
    ]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(
        tipos(&res),
        vec![
            (Nivel::Info, Tipo::AntesDaNota, "1015".into()),
            (Nivel::Info, Tipo::SemNfDeFornecedor, "6".into()),
        ]
    );
    assert_eq!(res.contas[1].papel, Papel::SemNf);
}

#[test]
fn nota_em_parcelas() {
    let r = razao(vec![conta(
        "1016 - MAQUINAS BR",
        0.0,
        vec![
            mov("01/10/2026", -900.0, "COMPRA MAQUINA", ""),
            mov("10/10/2026", 300.0, "PAGTO PARC 1", "11"),
            mov("20/10/2026", 300.0, "PAGTO PARC 2", "11"),
            mov("30/10/2026", 300.0, "PAGTO PARC 3", "11"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    assert_eq!(tipos(&res), vec![]);
    assert!(res.grupos[0]
        .itens
        .iter()
        .all(|i| i.casado == Casado::PelaSoma));
}

#[test]
fn erros_de_entrada() {
    assert!(analisar(&razao(vec![]), &cfg(), "10/2026").is_err());
    let r = razao(vec![conta(
        "1 - X",
        0.0,
        vec![mov("01/10/2026", 1.0, "", "")],
    )]);
    assert_eq!(
        analisar(&r, &cfg(), "10-2026").unwrap_err(),
        "Competência inválida: 10-2026 (use MM/AAAA)."
    );
    let sem = analisar(&r, &Config::default(), "10/2026").unwrap();
    assert!(sem
        .avisos
        .iter()
        .any(|a| a.contains("Sem a conta de adiantamento")));
}

#[test]
fn csv_e_linhas() {
    let r = razao(vec![conta(
        "1002 - FERRAGENS ABC",
        0.0,
        vec![
            mov("01/10/2026", -2000.0, "COMPRA NF 500", ""),
            mov("10/10/2026", 2000.0, "PAGTO NF 500", "11"),
            mov("12/10/2026", 2000.0, "PAGTO NF 500", "11"),
        ],
    )]);
    let res = analisar(&r, &cfg(), "10/2026").unwrap();
    let l = linhas_csv(&res, "Teste", "10/2026");
    assert_eq!(l[0], vec!["Conciliação de fornecedores - Teste - 10/2026"]);
    assert_eq!(
        l[3][..6],
        [
            "ERRO",
            "Pagamento em duplicidade",
            "FERRAGENS ABC",
            "1002",
            "12/10/2026",
            "2.000,00"
        ]
    );
    let ultima = l.last().unwrap();
    assert_eq!(
        ultima,
        &[
            "1002",
            "FERRAGENS ABC",
            "Fornecedor",
            "0,00",
            "4.000,00",
            "2.000,00",
            "2.000,00 D",
            "2"
        ]
    );
    assert_eq!(
        linha_item(&res.grupos[0].itens[2], res.fim),
        [
            "12/10/2026",
            "1002",
            "Pagamento",
            "500",
            "PAGTO NF 500",
            "2.000,00 D",
            "em aberto",
            ""
        ]
        .map(String::from)
    );
    let h = registro_historico(&res, "C:/x/razao.xls", "05/12/2026 15:00");
    assert_eq!(h["erros"], json!(1));
    assert_eq!(h["atencao"], json!(1));
}

#[test]
fn grava_contas_no_cadastro() {
    let dir = std::env::temp_dir().join(format!("forn_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arq = dir.join("conciliacao_fornecedores.json");
    let _ = std::fs::remove_file(&arq);
    gravar_papel(&arq, "adiantamento", &["527".into()]).unwrap();
    gravar_papel(&arq, "sem_nf", &["6".into(), "12171".into()]).unwrap();
    let c = config_de(&nucleo::json::ler(&arq).unwrap());
    assert_eq!(c.papeis.adiantamento, vec!["527"]);
    assert_eq!(c.papeis.sem_nf, vec!["6", "12171"]);
    gravar_papel(&arq, "adiantamento", &[]).unwrap();
    gravar_papel(&arq, "sem_nf", &[]).unwrap();
    assert_eq!(nucleo::json::ler(&arq).unwrap(), json!({}));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn regras_do_geral() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let r = nucleo::json::ler(&raiz.join("cadastro/geral/conciliacao_fornecedores.json")).unwrap();
    let c = config_de(&r);
    assert_eq!(c.dias_nota_antiga, 90);
    assert!(!c.arquivo.is_empty());
    assert!(
        c.papeis.adiantamento.is_empty(),
        "contas são da empresa, não do geral"
    );
}
