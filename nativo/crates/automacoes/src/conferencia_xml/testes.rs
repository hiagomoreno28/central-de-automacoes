//! Testes da conferência XML × escrituração (só existe em Rust): XMLs e relatórios montados aqui, com CNPJs de
//! mentira (nunca dados de cliente), um caso por apontamento.

use super::relatorio::{self, Cel};
use super::xml::{self, ler_doc, Doc, SitXml};
use super::*;
use std::io::Write;

/// CNPJs de mentira: a empresa (matriz e filial), dois fornecedores e uma empresa de fora.
const EMP: &str = "12345678000190";
const FILIAL: &str = "12345678000270";
const FORN1: &str = "11222333000144";
const FORN2: &str = "22333444000155";
const FORA: &str = "99888777000166";

fn chave(cnpj: &str, modelo: u32, serie: u32, numero: u64) -> String {
    format!("352611{cnpj}{modelo:02}{serie:03}{numero:09}1123456789")
}

/// Uma NF-e/NFC-e no formato do `nfeProc` (com o protocolo, se `cstat`).
#[allow(clippy::too_many_arguments)]
fn nfe(
    emit: &str,
    modelo: u32,
    serie: u32,
    numero: u64,
    data: &str,
    valor: &str,
    dest: Option<&str>,
    cstat: Option<&str>,
) -> String {
    let ch = chave(emit, modelo, serie, numero);
    let dest = dest.map_or(String::new(), |d| {
        let tag = if d.len() == 11 { "CPF" } else { "CNPJ" };
        format!("<dest><{tag}>{d}</{tag}><xNome>DEST {d}</xNome></dest>")
    });
    let nfe = format!(
        r#"<NFe xmlns="http://www.portalfiscal.inf.br/nfe"><infNFe Id="NFe{ch}" versao="4.00"><ide><cUF>35</cUF><mod>{modelo}</mod><serie>{serie}</serie><nNF>{numero}</nNF><dhEmi>{data}T10:00:00-03:00</dhEmi><tpNF>1</tpNF></ide><emit><CNPJ>{emit}</CNPJ><xNome>EMITENTE {emit}</xNome></emit>{dest}<total><ICMSTot><vProd>{valor}</vProd><vNF>{valor}</vNF></ICMSTot></total></infNFe></NFe>"#
    );
    match cstat {
        Some(c) => format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">{nfe}<protNFe versao="4.00"><infProt><chNFe>{ch}</chNFe><cStat>{c}</cStat></infProt></protNFe></nfeProc>"#
        ),
        None => nfe,
    }
}

fn cancelamento(ch: &str, cstat: &str) -> String {
    format!(
        r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><evento versao="1.00"><infEvento Id="ID110111{ch}01"><chNFe>{ch}</chNFe><dhEvento>2026-11-07T09:00:00-03:00</dhEvento><tpEvento>110111</tpEvento><detEvento><descEvento>Cancelamento</descEvento></detEvento></infEvento></evento><retEvento versao="1.00"><infEvento><cStat>{cstat}</cStat><chNFe>{ch}</chNFe></infEvento></retEvento></procEventoNFe>"#
    )
}

fn d(t: &str) -> NaiveDate {
    NaiveDate::parse_from_str(t, "%d/%m/%Y").unwrap()
}

