//! Planilhas do ProFrotas ("Relatório Detalhamento da Cobrança - Frota"), pedido do escritório em 30/12/2026: fazem o
//! papel do relatório do sistema na conta a pagar do cartão de abastecimento (`"planilhas": "profrotas"` no banco).
//!
//! São umas quatro por mês, uma por ciclo de cobrança (01-07, 08-14, 15-21 e 22 ao fim), e entram todas juntas: a
//! escolhida e as outras do mesmo mês na mesma pasta. Cada abastecimento é uma linha. O "Postergado: Sim" ainda não foi
//! cobrado e volta como "Não" num ciclo seguinte; só o "Não" entra, e a soma dele em cada ciclo é o boleto.
//!
//! A data é a do abastecimento. O que é de um mês anterior ao do ciclo entra no primeiro dia do ciclo em que foi
//! cobrado, porque o mês dele já fechou.

use super::{
    arquivos_da_pasta, arquivos_e_subpastas, arred, data_br, dinheiro, erro, extensao, norm,
    pasta_planilhas, txt, vendas, Achados, Banco, Config, Erro, Importado, Lanc, LinhaSistema,
};
use crate::caminho;
use crate::conciliacao::Celula;
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// `LinhaSistema::tipo` das linhas que vêm daqui.
pub(super) const TIPO: &str = "PROFROTAS";
/// Classes que acham a conta no cadastro: diesel com o Arla, e a linha que tem outro serviço do posto.
const COMBUSTIVEL: &str = "COMBUSTIVEL PROFROTAS";
const SERVICOS: &str = "SERVICOS PROFROTAS";

const PERIODO: &str = "PERIODO";
const TRANSACAO: &str = "DATA TRANSACAO";
const ABASTECIMENTO: &str = "DATA ABASTECIMENTO";
const POSTO: &str = "NOME DO POSTO";
const PLACA: &str = "PLACA";
const TOTAL: &str = "VLR TOTAL DA TRANSACAO (R$)";
const ID: &str = "ID DA TRANSACAO";
const POSTERGADO: &str = "POSTERGADO";
const OBSERVACOES: &str = "OBSERVACOES";
const COLUNAS: [&str; 9] = [
    PERIODO,
    TRANSACAO,
    ABASTECIMENTO,
    POSTO,
    PLACA,
    TOTAL,
    ID,
    POSTERGADO,
    OBSERVACOES,
];

const MESES: [&str; 12] = [
    "JAN", "FEV", "MAR", "ABR", "MAI", "JUN", "JUL", "AGO", "SET", "OUT", "NOV", "DEZ",
];

/// Ciclo de cobrança: o primeiro dia e o nome ("01-07 SET").
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Ciclo {
    pub inicio: NaiveDate,
    pub nome: String,
}

impl Ciclo {
    /// "01-07 SET" no ano dado, em qualquer lugar do texto.
    fn no_texto(t: &str, ano: i32) -> Option<Self> {
        let t = norm(t);
        let b = t.as_bytes();
        (0..b.len().saturating_sub(8)).find_map(|i| {
            let p = t.get(i..i + 9)?;
            let dia = |s: &str| s.parse::<u32>().ok();
            if &p[2..3] != "-" || &p[5..6] != " " || dia(&p[3..5]).is_none() {
                return None;
            }
            let mes = MESES.iter().position(|m| *m == &p[6..])? as u32 + 1;
            Some(Self {
                inicio: NaiveDate::from_ymd_opt(ano, mes, dia(&p[..2])?)?,
                nome: p.to_string(),
            })
        })
    }

