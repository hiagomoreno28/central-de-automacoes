//! Extrato da Stone em Excel (aba "Extrato" exportada pelo app da Stone, pedido do escritório em 14/12/2026 para a
//! conta 3251 da Cd Produtos): faz o papel do OFX na Importação de Extrato e do extrato na Conciliação Bancária.
//!
//! Colunas: Movimentação (Crédito/Débito), Tipo (Transação, Pix, Valor Bloqueado, Recebível de Cartão...), Valor
//! ("-26,35", em texto), Saldo antes, Saldo depois ("R$ 290,44"), Tarifa ("R$ 0,13" ou "Grátis"), Data
//! ("31/10/2026 20:03"), Situação, Destino... e Origem... (nome, documento, instituição, agência e conta). O arquivo
//! vem do mais novo para o mais velho.
//!
//! O saldo de cada linha é quem manda: a linha que não mexe no saldo fica de fora, e a diferença entre o Valor e o
//! que entrou no saldo é a tarifa da Stone, que sai à parte, somada por dia ("TARIFA STONE"), para o crédito entrar
//! pelo valor cheio.

use super::{arred, erro, norm, txt, val, Erro, LinhaOfx, Ofx};
use crate::conciliacao::Celula;
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use std::collections::BTreeMap;

/// Texto da linha de tarifa (soma do dia).
pub const TARIFA: &str = "TARIFA STONE";

/// O extrato da Stone lido: as linhas (no formato do OFX) e os saldos que o próprio arquivo traz.
#[derive(Debug, Clone, PartialEq)]
pub struct Stone {
    pub ofx: Ofx,
    pub saldo_inicial: f64,
    pub saldo_final: f64,
    /// saldo no fim de cada dia com movimento
    pub saldos_dia: BTreeMap<NaiveDate, f64>,
}

const OBRIG: [&str; 9] = [
    "MOVIMENTACAO",
    "TIPO",
    "VALOR",
    "SALDO ANTES",
    "SALDO DEPOIS",
    "TARIFA",
    "DATA",
    "DESTINO",
    "ORIGEM",
];

fn cabecalho(celulas: &[Vec<Celula>]) -> Option<(usize, BTreeMap<String, usize>)> {
    celulas.iter().take(15).enumerate().find_map(|(r, l)| {
        let mut col = BTreeMap::new();
        for (c, x) in l.iter().enumerate() {
            let t = norm(&txt(x));
            if !t.is_empty() {
                col.entry(t).or_insert(c);
            }
        }
        OBRIG
            .iter()
            .all(|k| col.contains_key(*k))
            .then_some((r, col))
    })
}

/// A planilha é o extrato da Stone (o cabeçalho com Movimentação, Saldo antes/depois, Tarifa, Destino e Origem).
pub fn e_stone(celulas: &[Vec<Celula>]) -> bool {
    cabecalho(celulas).is_some()
}

/// "R$ 1.234,56", "-26,35", "Grátis" (zero) ou número.
fn valor(c: &Celula) -> Option<f64> {
    match c {
        Celula::Int(i) => Some(*i as f64),
        Celula::Num(f) => Some(arred(*f)),
        Celula::Texto(t) => {
            let t = norm(t).replace("R$", "");
            let t = t.trim();
            if t.is_empty() {
                None
            } else if t == "GRATIS" {
                Some(0.0)
            } else {
                Some(arred(val(t)))
            }
        }
        _ => None,
    }
}

/// "31/10/2026 20:03" (ou só a data; célula de data do Excel sem a hora).
fn data_hora(c: &Celula) -> Option<NaiveDateTime> {
    match c {
        Celula::Data(d) => Some(d.and_time(NaiveTime::MIN)),
        outra => {
            let t = txt(outra);
            let t = t.trim();
            let (d, h) = t.split_once(' ').unwrap_or((t, ""));
            let d = NaiveDate::parse_from_str(d, "%d/%m/%Y").ok()?;
            let h = NaiveTime::parse_from_str(h.trim(), "%H:%M")
                .or_else(|_| NaiveTime::parse_from_str(h.trim(), "%H:%M:%S"))
                .unwrap_or(NaiveTime::MIN);
            Some(d.and_time(h))
        }
    }
}