fn cfg() -> Config {
    Config {
        empresa: "Teste".into(),
        cnpjs: vec![EMP.into(), FILIAL.into()],
        ..Config::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn lanc(
    lado: Lado,
    modelo: u32,
    serie: u32,
    numero: u64,
    cnpj: &str,
    valor: i64,
    cancelada: bool,
) -> Lancamento {
    Lancamento {
        lado: Some(lado),
        chave: String::new(),
        numero,
        serie: Some(serie),
        modelo: Some(modelo),
        cnpj: cnpj.into(),
        nome: String::new(),
        data: None,
        valor,
        cancelada,
        origem: format!("relatório, nota {numero}"),
    }
}

fn tipos(r: &Resultado) -> Vec<(Nivel, Tipo, u64)> {
    r.apontamentos
        .iter()
        .map(|a| {
            let n = a.nota.map_or_else(
                || r.lancamentos[a.lanc.unwrap()].numero,
                |i| r.notas[i].xml.numero,
            );
            (a.nivel, a.tipo, n)
        })
        .collect()
}

#[test]
fn le_nfe_autorizada() {
    let Doc::Nota(n) = ler_doc(&nfe(
        EMP,
        55,
        1,
        100,
        "2026-11-05",
        "1234.56",
        Some(FORN1),
        Some("100"),
    )) else {
        panic!("devia ser nota")
    };
    assert_eq!(n.chave, chave(EMP, 55, 1, 100));
    assert_eq!((n.modelo, n.serie, n.numero), (55, 1, 100));
    assert_eq!(n.emit_cnpj, EMP);
    assert_eq!(n.dest_doc, FORN1);
    assert_eq!(n.data, Some(d("05/11/2026")));
    assert_eq!(n.valor, Some(123456));
    assert_eq!(n.situacao, SitXml::Autorizada);
    assert_eq!(n.tp_nf, 1);
}

#[test]
fn le_situacoes_e_outros_documentos() {
    let sit = |c: Option<&str>| match ler_doc(&nfe(EMP, 65, 2, 7, "2026-11-05", "10.00", None, c)) {
        Doc::Nota(n) => n.situacao,
        o => panic!("{o:?}"),
    };
    assert_eq!(sit(Some("100")), SitXml::Autorizada);
    assert_eq!(sit(Some("101")), SitXml::Cancelada);
    assert_eq!(sit(Some("302")), SitXml::Denegada);
    assert_eq!(sit(None), SitXml::SemProtocolo);
    // NFC-e sem destinatário
    let Doc::Nota(n) = ler_doc(&nfe(
        EMP,
        65,
        2,
        7,
        "2026-11-05",
        "10.00",
        None,
        Some("100"),
    )) else {
        panic!()
    };
    assert_eq!(n.dest_doc, "");
    let ch = chave(EMP, 55, 1, 102);
    assert_eq!(
        ler_doc(&cancelamento(&ch, "135")),
        Doc::Cancelamento {
            chave: ch.clone(),
            data: Some(d("07/11/2026"))
        }
    );
    assert!(
        matches!(ler_doc(&cancelamento(&ch, "573")), Doc::Outro(m) if m.contains("não homologado"))
    );
    // resumo da distribuição (resNFe)
    let ch2 = chave(FORN1, 55, 1, 777);
    let res = format!(
        r#"<resNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.01"><chNFe>{ch2}</chNFe><CNPJ>{FORN1}</CNPJ><xNome>FORNECEDOR UM</xNome><dhEmi>2026-11-03T08:00:00-03:00</dhEmi><tpNF>1</tpNF><vNF>2000.00</vNF><cSitNFe>3</cSitNFe></resNFe>"#
    );
    let Doc::Nota(r) = ler_doc(&res) else {
        panic!()
    };
    assert_eq!(
        (r.numero, r.valor, r.situacao),
        (777, Some(200000), SitXml::Cancelada)
    );
    // o que não é NF-e
    assert!(
        matches!(ler_doc("<CompNfse><Nfse/></CompNfse>"), Doc::Outro(m) if m.contains("NFS-e"))
    );
    assert!(matches!(ler_doc("<cteProc><CTe/></cteProc>"), Doc::Outro(m) if m.contains("CT-e")));
    assert!(matches!(ler_doc("isto não é xml"), Doc::Outro(m) if m.contains("erro")));
}

#[test]
fn valores_e_texto_do_xml() {
    assert_eq!(xml::centavos_xml("1234.56"), Some(123456));
    assert_eq!(xml::centavos_xml("10"), Some(1000));
    assert_eq!(xml::centavos_xml("0.5"), Some(50));
    assert_eq!(xml::centavos_xml("1.005"), Some(101));
    assert_eq!(xml::centavos_xml("abc"), None);
    // XML em ISO-8859-1 (sistema antigo) vira texto sem erro
    let t = xml::texto_xml(b"<a>Jos\xe9</a>");
    assert_eq!(t, "<a>José</a>");
    assert_eq!(xml::texto_xml("\u{feff}<a/>".as_bytes()), "<a/>");
}

#[test]
fn relatorio_em_planilha_pelo_cabecalho() {
    let linha = |v: &[&str]| v.iter().map(|t| Cel::de_texto(t)).collect::<Vec<_>>();
    let mut num = linha(&["", "", "", "", "", ""]);
    num[0] = Cel {
        texto: "777.0".into(),
        num: Some(777.0),
        data: None,
    };
    let linhas = vec![
        linha(&["ACOMPANHAMENTO DE ENTRADAS", "", "", "", "", ""]),
        linha(&["Empresa: TESTE", "", "", "", "", ""]),
        linha(&[
            "Nº Documento",
            "Série",
            "Data Entrada",
            "Fornecedor",
            "CNPJ/CPF",
            "Valor Contábil R$",
        ]),
        {
            let mut l = linha(&[
                "",
                "1",
                "03/11/2026",
                "FORNECEDOR UM",
                "11.222.333/0001-44",
                "2.000,00",
            ]);
            l[0] = num[0].clone();
            l
        },
        linha(&["", "", "", "Total", "", "2.000,00"]),
        linha(&["SAÍDAS", "", "", "", "", ""]),
        linha(&["100", "1", "05/11/2026", "CLIENTE", "", "1.000,00"]),
    ];
    let l =
        relatorio::ler_linhas(&linhas, "relatorio.xlsx", &relatorio::Leitura::default()).unwrap();
    assert!(l.como.contains("linha 3"), "{}", l.como);
    assert_eq!(l.lancamentos.len(), 2);
    let a = &l.lancamentos[0];
    assert_eq!(a.lado, Some(Lado::Entrada));
    assert_eq!((a.numero, a.serie, a.valor), (777, Some(1), 200000));
    assert_eq!(a.cnpj, FORN1);
    assert_eq!(a.data, Some(d("03/11/2026")));
    assert_eq!(a.origem, "relatorio.xlsx, linha 4");
    // a linha de seção muda o lado
    assert_eq!(l.lancamentos[1].lado, Some(Lado::Saida));
    // sem as colunas do número e do valor: erro claro
    let ruim = vec![linha(&["Data", "Histórico"])];
    assert!(
        relatorio::ler_linhas(&ruim, "x.xlsx", &relatorio::Leitura::default())
            .unwrap_err()
            .contains("não achei o cabeçalho")
    );
}

#[test]
fn relatorio_em_csv_com_especie_e_situacao() {
    // a primeira linha é o título, sem nenhum separador (o `,` do valor não pode virar separador)
    let csv = "RELAÇÃO DE SAÍDAS\r\n\
               Espécie;Série;Número;Emissão;Cliente;Valor Contábil;Situação\r\n\
               NFE;1;100;01/11/2026;\"CLIENTE; UM\";1.000,00;Normal\r\n\
               NFCE;2;5002;11/11/2026;;10,00;Cancelada\r\n\
               CTE;1;9;11/11/2026;;50,00;Normal\r\n";
    let ls = relatorio::linhas_csv(csv.as_bytes());
    let l =
        relatorio::ler_linhas(&ls, "Saidas 11-2026.csv", &relatorio::Leitura::default()).unwrap();
    assert_eq!(l.lancamentos.len(), 2);
    assert_eq!(l.outras_especies, 1);
    assert_eq!(l.especies_fora.get("CTE"), Some(&1));
    // grafias do Domínio
    for (t, m) in [
        ("NF-e", 55),
        ("55 - NF-e", 55),
        ("NFC-e", 65),
        ("65", 65),
        ("NFS-e", 0),
        ("CT-e", 0),
        ("NF", 0),
    ] {
        assert_eq!(relatorio::modelo_da_especie(t), Some(m), "{t}");
    }
    // códigos numéricos do Domínio (o Excel traz 36.0): pela tabela do JSON geral
    let leitura = relatorio::Leitura::de(&json!({"especies": {"36": 55, "39": 0}})).0;
    assert_eq!(
        relatorio::modelo_da_especie_em("36.0", &leitura.especies),
        Some(55)
    );
    assert_eq!(
        relatorio::modelo_da_especie_em("39", &leitura.especies),
        Some(0)
    );
    assert_eq!(
        relatorio::modelo_da_especie_em("NFC-e", &leitura.especies),
        Some(65)
    );
    assert_eq!(l.lancamentos[0].nome, "CLIENTE; UM");
    assert_eq!(l.lancamentos[0].modelo, Some(55));
    assert_eq!(
        l.lancamentos[0].lado,
        Some(Lado::Saida),
        "pelo nome do arquivo"
    );
    assert!(!l.lancamentos[0].cancelada);
    assert_eq!(l.lancamentos[1].modelo, Some(65));
    assert!(l.lancamentos[1].cancelada);
}

#[test]
fn relatorio_em_pdf_pelo_modelo_e_pela_chave() {
    let ch = chave(EMP, 65, 2, 5000);
    let espacada: Vec<String> = ch
        .as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8(c.to_vec()).unwrap())
        .collect();
    let texto = format!(
        "TESTE LTDA  CNPJ: 12.345.678/0001-90\n\
         RELAÇÃO DE NOTAS DE SAÍDAS\n\
         Data Espécie Série Número Emissão UF Valor Contábil Base ICMS\n\
         05/11/2026 NFE 1 100 05/11/2026 SP 1.000,00 1.000,00 180,00\n\
         06/11/2026 NFE 1 102 06/11/2026 SP 300,00 300,00 54,00 CANCELADA\n\
         {} 29,50\n\
         Total 1.329,50\n",
        espacada.join(" ")
    );
    let l = relatorio::ler_texto_pdf(&texto, "notas.pdf", &relatorio::Leitura::default());
    assert_eq!(l.lancamentos.len(), 3, "{:?}", l.lancamentos);
    let a = &l.lancamentos[0];
    assert_eq!(
        (a.lado, a.modelo, a.serie, a.numero, a.valor),
        (Some(Lado::Saida), Some(55), Some(1), 100, 100000)
    );
    assert!(l.lancamentos[1].cancelada);
    let c = &l.lancamentos[2];
    assert_eq!(
        (c.chave.as_str(), c.numero, c.valor),
        (ch.as_str(), 5000, 2950)
    );
    assert!(
        l.como.contains("chave impressa") && l.como.contains("padrão"),
        "{}",
        l.como
    );
}

/// O mês inteiro: um caso por apontamento.
fn cenario() -> (Vec<(String, Doc)>, Vec<Lancamento>) {
    let x = |t: String| ("x.xml".to_string(), ler_doc(&t));
    let docs = vec![
        // saídas
        x(nfe(
            EMP,
            55,
            1,
            100,
            "2026-11-01",
            "1000.00",
            Some(FORN1),
            Some("100"),
        )), // certa
        x(nfe(
            EMP,
            55,
            1,
            101,
            "2026-11-05",
            "500.00",
            Some(FORN1),
            Some("100"),
        )), // não escriturada
        x(nfe(
            EMP,
            55,
            1,
            102,
            "2026-11-06",
            "300.00",
            Some(FORN2),
            Some("100"),
        )), // cancelada (evento) e escriturada
        x(cancelamento(&chave(EMP, 55, 1, 102), "135")),
        x(nfe(
            FILIAL,
            65,
            2,
            5000,
            "2026-11-10",
            "25.90",
            None,
            Some("100"),
        )), // valor diferente
        x(nfe(
            FILIAL,
            65,
            2,
            5001,
            "2026-11-10",
            "10.00",
            None,
            Some("100"),
        )), // duas vezes
        x(nfe(
            FILIAL,
            65,
            2,
            5002,
            "2026-11-11",
            "10.00",
            None,
            Some("101"),
        )), // cancelada nos dois: certo
        x(nfe(
            EMP,
            55,
            1,
            103,
            "2026-11-15",
            "80.00",
            Some(FORN2),
            Some("100"),
        )), // cancelada só no Domínio
        x(nfe(
            EMP,
            55,
            1,
            99,
            "2026-10-31",
            "70.00",
            Some(FORN2),
            Some("100"),
        )), // fora do mês
        // o mesmo XML repetido (cópia na pasta) não duplica
        x(nfe(
            EMP,
            55,
            1,
            100,
            "2026-11-01",
            "1000.00",
            Some(FORN1),
            Some("100"),
        )),
        // entradas: dois fornecedores com o mesmo número
        x(nfe(
            FORN1,
            55,
            1,
            777,
            "2026-11-03",
            "2000.00",
            Some(EMP),
            Some("100"),
        )),
        x(nfe(
            FORN2,
            55,
            1,
            777,
            "2026-11-08",
            "1500.00",
            Some(EMP),
            Some("100"),
        )),
        x(nfe(
            FORN1,
            55,
            1,
            778,
            "2026-11-29",
            "40.00",
            Some(EMP),
            Some("100"),
        )), // fim do mês: atenção
        x(nfe(
            FORN1,
            55,
            1,
            779,
            "2026-11-10",
            "60.00",
            Some(FILIAL),
            Some("100"),
        )), // não escriturada
        // de outra empresa
        x(nfe(
            FORA,
            55,
            1,
            1,
            "2026-11-10",
            "1.00",
            Some("55666777000188"),
            Some("100"),
        )),
    ];
    let lancs = vec![
        lanc(Lado::Saida, 55, 1, 100, "", 100000, false),
        lanc(Lado::Saida, 55, 1, 102, "", 30000, false),
        lanc(Lado::Saida, 65, 2, 5000, "", 2950, false),
        lanc(Lado::Saida, 65, 2, 5001, "", 1000, false),
        lanc(Lado::Saida, 65, 2, 5001, "", 1000, false),
        lanc(Lado::Saida, 65, 2, 5002, "", 1000, true),
        lanc(Lado::Saida, 55, 1, 103, "", 8000, true),
        // a do FORN2 primeiro, para provar que o CNPJ desempata
        lanc(Lado::Entrada, 55, 1, 777, FORN2, 150000, false),
        lanc(Lado::Entrada, 55, 1, 777, FORN1, 200000, false),
        lanc(Lado::Entrada, 55, 1, 900, FORN1, 12345, false), // sem XML
    ];
    (docs, lancs)
}

#[test]
fn um_caso_por_apontamento() {
    let (docs, lancs) = cenario();
    let r = conferir(docs, lancs, &cfg(), "11/2026").unwrap();
    assert_eq!(
        tipos(&r),
        vec![
            (Nivel::Erro, Tipo::NaoEscriturada, 779),
            (Nivel::Erro, Tipo::NaoEscriturada, 101),
            (Nivel::Erro, Tipo::CanceladaEscriturada, 102),
            (Nivel::Erro, Tipo::ValorDiferente, 5000),
            (Nivel::Erro, Tipo::Duplicidade, 5001),
            (Nivel::Atencao, Tipo::NaoEscriturada, 778),
            (Nivel::Atencao, Tipo::CanceladaSoNoDominio, 103),
            (Nivel::Atencao, Tipo::SemXml, 900),
        ]
    );
    assert_eq!(
        r.notas.len(),
        12,
        "o XML repetido entra uma vez; o de fora não entra"
    );
    assert_eq!(r.outro_cnpj.len(), 1);
    let conf = |emit: &str, n: u64| {
        r.notas
            .iter()
            .find(|x| x.xml.numero == n && x.xml.emit_cnpj == emit)
            .unwrap()
            .conf
    };
    assert_eq!(conf(EMP, 100), Conf::Ok);
    assert_eq!(conf(FILIAL, 5002), Conf::CanceladaOk);
    assert_eq!(conf(EMP, 99), Conf::ForaDoMes);
    assert_eq!(conf(FORN1, 777), Conf::Ok);
    assert_eq!(conf(FORN2, 777), Conf::Ok);
    // o CNPJ casou cada 777 com o fornecedor certo (valores iguais, sem apontamento de valor)
    let i = r
        .notas
        .iter()
        .position(|x| x.xml.numero == 777 && x.xml.emit_cnpj == FORN2)
        .unwrap();
    assert_eq!(r.lanc_nota[7], Some(i));
    // textos
    let v = r
        .apontamentos
        .iter()
        .find(|a| a.tipo == Tipo::ValorDiferente)
        .unwrap();
    assert!(
        v.texto.contains("XML R$ 25,90 e Domínio R$ 29,50"),
        "{}",
        v.texto
    );
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    assert_eq!(contagem(&r), (5, 3));
    assert!(
        resumo(&r).starts_with("5 erro(s) · 3 atenção · 12 nota(s)"),
        "{}",
        resumo(&r)
    );
}

#[test]
fn casa_pela_chave_quando_o_relatorio_traz() {
    let (docs, _) = cenario();
    let mut l = lanc(Lado::Saida, 55, 9, 1, "", 50000, false);
    // número e série errados no relatório, mas a chave é a da 101
    l.chave = chave(EMP, 55, 1, 101);
    l.serie = None;
    l.modelo = None;
    l.lado = None;
    let r = conferir(docs, vec![l], &cfg(), "11/2026").unwrap();
    let n = r.notas.iter().position(|x| x.xml.numero == 101).unwrap();
    assert_eq!(r.lanc_nota[0], Some(n));
    assert_eq!(r.notas[n].conf, Conf::Ok);
}

#[test]
fn relatorio_sem_um_lado_vira_aviso_e_nao_mil_apontamentos() {
    let (docs, lancs) = cenario();
    // só o relatório de entradas
    let so_entradas: Vec<Lancamento> = lancs
        .into_iter()
        .filter(|l| l.lado == Some(Lado::Entrada))
        .collect();
    let r = conferir(docs, so_entradas, &cfg(), "11/2026").unwrap();
    assert!(r.apontamentos.iter().all(|a| a.lado != Some(Lado::Saida)));
    assert_eq!(r.avisos.len(), 2, "{:?}", r.avisos); // NF-e e NFC-e de saída
    assert!(
        r.avisos[0].contains("relatório não traz saídas"),
        "{}",
        r.avisos[0]
    );
    // e sem XML de entrada: as entradas do relatório ficam num aviso só
    let (docs, lancs) = cenario();
    let so_saidas: Vec<(String, Doc)> = docs
        .into_iter()
        .filter(|(_, d)| !matches!(d, Doc::Nota(n) if n.emit_cnpj != EMP && n.emit_cnpj != FILIAL))
        .collect();
    let r = conferir(so_saidas, lancs, &cfg(), "11/2026").unwrap();
    assert!(r.apontamentos.iter().all(|a| a.tipo != Tipo::SemXml));
    assert!(
        r.avisos
            .iter()
            .any(|a| a.contains("3 nota(s) de entrada de NF-e no relatório")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn erros_de_entrada() {
    assert!(conferir(vec![], vec![], &cfg(), "13/2026").is_err());
    let sem_cnpj = Config::default();
    assert!(conferir(vec![], vec![], &sem_cnpj, "11/2026")
        .unwrap_err()
        .contains("CNPJ"));
    let r = conferir(vec![], vec![], &cfg(), "11/2026").unwrap();
    assert_eq!(r.avisos.len(), 2);
    // nada dos dois lados (ou de um): nunca "tudo certo"
    assert!(resumo(&r).starts_with("Nada conferido"), "{}", resumo(&r));
    assert!(!conferiu(&r));
}

#[test]
fn csv_e_historico() {
    let (docs, lancs) = cenario();
    let r = conferir(docs, lancs, &cfg(), "11/2026").unwrap();
    let l = linhas_csv(&r, "Teste", "11/2026");
    assert_eq!(
        l[0],
        vec!["Conferência XML × escrituração - Teste - 11/2026"]
    );
    assert_eq!(l.len(), 3 + r.apontamentos.len());
    assert!(l[3][8].starts_with("=\""), "chave como texto: {}", l[3][8]);
    let lido = Lido {
        empresa: "Teste".into(),
        comp: "11/2026".into(),
        pasta_xml: "C:/x/2026/11-2026".into(),
        relatorios: vec!["C:/x/2026/11-2026/Saidas.csv".into()],
        arquivos_xml: 15,
        ignorados: vec![],
        leitura_relatorios: vec![],
        res: Ok(r.clone()),
    };
    let h = registro_historico(&lido, &r, "06/12/2026 12:00");
    assert_eq!(h["erros"], json!(5));
    assert_eq!(h["atencao"], json!(3));
    assert_eq!(h["notas"], json!(12));
    assert_eq!(h["em"], json!("06/12/2026 12:00"));
}

/// Uma raiz de mentira: o `conferencia_xml.json` do repo e uma empresa com a automação ligada.
fn raiz_de_teste(nome: &str) -> std::path::PathBuf {
    let raiz = std::env::temp_dir().join(format!("confxml_{nome}_{}", std::process::id()));
    std::fs::remove_dir_all(&raiz).ok();
    let geral = raiz.join("cadastro/geral");
    std::fs::create_dir_all(&geral).unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../cadastro/geral");
    for arq in ["conferencia_xml.json", "papeis.json"] {
        std::fs::copy(repo.join(arq), geral.join(arq)).unwrap();
    }
    let emp = raiz.join("cadastro/empresas/teste");
    std::fs::create_dir_all(&emp).unwrap();
    let empresa = json!({
        "id": "teste",
        "nome": "Teste Supermercado",
        "pasta": raiz.join("clientes/TESTE").display().to_string(),
        "codigo_dominio": "1",
        "estabelecimentos": [
            {"id": "matriz", "nome": "MATRIZ", "cnpj": "12.345.678/0001-90", "filial": "1", "matriz": true},
            {"id": "loja2", "nome": "LOJA 2", "cnpj": "12.345.678/0002-70", "filial": "2"}
        ],
        "automacoes": ["conferencia_xml"]
    });
    nucleo::json::gravar(&emp.join("empresa.json"), &empresa).unwrap();
    raiz
}

#[test]
fn le_a_pasta_do_mes_inteira() {
    let raiz = raiz_de_teste("pasta");
    let cfg = empresa_do_cadastro(&raiz.join("Revisão/XML"), "Teste Supermercado").unwrap();
    assert_eq!(cfg.cnpjs, vec![EMP, FILIAL]);
    let mes = Path::new(&pasta_do_mes(&cfg, "11/2026")).to_path_buf();
    let xmls = mes.join("XML/Saidas");
    std::fs::create_dir_all(&xmls).unwrap();
    std::fs::write(
        xmls.join("100.xml"),
        nfe(
            EMP,
            55,
            1,
            100,
            "2026-11-01",
            "1000.00",
            Some(FORN1),
            Some("100"),
        ),
    )
    .unwrap();
    std::fs::write(
        xmls.join("102-canc.xml"),
        cancelamento(&chave(EMP, 55, 1, 102), "135"),
    )
    .unwrap();
    std::fs::write(xmls.join("nfse.xml"), "<CompNfse><Nfse/></CompNfse>").unwrap();
    std::fs::write(mes.join("balancete.pdf"), b"%PDF").unwrap();
    // NFC-e num .zip
    {
        let f = std::fs::File::create(mes.join("XML/nfce.zip")).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let op = zip::write::SimpleFileOptions::default();
        z.start_file("nfce/5000.xml", op).unwrap();
        z.write_all(
            nfe(
                FILIAL,
                65,
                2,
                5000,
                "2026-11-10",
                "25.90",
                None,
                Some("100"),
            )
            .as_bytes(),
        )
        .unwrap();
        z.start_file("leiame.txt", op).unwrap();
        z.write_all(b"oi").unwrap();
        z.finish().unwrap();
    }
    std::fs::write(
        mes.join("Relatorio Saidas 11-2026.csv"),
        "Espécie;Série;Número;Emissão;Valor Contábil\r\nNFE;1;100;01/11/2026;1.000,00\r\nNFE;1;102;06/11/2026;300,00\r\nNFCE;2;5000;10/11/2026;25,90\r\n",
    )
    .unwrap();
    let rels = achar_relatorios(&cfg, "11/2026");
    assert_eq!(rels.len(), 1, "{rels:?}");
    let lido = rodar(&Pedido {
        cfg: cfg.clone(),
        comp: "11/2026".into(),
        pasta_xml: pasta_do_mes(&cfg, "11/2026"),
        relatorios: rels,
    });
    assert_eq!(lido.arquivos_xml, 4);
    assert_eq!(lido.ignorados.len(), 1, "{:?}", lido.ignorados);
    assert!(lido.ignorados[0].motivo.contains("NFS-e"));
    assert_eq!(lido.leitura_relatorios[0].2, 3);
    let r = lido.res.as_ref().unwrap();
    assert_eq!(r.notas.len(), 3);
    assert!(
        r.notas
            .iter()
            .any(|n| n.origem.ends_with("nfce.zip › nfce/5000.xml")),
        "{:?}",
        r.notas.iter().map(|n| &n.origem).collect::<Vec<_>>()
    );
    assert_eq!(
        tipos(r),
        vec![(Nivel::Erro, Tipo::CanceladaEscriturada, 102)]
    );
    std::fs::remove_dir_all(&raiz).ok();
}

#[test]
fn empresa_sem_a_automacao_ou_sem_cnpj() {
    let raiz = raiz_de_teste("cad");
    let arq = raiz.join("cadastro/empresas/teste/empresa.json");
    let mut e = nucleo::json::ler(&arq).unwrap();
    e["automacoes"] = json!([]);
    nucleo::json::gravar(&arq, &e).unwrap();
    assert!(
        empresa_do_cadastro(&raiz.join("Revisão/XML"), "Teste Supermercado")
            .unwrap_err()
            .contains("não está ligada")
    );
    e["automacoes"] = json!(["conferencia_xml"]);
    e["estabelecimentos"] = json!([]);
    nucleo::json::gravar(&arq, &e).unwrap();
    assert!(
        empresa_do_cadastro(&raiz.join("Revisão/XML"), "Teste Supermercado")
            .unwrap_err()
            .contains("CNPJ")
    );
    std::fs::remove_dir_all(&raiz).ok();
}

#[test]
fn regras_do_geral() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let r = nucleo::json::ler(&raiz.join("cadastro/geral/conferencia_xml.json")).unwrap();
    let c = config_de(&r);
    assert!(c.erros.is_empty(), "{:?}", c.erros);
    assert_eq!(c.tolerancia, 1);
    assert_eq!(c.dias_fim_mes, 3);
    assert_eq!(c.leitura.modelos_pdf.len(), 1);
    assert!(
        c.leitura.especies.contains(&("36".to_string(), 55)),
        "{:?}",
        c.leitura.especies
    );
    // os nomes de coluna do JSON viram o mesmo texto que o cabeçalho normalizado
    let numero = &c
        .leitura
        .colunas
        .iter()
        .find(|(k, _)| k == "numero")
        .unwrap()
        .1;
    assert!(numero.contains(&"no documento".to_string()), "{numero:?}");
}