    fn mes(&self) -> (i32, u32) {
        (self.inicio.year(), self.inicio.month())
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Abastecimento {
    data: NaiveDate,
    posto: String,
    placa: String,
    total: f64,
    id: String,
    postergado: bool,
    /// tem outro serviço do posto além do Arla (lavagem, borracharia, manutenção...)
    servico: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Planilha {
    pub ciclo: Ciclo,
    linhas: Vec<Abastecimento>,
}

/// A planilha do ProFrotas; `None` = é de outro assunto. `nome` (do arquivo) só diz o ciclo quando a planilha não tem
/// nenhum abastecimento do próprio ciclo.
pub(super) fn ler(nome: &str, celulas: &[Vec<Celula>]) -> Result<Option<Planilha>, Erro> {
    let Some(cab) = celulas.first() else {
        return Ok(None);
    };
    let titulos: Vec<String> = cab.iter().map(|c| norm(&txt(c))).collect();
    let mut col: HashMap<&str, usize> = HashMap::new();
    for k in COLUNAS {
        match titulos.iter().position(|t| t == k) {
            Some(i) => col.insert(k, i),
            None => return Ok(None),
        };
    }
    // o total de cada serviço vem duas colunas depois da quantidade dele
    let servicos: Vec<usize> = titulos
        .iter()
        .enumerate()
        .filter(|(_, t)| t.ends_with(" - QUANTIDADE") && !t.starts_with("ARLA"))
        .map(|(i, _)| i + 2)
        .collect();
    let (mut linhas, mut proprio, mut ano) = (Vec::new(), None::<Ciclo>, None);
    for (n, l) in celulas.iter().enumerate().skip(1) {
        if l.iter().all(|c| txt(c).trim().is_empty()) {
            continue;
        }
        let ruim = |o: &str| Erro(format!("NÃO IMPORTADO: {nome}, linha {}: {o}.", n + 1));
        let cel = |k: &str| l.get(col[k]).cloned().unwrap_or(Celula::Vazia);
        let texto = |k: &str| norm(&txt(&cel(k)));
        let transacao = vendas::data(&cel(TRANSACAO)).ok_or_else(|| ruim("sem a data"))?;
        let data = vendas::data(&cel(ABASTECIMENTO))
            .ok_or_else(|| ruim("sem a data do abastecimento"))?
            // a data do abastecimento às vezes é trocada à mão para cair no mês do ciclo: vale a mais antiga
            .min(transacao);
        let total = vendas::valor(&cel(TOTAL))
            .filter(|v| *v != 0.0)
            .ok_or_else(|| ruim("sem o valor total"))?;
        let id = texto(ID);
        if !id.bytes().any(|b| b.is_ascii_digit()) {
            return Err(ruim("sem o ID da transação"));
        }
        let postergado = match texto(POSTERGADO).as_str() {
            "SIM" => true,
            "NAO" => false,
            outro => {
                return Err(ruim(&format!(
                    "Postergado \"{outro}\" (esperado Sim ou Não)"
                )))
            }
        };
        ano = ano.max(Some(transacao.year()));
        if !texto(OBSERVACOES).contains("ORIGINAL DO PERIODO") {
            let c = Ciclo::no_texto(&texto(PERIODO), transacao.year())
                .ok_or_else(|| ruim("período que não entendi (esperado \"01-07 SET\")"))?;
            proprio = proprio.max(Some(c));
        }
        linhas.push(Abastecimento {
            data,
            posto: texto(POSTO),
            placa: texto(PLACA),
            total,
            id,
            postergado,
            servico: servicos
                .iter()
                .any(|&i| l.get(i).and_then(vendas::valor).is_some_and(|v| v != 0.0)),
        });
    }
    let ciclo = proprio.or_else(|| {
        // só com o que veio de ciclos anteriores: dezembro cobrado em janeiro é do ano seguinte
        let ultimo = linhas.iter().map(|l| l.data).max()?;
        let c = Ciclo::no_texto(nome, ano?)?;
        if c.inicio < ultimo && c.inicio.month() < ultimo.month() {
            return Ciclo::no_texto(nome, ano? + 1);
        }
        Some(c)
    });
    match ciclo {
        Some(ciclo) => Ok(Some(Planilha { ciclo, linhas })),
        None => erro(format!(
            "NÃO IMPORTADO: não achei o ciclo de cobrança de {nome}. Ponha o período no nome do arquivo (ex.: \"01-07 SET\")."
        )),
    }
}

fn ler_arquivo(p: &str) -> Result<Option<Planilha>, Erro> {
    let celulas = crate::conciliacao::ler_planilha(p).map_err(|e| Erro(e.0))?;
    ler(&caminho::nome(p), &celulas)
}

fn planilha(n: &str) -> bool {
    matches!(extensao(n).as_str(), "xls" | "xlsx")
}

/// Arquivo com o nome que o ProFrotas dá: se não abre, falta um ciclo, e não dá para só pular.
fn parece(n: &str) -> bool {
    norm(n).contains("FROTA")
}

/// A primeira planilha do mês na pasta (ou nas subpastas); as outras `importar` acha ao lado dela.
pub(super) fn achar(cfg: &Config, banco: &Banco, comp: &str, r: &mut Achados) {
    let pasta = pasta_planilhas(cfg, banco, comp);
    if !Path::new(&pasta).is_dir() {
        r.avisos.push(format!("Pasta não encontrada: {pasta}"));
        return;
    }
    let do_mes = |p: &Planilha| p.ciclo.inicio.format("%m/%Y").to_string() == comp;
    for (p, rel) in arquivos_e_subpastas(&pasta) {
        if !planilha(&rel) {
            continue;
        }
        match ler_arquivo(&p) {
            Ok(Some(x)) if do_mes(&x) => {
                r.sistema = Some(p);
                return;
            }
            Ok(Some(x)) => r.avisos.push(format!(
                "{rel}: é do ciclo {}, não de {comp}.",
                x.ciclo.nome
            )),
            Err(e) if parece(&rel) => r.avisos.push(format!("{rel}: {}", e.0)),
            _ => {}
        }
    }
}

/// As planilhas do mês da escolhida, na pasta dela.
pub(super) fn importar_da_pasta(
    cfg: &Config,
    arquivo: &str,
    banco: &Banco,
) -> Result<Importado, Erro> {
    let Some(escolhida) = ler_arquivo(arquivo)? else {
        return erro(
            "NÃO IMPORTADO: não é a planilha do ProFrotas (Relatório Detalhamento da Cobrança - Frota).",
        );
    };
    let mes = escolhida.ciclo.mes();
    let pasta = Path::new(arquivo)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut planilhas = vec![escolhida];
    let este = caminho::nome(arquivo);
    for n in arquivos_da_pasta(&pasta) {
        if n == este || !planilha(&n) {
            continue;
        }
        match ler_arquivo(&caminho::juntar(&pasta, &[&n])) {
            Ok(Some(p)) if p.ciclo.mes() == mes => planilhas.push(p),
            Err(e) if parece(&n) => return Err(e),
            _ => {}
        }
    }
    // o mês anterior só diz o que ficou postergado e não voltou
    let anterior = planilhas[0].ciclo.inicio.with_day(1).unwrap_or_default() - Duration::days(1);
    let pasta = pasta_planilhas(cfg, banco, &anterior.format("%m/%Y").to_string());
    let antes: Vec<Planilha> = arquivos_e_subpastas(&pasta)
        .into_iter()
        .filter(|(_, rel)| planilha(rel))
        .filter_map(|(p, _)| ler_arquivo(&p).ok().flatten())
        .filter(|p| p.ciclo.mes() == (anterior.year(), anterior.month()))
        .collect();
    juntar(planilhas, &antes, banco)
}

/// Os lançamentos das planilhas de um mês. `antes`: as do mês anterior, só para achar o postergado que não voltou.
pub(super) fn juntar(
    mut planilhas: Vec<Planilha>,
    antes: &[Planilha],
    banco: &Banco,
) -> Result<Importado, Erro> {
    planilhas.sort_by(|a, b| a.ciclo.cmp(&b.ciclo));
    let Some(ultimo) = planilhas.last().map(|p| p.ciclo.clone()) else {
        return erro("NÃO IMPORTADO: nenhuma planilha do ProFrotas.");
    };
    let mut avisos = Vec::new();
    let mut linhas = Vec::new();
    let mut lidos: HashSet<&str> = HashSet::new();
    let mut ciclos: Vec<(&Ciclo, usize, f64, usize)> = Vec::new();
    for p in &planilhas {
        let (mut qtd, mut soma, mut iguais) = (0, 0.0, 0);
        for a in p.linhas.iter().filter(|a| !a.postergado) {
            if !lidos.insert(&a.id) {
                iguais += 1;
                continue;
            }
            qtd += 1;
            soma += a.total;
            let data = if (a.data.year(), a.data.month()) == p.ciclo.mes() {
                a.data
            } else {
                avisos.push(format!(
                    "{} de {} ({}): cobrado no ciclo {}, entra em {}.",
                    a.posto,
                    data_br(a.data),
                    dinheiro(a.total),
                    p.ciclo.nome,
                    data_br(p.ciclo.inicio)
                ));
                p.ciclo.inicio
            };
            linhas.push(LinhaSistema {
                banco: banco.banco.clone(),
                data: Some(data),
                tipo: TIPO.into(),
                interno: a.id.clone(),
                credito: (-a.total).max(0.0),
                debito: a.total.max(0.0),
                historico: if a.servico { SERVICOS } else { COMBUSTIVEL }.into(),
                obs: a.placa.clone(),
                nome: a.posto.clone(),
                chave_nome: a.posto.clone(),
                ..Default::default()
            });
        }
        match ciclos.last_mut() {
            Some(c) if *c.0 == p.ciclo => {
                c.1 += qtd;
                c.2 += soma;
                c.3 += iguais;
            }
            _ => ciclos.push((&p.ciclo, qtd, soma, iguais)),
        }
    }
    let mut resumo: Vec<String> = ciclos
        .iter()
        .map(|(c, qtd, soma, iguais)| {
            let r = if *iguais > 0 {
                format!(" ({iguais} repetido(s) em mais de uma planilha, contado(s) uma vez)")
            } else {
                String::new()
            };
            format!(
                "Ciclo {}: {qtd} abastecimento(s), boleto de {}{r}.",
                c.nome,
                dinheiro(arred(*soma))
            )
        })
        .collect();
    for dia in [1, 8, 15, 22] {
        if !ciclos.iter().any(|c| c.0.inicio.day() == dia) {
            resumo.push(format!(
                "Falta a planilha do ciclo que começa em {dia:02}/{:02}.",
                ultimo.inicio.month()
            ));
        }
    }
    let mut vistos: HashSet<&str> = HashSet::new();
    let cobrados_antes: HashSet<&str> = antes
        .iter()
        .flat_map(|p| &p.linhas)
        .filter(|a| !a.postergado)
        .map(|a| a.id.as_str())
        .collect();
    for p in antes.iter().chain(&planilhas) {
        for a in p.linhas.iter().filter(|a| a.postergado) {
            let voltou = lidos.contains(a.id.as_str()) || cobrados_antes.contains(a.id.as_str());
            if voltou || !vistos.insert(&a.id) {
                continue;
            }
            avisos.push(format!(
                "{} de {} ({}), postergado no ciclo {}: {}.",
                a.posto,
                data_br(a.data),
                dinheiro(a.total),
                p.ciclo.nome,
                if p.ciclo == ultimo {
                    "fica para a próxima cobrança"
                } else {
                    "ainda não voltou em nenhuma cobrança, confira com o ProFrotas"
                }
            ));
        }
    }
    resumo.append(&mut avisos);
    linhas.sort_by_key(|l| l.data);
    let nomes: Vec<&str> = ciclos.iter().map(|c| c.0.nome.as_str()).collect();
    Ok(Importado {
        arquivo: format!("{} planilha(s): {}", planilhas.len(), nomes.join(", ")),
        creditos: arred(linhas.iter().map(|l| l.credito).sum()),
        debitos: arred(linhas.iter().map(|l| l.debito).sum()),
        linhas,
        banco: banco.banco.clone(),
        bancos: vec![banco.banco.clone()],
        avisos: resumo,
        so_pagamentos: true,
        ..Default::default()
    })
}

/// O histórico como o escritório já importava: `PGTO {posto} - PROFROTAS {empresa}`.
pub(super) fn ajustar(l: &mut Lanc, empresa: &str) {
    l.texto = norm(&format!("PGTO {} - PROFROTAS {empresa}", l.nome));
}