/// Lê o extrato da Stone já aberto em células.
pub fn ler(arquivo: &str, celulas: &[Vec<Celula>]) -> Result<Stone, Erro> {
    let Some((h, col)) = cabecalho(celulas) else {
        return erro("EXTRATO NÃO IMPORTADO: não achei o cabeçalho do extrato da Stone (Movimentação, Tipo, Valor, Saldo antes, Saldo depois, Tarifa, Data, Destino, Origem).");
    };
    let cel = |l: &Vec<Celula>, k: &str| {
        col.get(k)
            .and_then(|&i| l.get(i))
            .cloned()
            .unwrap_or(Celula::Vazia)
    };
    let texto = |l: &Vec<Celula>, k: &str| {
        let t = norm(&txt(&cel(l, k)));
        if t == "DESCONHECIDO" {
            String::new()
        } else {
            t
        }
    };
    // (quando, ordem no arquivo, valor, saldo antes, saldo depois, texto)
    let mut movs = Vec::new();
    let mut conta = String::new();
    for (n, l) in celulas.iter().enumerate().skip(h + 1) {
        let Some(v) = valor(&cel(l, "VALOR")) else {
            continue;
        };
        let Some(quando) = data_hora(&cel(l, "DATA")) else {
            return erro(format!("EXTRATO NÃO IMPORTADO: linha {} sem data.", n + 1));
        };
        let (Some(antes), Some(depois)) = (
            valor(&cel(l, "SALDO ANTES")),
            valor(&cel(l, "SALDO DEPOIS")),
        ) else {
            return erro(format!(
                "EXTRATO NÃO IMPORTADO: linha {} sem o saldo antes ou depois.",
                n + 1
            ));
        };
        if conta.is_empty() {
            for lado in ["DESTINO", "ORIGEM"] {
                if texto(l, &format!("{lado} INSTITUICAO")).contains("STONE") {
                    conta = texto(l, &format!("{lado} CONTA"));
                    break;
                }
            }
        }
        let credito = v > 0.0 || norm(&txt(&cel(l, "MOVIMENTACAO"))).starts_with("CREDITO");
        let outro = if credito {
            texto(l, "ORIGEM")
        } else {
            texto(l, "DESTINO")
        };
        // "STONE" na frente: as regras do extrato (`ofx.regras`) acham só a Stone
        let memo = format!("STONE {} {outro}", texto(l, "TIPO"))
            .trim()
            .to_string();
        movs.push((quando, n, v, antes, depois, memo));
    }
    if movs.is_empty() {
        return erro("EXTRATO NÃO IMPORTADO: o extrato da Stone não tem movimentos.");
    }
    // do mais velho para o mais novo; no mesmo minuto, a ordem do arquivo ao contrário
    movs.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let saldo_inicial = movs[0].3;
    let mut saldo = saldo_inicial;
    let mut linhas = Vec::new();
    let mut tarifas: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    let mut saldos_dia = BTreeMap::new();
    for (i, (quando, _, v, antes, depois, memo)) in movs.iter().enumerate() {
        if (antes - saldo).abs() > 0.004 {
            return erro(format!(
                "EXTRATO NÃO IMPORTADO: o saldo não fecha em {} (saldo antes {}, esperado {}). Exporte o extrato do período inteiro.",
                quando.format("%d/%m/%Y %H:%M"),
                super::dinheiro(*antes),
                super::dinheiro(saldo)
            ));
        }
        saldo = *depois;
        let d = quando.date();
        saldos_dia.insert(d, *depois);
        let mexeu = arred(depois - antes);
        if mexeu == 0.0 {
            continue;
        }
        let tarifa = arred(v - mexeu);
        let (lancado, tarifa) = if tarifa > 0.0 && *v > 0.0 {
            (*v, tarifa)
        } else {
            (mexeu, 0.0)
        };
        if tarifa > 0.0 {
            *tarifas.entry(d).or_default() += tarifa;
        }
        linhas.push(LinhaOfx {
            fitid: format!("{}#{i}", quando.format("%Y%m%d%H%M")),
            data: d,
            valor: lancado,
            memo: memo.clone(),
            nome: String::new(),
        });
    }
    for (d, t) in tarifas {
        linhas.push(LinhaOfx {
            fitid: format!("TARIFA#{}", d.format("%Y%m%d")),
            data: d,
            valor: -arred(t),
            memo: TARIFA.into(),
            nome: String::new(),
        });
    }
    linhas.sort_by_key(|l| l.data);
    let inicio = linhas.iter().map(|l| l.data).min();
    let fim = linhas.iter().map(|l| l.data).max();
    Ok(Stone {
        ofx: Ofx {
            arquivo: arquivo.to_string(),
            conta,
            inicio,
            fim,
            linhas,
            repetidos: 0,
        },
        saldo_inicial,
        saldo_final: saldo,
        saldos_dia,
    })
}

/// Abre a planilha e lê o extrato da Stone.
pub fn ler_arquivo(arquivo: &str) -> Result<Stone, Erro> {
    let celulas = crate::conciliacao::ler_planilha(arquivo).map_err(|e| Erro(e.0))?;
    ler(arquivo, &celulas)
}
