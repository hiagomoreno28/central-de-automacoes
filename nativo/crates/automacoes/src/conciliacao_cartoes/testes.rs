//! Testes de Vendas em cartão × banco, com relatórios e extratos de mentira (nada de dados de cliente).

use super::*;
use crate::conciliacao::{Conta, Mov};

fn d(dia: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 8, dia).unwrap()
}

fn t(s: &str) -> Celula {
    Celula::Texto(s.into())
}

fn n(v: f64) -> Celula {
    Celula::Num(v)
}

/// As regras gerais do repositório (o mesmo arquivo que a Central lê).
fn geral() -> Config {
    let arq = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../cadastro/geral")
        .join(format!("{AUTOMACAO}.json"));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(arq).unwrap()).unwrap();
    let mut c = config_de(&v);
    c.empresa = "Mercado Teste".into();
    c.bancos = vec![BancoCfg {
        nome: "SICOOB 11.111-1".into(),
        conta: "11.111-1".into(),
        arquivo: "EXTRATOS\\*.ofx".into(),
    }];
    c
}

fn mov(dia: u32, valor: f64, hist: &str) -> Mov {
    Mov {
        data: d(dia),
        valor,
        historico: hist.into(),
        doc: String::new(),
        saldo: None,
        cpart: String::new(),
    }
}

fn extrato(movs: Vec<Mov>) -> Extrato {
    Extrato {
        banco: "756".into(),
        conta: "11111-1".into(),
        movs,
        saldo_final: 0.0,
        data_saldo: d(31),
        depois: 0.0,
        saldo_anterior: 0.0,
        saldos_dia: None,
        outros_saldos: Vec::new(),
    }
}

fn venda(dia: u32, bandeira: &str, bruto: f64, taxa: f64, conta: &str) -> Venda {
    Venda {
        data: d(dia),
        bandeira: bandeira.into(),
        bruto,
        taxa,
        liquido: round2(bruto - taxa),
        conta: conta.into(),
    }
}

const BANCO: &str = "Banco Sicoob Ag-3059 Conta 11.111-1 LJ 01";

#[test]
fn geral_do_repositorio_le_os_modelos_e_os_grupos() {
    let c = geral();
    assert!(c.modelos.iter().any(|m| m.id == "rp_one_baixadas"));
    assert!(c.modelos.iter().any(|m| m.id == "adquirente"));
    assert!(c.grupos.len() >= 6);
    assert_eq!(c.dias_troca, 3);
    assert!(c
        .arquivo
        .iter()
        .any(|p| casa_padrao("Matriz- Recebido e Taxa cartoes.xlsx", p)));
    assert!(!c
        .arquivo
        .iter()
        .any(|p| casa_padrao("SICOOB 95.678-9.xlsx", p)));
}

#[test]
fn le_o_relatorio_do_sistema_da_loja() {
    let c = geral();
    let cab: Vec<Celula> = [
        "Conta",
        "Descrição Conta",
        "Valor",
        "Taxa Adm.",
        "Baixa Parcial",
        "Líquido",
        "Líquido",
        "Baixa",
        "Descrição Cta Baixa",
    ]
    .iter()
    .map(|s| t(s))
    .collect();
    let linhas = vec![
        vec![t("RP One - Enterprise")],
        vec![t("Relação Das Contas a Receber Baixadas")],
        vec![t("Baixa: 01/08/26 a 31/08/26")],
        cab,
        vec![
            t("112320"),
            t("Visa Crédito"),
            n(100.0),
            n(2.0),
            n(0.0),
            n(98.0),
            n(98.0),
            Celula::Data(d(3)),
            t(BANCO),
        ],
        vec![
            t("112301"),
            t("Visa Eletron Débito"),
            n(50.0),
            n(0.5),
            n(0.0),
            n(49.5),
            n(147.5),
            Celula::Data(d(3)),
            t(BANCO),
        ],
        // linha de total do rodapé: sem data, fica de fora
        vec![
            t(""),
            t(""),
            n(150.0),
            n(2.5),
            n(0.0),
            n(147.5),
            n(147.5),
            Celula::Vazia,
            t(""),
        ],
    ];
    let (modelo, vendas) = ler_relatorio(&linhas, &c.modelos).unwrap();
    assert!(modelo.starts_with("RP One"));
    assert_eq!(vendas.len(), 2);
    // a primeira coluna "Líquido" (a segunda é o acumulado) e "Baixa", não "Baixa Parcial"
    assert_eq!(vendas[1].liquido, 49.5);
    assert_eq!(vendas[1].data, d(3));
    assert_eq!(vendas[0].taxa, 2.0);
    assert_eq!(vendas[0].conta, BANCO);
}

