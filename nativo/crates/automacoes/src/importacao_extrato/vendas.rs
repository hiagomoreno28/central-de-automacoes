//! Planilha de vendas da operadora do cartão (Cielo "Detalhado de vendas" e Stone "Report"), pedido do escritório em
//! 29/12/2026: faz o papel do relatório do sistema nas contas de cartão (`"vendas": "cielo"` ou `"stone"` no banco).
//!
//! Cada venda entra pelo valor bruto, na data da venda. A taxa (bruto - líquido), uma linha por venda, só entra
//! com `"vendas_taxa": true`: quando o banco já lança a taxa no recebimento, repetir aqui dobraria a despesa. No banco que
//! ora lança a taxa, ora recebe o líquido, `"vendas_banco"` diz onde o dinheiro cai: a taxa que já está no relatório
//! dele fica como JA LANCADO.

use super::{
    achar_arquivos, arred, cents, data_br, dinheiro, erro, importar_arquivo, norm, txt, val, Banco,
    Config, Erro, Importado, LinhaSistema, JA_LANCADO,
};
use crate::conciliacao::Celula;
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::HashMap;

/// `LinhaSistema::tipo` das linhas que vêm daqui.
pub const TIPO: &str = "VENDAS";
/// Classes que acham a conta no cadastro (as mesmas do Sisplan).
const VENDA: &str = "VENDA NACIONAL";
const TAXA: &str = "COMISSAO DE CARTAO";
/// Status de venda que não aconteceu; o resto entra (o cancelamento parcial também), com aviso se não for "Aprovada".
const FORA: [&str; 8] = [
    "NAO APROV",
    "NEGAD",
    "CANCEL",
    "DESFEIT",
    "ESTORN",
    "RECUS",
    "EXPIR",
    "ABORT",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operadora {
    Cielo,
    Stone,
}

/// Os nomes das colunas de cada planilha.
struct Colunas {
    valor: &'static str,
    liquido: &'static str,
    status: &'static str,
    forma: &'static str,
    parcelas: &'static str,
    codigo: &'static str,
    /// número da venda; a Cielo não traz
    id: Option<&'static str>,
}

impl Operadora {
    pub fn do_cadastro(s: &str) -> Option<Self> {
        match norm(s).as_str() {
            "CIELO" => Some(Self::Cielo),
            "STONE" => Some(Self::Stone),
            _ => None,
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Self::Cielo => "CIELO",
            Self::Stone => "STONE",
        }
    }

    fn colunas(self) -> Colunas {
        match self {
            Self::Cielo => Colunas {
                valor: "VALOR BRUTO",
                liquido: "VALOR LIQUIDO",
                status: "STATUS DA VENDA",
                forma: "FORMA DE PAGAMENTO",
                parcelas: "QUANTIDADE TOTAL DE PARCELAS",
                codigo: "ESTABELECIMENTO",
                id: None,
            },
            Self::Stone => Colunas {
                valor: "VALOR BRUTO",
                liquido: "VALOR LIQUIDO",
                status: "ULTIMO STATUS",
                forma: "PRODUTO",
                parcelas: "N DE PARCELAS",
                codigo: "STONECODE",
                id: Some("STONE ID"),
            },
        }
    }
}

const DATA: &str = "DATA DA VENDA";
const BANDEIRA: &str = "BANDEIRA";

/// Uma venda da planilha.
#[derive(Debug, Clone, PartialEq)]
pub struct Venda {
    pub data: NaiveDate,
    pub bruto: f64,
    pub liquido: f64,
    pub status: String,
    /// "CREDITO PARCELADO LOJA 05X MASTERCARD"
    pub texto: String,
    /// estabelecimento (Cielo) ou Stonecode
    pub codigo: String,
    pub id: String,
}

fn cabecalho(op: Operadora, celulas: &[Vec<Celula>]) -> Option<(usize, HashMap<String, usize>)> {
    let c = op.colunas();
    let precisa = [
        DATA, BANDEIRA, c.valor, c.liquido, c.status, c.forma, c.parcelas, c.codigo,
    ];
    celulas.iter().take(30).enumerate().find_map(|(r, l)| {
        let mut col = HashMap::new();
        for (i, x) in l.iter().enumerate() {
            col.entry(norm(&txt(x))).or_insert(i);
        }
        precisa
            .iter()
            .chain(c.id.iter())
            .all(|k| col.contains_key(*k))
            .then_some((r, col))
    })
}

/// Número da célula ou "R$ 1.462,400000".
pub(super) fn valor(c: &Celula) -> Option<f64> {
    match c {
        Celula::Int(i) => Some(*i as f64),
        Celula::Num(f) => Some(arred(*f)),
        Celula::Texto(t) => {
            let t = norm(t).replace("R$", "");
            (!t.trim().is_empty()).then(|| arred(val(t.trim())))
        }
        _ => None,
    }
}

/// "31/07/2026 12:00" ou célula de data.
pub(super) fn data(c: &Celula) -> Option<NaiveDate> {
    match c {
        Celula::Data(d) => Some(*d),
        outra => {
            let t = txt(outra);
            NaiveDate::parse_from_str(t.split_whitespace().next()?, "%d/%m/%Y").ok()
        }
    }
}

/// As vendas da planilha; `None` = a planilha não é a da operadora.
pub fn ler(op: Operadora, celulas: &[Vec<Celula>]) -> Result<Option<Vec<Venda>>, Erro> {
    let Some((h, col)) = cabecalho(op, celulas) else {
        return Ok(None);
    };
    let c = op.colunas();
    let mut v = Vec::new();
    for (n, l) in celulas.iter().enumerate().skip(h + 1) {
        let cel = |k: &str| {
            col.get(k)
                .and_then(|&i| l.get(i))
                .cloned()
                .unwrap_or(Celula::Vazia)
        };
        let texto = |k: &str| norm(&txt(&cel(k)));
        if l.iter().all(|x| txt(x).trim().is_empty()) {
            continue;
        }
        let Some(data) = data(&cel(DATA)) else {
            // rodapé ou total depois das vendas
            if valor(&cel(c.valor)).is_none() {
                continue;
            }
            return erro(format!("NÃO IMPORTADO: linha {} sem data.", n + 1));
        };
        let (Some(bruto), Some(liquido)) = (valor(&cel(c.valor)), valor(&cel(c.liquido))) else {
            return erro(format!(
                "NÃO IMPORTADO: linha {} sem o valor bruto ou o líquido.",
                n + 1
            ));
        };
        let parcelas = match texto(c.parcelas).trim_start_matches('0') {
            "" | "1" => String::new(),
            p => format!("{p}X"),
        };
        v.push(Venda {
            data,
            bruto,
            liquido,
            status: texto(c.status),
            texto: [texto(c.forma), parcelas, texto(BANDEIRA)]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
            codigo: texto(c.codigo),
            id: c.id.map(texto).unwrap_or_default(),
        });
    }
    if op == Operadora::Cielo {
        conferir_total(celulas, h, &v)?;
    }
    Ok(Some(v))
}

/// A Cielo traz a quantidade e o total das vendas antes da lista: têm de bater com as linhas.
fn conferir_total(celulas: &[Vec<Celula>], h: usize, v: &[Venda]) -> Result<(), Erro> {
    let titulo = celulas[..h]
        .iter()
        .position(|l| norm(&l.first().map(txt).unwrap_or_default()) == "QUANTIDADE DE VENDAS");
    let Some(total) = titulo.and_then(|i| celulas[..h].get(i + 1)) else {
        return Ok(());
    };
    let (Some(qtd), Some(bruto)) = (total.first().and_then(valor), total.get(1).and_then(valor))
    else {
        return Ok(());
    };
    let soma = arred(v.iter().map(|x| x.bruto).sum());
    if qtd as usize != v.len() || (soma - bruto).abs() > 0.004 {
        return erro(format!(
            "NÃO IMPORTADO: a planilha da Cielo diz {} vendas e {}, mas a lista tem {} e {}. Exporte de novo.",
            qtd,
            dinheiro(bruto),
            v.len(),
            dinheiro(soma)
        ));
    }
    Ok(())
}

/// As vendas do banco: só as do estabelecimento dele, quando o cadastro diz qual é.
fn do_banco(banco: &Banco, v: Vec<Venda>) -> Vec<Venda> {
    let codigo = norm(&banco.vendas_codigo);
    v.into_iter()
        .filter(|x| codigo.is_empty() || x.codigo == codigo)
        .collect()
}

/// Lê a planilha de vendas da operadora do banco, já aberta em células.
pub fn importar(arquivo: &str, celulas: &[Vec<Celula>], banco: &Banco) -> Result<Importado, Erro> {
    let Some(op) = banco.vendas else {
        return erro("NÃO IMPORTADO: o banco não usa a planilha de vendas da operadora.");
    };
    let Some(todas) = ler(op, celulas)? else {
        return erro(format!(
            "NÃO IMPORTADO: não é a planilha de vendas da {} (falta a coluna Data da venda, Valor bruto, Valor líquido ou Status).",
            op.nome()
        ));
    };
    let vendas = do_banco(banco, todas);
    if vendas.is_empty() {
        return erro(format!(
            "NÃO IMPORTADO: a planilha não tem vendas do {}.",
            banco.banco
        ));
    }
    let mut avisos = Vec::new();
    let mut linhas = Vec::new();
    let mut taxa = 0.0;
    let mut ids: HashMap<String, usize> = HashMap::new();
    let linha = |data, interno, v: f64, historico: &str, obs| LinhaSistema {
        banco: banco.banco.clone(),
        data: Some(data),
        tipo: TIPO.into(),
        interno,
        credito: v.max(0.0),
        debito: (-v).max(0.0),
        historico: historico.into(),
        obs,
        ..Default::default()
    };
    for v in &vendas {
        let fora = !v.status.contains("PARCIAL") && FORA.iter().any(|f| v.status.contains(f));
        if !v.status.starts_with("APROVAD") {
            avisos.push(format!(
                "Venda de {} em {} com status \"{}\": {}.",
                dinheiro(v.bruto),
                data_br(v.data),
                v.status,
                if fora {
                    "ficou de fora"
                } else {
                    "entrou como venda, confira"
                }
            ));
        }
        if fora {
            continue;
        }
        let base = if v.id.is_empty() {
            format!("{}#{:.2}#{}", v.data.format("%Y%m%d"), v.bruto, v.texto)
        } else {
            v.id.clone()
        };
        let n = ids.entry(base.clone()).or_default();
        *n += 1;
        let id = if *n == 1 { base } else { format!("{base}#{n}") };
        let t = arred(v.bruto - v.liquido);
        taxa += t;
        linhas.push(linha(
            v.data,
            id.clone(),
            v.bruto,
            VENDA,
            format!("CARTAO {} {}", op.nome(), v.texto),
        ));
        if banco.vendas_taxa && t != 0.0 {
            linhas.push(linha(
                v.data,
                format!("TAXA#{id}"),
                -t,
                TAXA,
                format!("TAXA CARTAO {} {}", op.nome(), v.texto),
            ));
        }
    }
    if !banco.vendas_taxa && arred(taxa) != 0.0 {
        avisos.push(format!(
            "Taxa da {} na planilha: {}. Não entra no TXT daqui, porque o banco já a lança no recebimento.",
            op.nome(),
            dinheiro(taxa)
        ));
    }
    linhas.sort_by_key(|l| l.data);
    let creditos = arred(linhas.iter().map(|l| l.credito).sum());
    let debitos = arred(linhas.iter().map(|l| l.debito).sum());
    Ok(Importado {
        arquivo: arquivo.to_string(),
        linhas,
        creditos,
        debitos,
        banco: banco.banco.clone(),
        bancos: vec![banco.banco.clone()],
        avisos,
        vendas: true,
        ..Default::default()
    })
}

/// Quantas vendas do banco a planilha tem no mês; zero se não for a da operadora dele.
pub fn no_mes(arquivo: &str, banco: &Banco, mes: u32, ano: i32) -> Result<usize, Erro> {
    let Some(op) = banco.vendas else {
        return Ok(0);
    };
    let celulas = crate::conciliacao::ler_planilha(arquivo).map_err(|e| Erro(e.0))?;
    let v = do_banco(banco, ler(op, &celulas)?.unwrap_or_default());
    Ok(v.iter()
        .filter(|x| x.data.month() == mes && x.data.year() == ano)
        .count())
}

/// O recebimento cai no banco até estes dias depois da venda (feriado prolongado).
const DIAS: i64 = 5;

/// Vendas olhadas de uma vez para achar as de uma taxa do banco (a busca dobra a cada venda).
const MAX_VENDAS: usize = 18;

/// As vendas (posição e centavos) cuja taxa soma `alvo`, com até 2 centavos do arredondamento de cada uma. As primeiras
/// da lista têm preferência.
fn que_somam(taxas: &[(usize, i64)], alvo: i64) -> Option<Vec<usize>> {
    if alvo.abs() <= 2 {
        return Some(Vec::new());
    }
    let (&(n, v), resto) = taxas.split_first()?;
    if v <= alvo + 2 {
        if let Some(mut g) = que_somam(resto, alvo - v) {
            g.push(n);
            return Some(g);
        }
    }
    que_somam(resto, alvo)
}

/// Marca como JA LANCADO as taxas de venda que o banco do recebimento já lançou. `do_banco`: (data, valor) das taxas da
/// operadora no relatório dele. Cada uma soma algumas vendas dos dias anteriores, não todas: no mesmo recebimento, uma
/// venda pode entrar líquida e outra pelo bruto com a taxa à parte. `ate`: último dia que os relatórios do banco cobrem.
pub(super) fn marcar_ja_no_banco(
    i: &mut Importado,
    nome_banco: &str,
    do_banco: &[(NaiveDate, f64)],
    ate: Option<NaiveDate>,
) {
    let (Some(primeira), Some(ultima)) = (
        i.linhas.iter().filter_map(|l| l.data).min(),
        i.linhas.iter().filter_map(|l| l.data).max(),
    ) else {
        return;
    };
    for &(dia, valor) in do_banco {
        // as vendas mais perto do recebimento primeiro, e só depois os dias de antes
        let achado = (1..=DIAS).find_map(|n| {
            let mut livres: Vec<(usize, i64)> = i
                .linhas
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    l.historico == TAXA
                        && l.contra.is_empty()
                        && l.data
                            .is_some_and(|d| d < dia && dia - d <= Duration::days(n))
                })
                .map(|(k, l)| (k, cents(l.debito)))
                .collect();
            livres.reverse();
            livres.truncate(MAX_VENDAS);
            que_somam(&livres, cents(valor))
        });
        match achado {
            Some(g) => {
                for n in g {
                    i.linhas[n].contra = JA_LANCADO.into();
                }
            }
            // no começo do mês o recebimento pode ser de venda do mês anterior, e depois do fim, do seguinte
            None if dia > primeira && dia - Duration::days(1) <= ultima => {
                i.avisos.push(format!(
                    "Taxa de {} no {nome_banco} em {} não bate com as vendas dos dias anteriores: confira se não ficou dobrada.",
                    dinheiro(valor),
                    data_br(dia)
                ))
            }
            None => {}
        }
    }
    if ate.is_none_or(|a| a <= ultima) {
        i.avisos.push(format!(
            "Falta o relatório do {nome_banco} do mês seguinte: a taxa das últimas vendas pode estar lançada nele."
        ));
    }
}