#[test]
fn relatorio_sem_modelo_avisa() {
    let c = geral();
    let linhas = vec![vec![t("Qualquer"), t("Coisa")], vec![t("1"), t("2")]];
    let e = ler_relatorio(&linhas, &c.modelos).unwrap_err();
    assert!(e.contains("Não reconheci o relatório"), "{e}");
}

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("cartoes-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn le_o_csv_da_adquirente_com_virgula() {
    let c = geral();
    let p = pasta("csv");
    let arq = p.join("ZOOP recebimentos.csv");
    std::fs::write(
        &arq,
        "Data de pagamento,Bandeira,Valor bruto,Valor da taxa,Valor líquido\n\
         05/08/2026 10:00,Mastercard Crédito,\"R$ 1.000,00\",\"R$ 25,00\",\"R$ 975,00\"\n\
         06/08/2026,Elo Débito,\"200,00\",\"-2,00\",\"198,00\"\n",
    )
    .unwrap();
    let linhas = ler_arquivo(&arq.display().to_string()).unwrap();
    let (modelo, vendas) = ler_relatorio(&linhas, &c.modelos).unwrap();
    assert!(modelo.contains("adquirente"));
    assert_eq!(vendas.len(), 2);
    assert_eq!(
        (vendas[0].bruto, vendas[0].taxa, vendas[0].liquido),
        (1000.0, 25.0, 975.0)
    );
    assert_eq!(vendas[0].data, d(5));
    assert_eq!(vendas[1].taxa, 2.0, "taxa negativa vira positiva");
    assert_eq!(
        vendas[1].conta, "",
        "sem a coluna conta: vale para todos os bancos"
    );
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn historico_do_extrato_pelo_comeco_mais_comprido() {
    let c = geral();
    let g = |h: &str| grupo_do_historico(h, &c.grupos).map(|i| c.grupos[i].id.clone());
    assert_eq!(g("CR COMPRAS VISA").as_deref(), Some("visa_credito"));
    assert_eq!(
        g("CR COMPRAS VISA ELECTRON").as_deref(),
        Some("visa_debito")
    );
    assert_eq!(
        g("CR COMPRAS CRE OUTRAS BANDEIRAS | Credenciador C_Cred._CABAL PRE").as_deref(),
        Some("outras_credito")
    );
    assert_eq!(
        g("CR COMPRAS CABAL DÉBITO").as_deref(),
        Some("cabal_debito")
    );
    assert_eq!(g("PIX RECEBIDO - OUTRA IF"), None);
    assert_eq!(
        grupo_da_bandeira("Elo Crédito", &c.grupos).map(|i| c.grupos[i].id.as_str()),
        Some("outras_credito")
    );
    assert_eq!(grupo_da_bandeira("PIX a Receber", &c.grupos), None);
}

fn um_mes() -> (Vec<Relatorio>, Vec<ExtratoBanco>) {
    let c = geral();
    let vendas = vec![
        // 03: bate (duas vendas, um crédito)
        venda(3, "Visa Crédito", 100.0, 2.0, BANCO),
        venda(3, "Visa Crédito", 50.0, 1.0, BANCO),
        // 07: diferença (estorno de 10,00)
        venda(7, "Mastercard Crédito", 300.0, 6.0, BANCO),
        // 10 e 11: data trocada (baixa no dia 10, crédito no dia 11)
        venda(10, "Maestro Débito", 80.0, 0.8, BANCO),
        // 14: só no relatório
        venda(14, "Elo Débito", 40.0, 0.4, BANCO),
        // fora: PIX, baixa no caixa, outro mês
        venda(5, "PIX a Receber", 70.0, 0.0, BANCO),
        venda(5, "Visa Crédito", 20.0, 0.0, "Caixa Crediário 01"),
        Venda {
            data: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            ..venda(1, "Visa Crédito", 9.0, 0.0, BANCO)
        },
    ];
    let ext = extrato(vec![
        mov(3, 147.0, "CR COMPRAS VISA"),
        mov(7, 284.0, "CR COMPRAS MASTERCARD"),
        mov(11, 79.2, "CR COMPRAS MAESTRO"),
        // 20: só no banco
        mov(20, 55.0, "CR COMPRAS DEB OUTRAS BANDEIRAS"),
        mov(5, 70.0, "PIX RECEBIDO - OUTRA IF"),
        mov(6, -30.0, "TARIFA"),
    ]);
    (
        vec![Relatorio {
            arquivo: "rel.xlsx".into(),
            modelo: "teste".into(),
            vendas,
        }],
        vec![ExtratoBanco {
            banco: c.bancos[0].clone(),
            arquivos: vec!["x.ofx".into()],
            extrato: Ok(ext),
        }],
    )
}

#[test]
fn confere_dia_a_dia_com_as_situacoes() {
    let c = geral();
    let (rel, ext) = um_mes();
    let r = analisar(&c, "08/2026", &rel, &ext, None).unwrap();
    let sit = |dia: u32| {
        r.dias
            .iter()
            .find(|x| x.data == d(dia))
            .map(|x| x.situacao.clone())
    };
    assert_eq!(sit(3), Some(Situacao::Bate));
    assert_eq!(sit(7), Some(Situacao::Diferenca));
    assert_eq!(sit(10), Some(Situacao::DataTrocada(d(11))));
    assert_eq!(sit(11), Some(Situacao::DataTrocada(d(10))));
    assert_eq!(sit(14), Some(Situacao::SoRelatorio));
    assert_eq!(sit(20), Some(Situacao::SoBanco));
    let dia7 = r.dias.iter().find(|x| x.data == d(7)).unwrap();
    assert_eq!(dia7.dif(), -10.0);
    // erros: diferença e sem crédito; atenção: as duas datas trocadas e o crédito sem baixa
    assert_eq!(r.conta(Nivel::Erro), 2);
    assert_eq!(r.conta(Nivel::Atencao), 3);
    assert_eq!(r.apontamentos[0].nivel, Nivel::Erro);
    // fora: o PIX e a baixa no caixa; a linha de setembro vira aviso
    assert_eq!(r.fora.len(), 2);
    assert!(r.fora.iter().any(|f| f.bandeira == "PIX a Receber"));
    assert!(r
        .fora
        .iter()
        .any(|f| f.motivo == "baixada em Caixa Crediário 01"));
    assert!(r.avisos.iter().any(|a| a.contains("fora de 08/2026")));
    // o mês da Visa crédito
    let visa = r.grupos.iter().find(|g| g.nome == "Visa crédito").unwrap();
    assert_eq!((visa.vendas, visa.bruto, visa.taxa), (2, 150.0, 3.0));
    assert_eq!((visa.liquido, visa.banco, visa.dif()), (147.0, 147.0, 0.0));
    assert_eq!(linha_grupo(visa)[4], "2,00%");
}

#[test]
fn banco_sem_extrato_tira_as_vendas_da_conferencia() {
    let c = geral();
    let (rel, mut ext) = um_mes();
    ext[0].extrato = Err("Nenhum extrato".into());
    let r = analisar(&c, "08/2026", &rel, &ext, None).unwrap();
    assert!(r.dias.is_empty());
    assert!(r
        .fora
        .iter()
        .any(|f| f.motivo.ends_with("extrato não lido")));
    assert!(r.avisos.iter().any(|a| a.contains("Nenhum extrato")));
}

#[test]
fn contas_de_cartao_paradas_no_razao() {
    let mut c = geral();
    c.contas_razao = vec!["1180".into()];
    let conta = |nome: &str, ant: f64, movs: Vec<Mov>| Conta {
        nome: nome.into(),
        saldo_anterior: ant,
        movs,
    };
    let rz = Razao {
        info: Vec::new(),
        contas: vec![
            conta("1201 - ZOOP A RECEBER", 4174.35, vec![]),
            conta(
                "1202 - CARTAO VISA A RECEBER",
                100.0,
                vec![mov(3, 500.0, "VENDAS"), mov(4, -600.0, "RECEBIMENTO")],
            ),
            conta(
                "1203 - CARTAO MASTER A RECEBER",
                0.0,
                vec![mov(3, 300.0, "VENDAS")],
            ),
            conta(
                "1204 - CARTAO ELO A RECEBER",
                0.0,
                vec![mov(3, 10.0, "V"), mov(9, -25.0, "R")],
            ),
            conta("1180 - VALES A RECEBER", 50.0, vec![]),
            conta("1100 - CLIENTES", 999.0, vec![]),
        ],
    };
    let r = analisar(&c, "08/2026", &[], &[], Some(&rz)).unwrap();
    let sit: Vec<(&str, &str)> = r
        .contas
        .iter()
        .map(|x| (x.conta.as_str(), x.situacao.as_str()))
        .collect();
    assert_eq!(
        sit,
        vec![
            ("1201", "Saldo parado"),
            ("1202", "Zerada"),
            ("1203", "Sem baixa no mês"),
            ("1204", "Saldo credor"),
            ("1180", "Saldo parado"),
        ],
        "clientes fica de fora; a 1180 entra pelo código do cadastro"
    );
    let zoop = &r
        .apontamentos
        .iter()
        .find(|a| a.onde.contains("ZOOP"))
        .unwrap();
    assert_eq!((zoop.nivel, zoop.valor), (Nivel::Atencao, 4174.35));
    assert_eq!(r.conta(Nivel::Erro), 1);
    assert!(resumo(&r).contains("2 com saldo parado"));
}

#[test]
fn le_o_mes_da_pasta_e_grava_o_registro() {
    let p = pasta("mes");
    let mes = p.join("2026").join("08-2026");
    std::fs::create_dir_all(mes.join("RELATORIOS")).unwrap();
    std::fs::create_dir_all(mes.join("EXTRATOS")).unwrap();
    std::fs::write(
        mes.join("RELATORIOS").join("Recebido cartoes.csv"),
        "Data de pagamento;Bandeira;Valor bruto;Valor da taxa;Valor líquido\n\
         03/08/2026;Visa Crédito;100,00;2,00;98,00\n\
         04/08/2026;Visa Crédito;10,00;0,20;9,80\n",
    )
    .unwrap();
    let trn = |data: &str, v: &str, id: &str, memo: &str| {
        format!(
            "<STMTTRN>\n<TRNTYPE>CREDIT\n<DTPOSTED>{data}120000\n<TRNAMT>{v}\n<FITID>{id}\n<MEMO>{memo}\n</STMTTRN>\n"
        )
    };
    let ofx = format!(
        "OFXHEADER:100\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><BANKTRANLIST>\n{}{}</BANKTRANLIST>\n<LEDGERBAL><BALAMT>107.80<DTASOF>20260831</LEDGERBAL></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>\n",
        trn("20260803", "98.00", "1", "CR COMPRAS VISA"),
        trn("20260804", "9.80", "2", "CR COMPRAS VISA"),
    );
    std::fs::write(mes.join("EXTRATOS").join("sicoob.ofx"), ofx).unwrap();
    let mut c = geral();
    c.pasta = p.display().to_string();
    let l = ler_mes(&c, "08/2026", &[]);
    assert_eq!(l.relatorios.len(), 1, "{:?}", l.relatorios);
    let r = l.resultado.as_ref().unwrap();
    assert_eq!(r.dias.len(), 2);
    assert!(
        r.dias.iter().all(|x| x.situacao == Situacao::Bate),
        "{:?}",
        r.dias
    );
    assert!(r.apontamentos.is_empty());
    let reg = registro_historico(&l, r, "06/12/2026 10:00");
    assert_eq!(reg["erros"], json!(0));
    assert_eq!(reg["atencao"], json!(0));
    assert_eq!(reg["dias"], json!(2));
    // o CSV exportado começa pelo título e traz o grupo
    let csv = linhas_csv(r, &c, &c.empresa, "08/2026");
    assert!(csv[0][0].contains("Mercado Teste"));
    assert!(csv
        .iter()
        .any(|l| l.first().is_some_and(|x| x == "Visa crédito")));
    // pasta sem relatório: mensagem com a pasta do mês
    let vazia = pasta("vazia");
    std::fs::create_dir_all(vazia.join("2026").join("08-2026")).unwrap();
    c.pasta = vazia.display().to_string();
    let l = ler_mes(&c, "08/2026", &[]);
    assert!(l.resultado.unwrap_err().contains("Nenhum relatório"));
    std::fs::remove_dir_all(p).unwrap();
    std::fs::remove_dir_all(vazia).unwrap();
}