/// As taxas da operadora no relatório do banco do recebimento, no mês das vendas e no seguinte.
pub(super) fn conferir_com_o_banco(cfg: &Config, banco: &Banco, i: &mut Importado) {
    let Some(op) = banco.vendas.filter(|_| banco.vendas_taxa) else {
        return;
    };
    let Some(b) = cfg.bancos.iter().find(|b| {
        !banco.vendas_banco.is_empty() && b.id == banco.vendas_banco && b.vendas.is_none()
    }) else {
        return;
    };
    let Some(mes) = i.linhas.iter().filter_map(|l| l.data).max() else {
        return;
    };
    let seguinte = mes.with_day(1).unwrap_or(mes) + Duration::days(32);
    let (mut taxas, mut ate) = (Vec::new(), None);
    for m in [mes, seguinte] {
        let achado = achar_arquivos(cfg, b, &m.format("%m/%Y").to_string()).sistema;
        let Some(r) = achado.and_then(|p| importar_arquivo(cfg, &p, Some(b)).ok()) else {
            continue;
        };
        for l in &r.linhas {
            let Some(d) = l.data else { continue };
            ate = ate.max(Some(d));
            let texto = norm(&format!("{} {}", l.nome, l.obs));
            if l.debito > 0.0 && texto.contains("TAXA") && texto.contains(op.nome()) {
                taxas.push((d, l.debito));
            }
        }
    }
    marcar_ja_no_banco(i, &b.banco, &taxas, ate);
}
