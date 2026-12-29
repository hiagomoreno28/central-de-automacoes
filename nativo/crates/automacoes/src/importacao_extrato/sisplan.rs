//! "Relatório de Extrato do Conta Corrente Agrupado por conta" do Sisplan, em PDF: faz o papel
//! do Lançamentos BANCOS na Importação de Extrato (pedido do escritório, 22/12/2026).
//!
//! Colunas: Dt. Cont., Documento, Classe Gerencial, Observações, Crédito, Débito e Saldo. Um arquivo por conta
//! (banco ou cartão), com o saldo inicial e o final. A classe comprida quebra em duas linhas e só a primeira vale
//! (é a que o escritório usava no histórico: "TRANSF ENTRE CONTAS MESMA"). A observação comprida passa por cima dos
//! valores, então o PDF é lido pelos pedaços de texto na ordem em que foram escritos, não pela linha.
//!
//! O mesmo relatório em CSV (a exportação do Sisplan, com uma coluna por campo) dá as mesmas linhas que o PDF.
//!
//! O histórico da regra é a classe e o nome é a observação sem o " - AP NR:..."; o saldo é conferido linha a linha.

use super::{arred, dinheiro, erro, norm, val, Banco, Erro, Importado, Lanc, LinhaSistema};
use super::{JA_LANCADO, OK};
use chrono::NaiveDate;
use leitura::plumber::Caractere;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

/// Marca (`tipo`) das linhas que vieram deste relatório.
pub const TIPO: &str = "SISPLAN";
const TITULO: &str = "RELATORIO DE EXTRATO DO CONTA CORRENTE";
/// Classe das transferências entre bancos e cartões da própria empresa.
const TRANSFERENCIA: &str = "TRANSF ENTRE CONTAS";

/// Um pedaço de texto do PDF (uma célula do relatório).
#[derive(Debug, Clone, PartialEq)]
pub struct Pedaco {
    pub topo: f64,
    pub x0: f64,
    pub x1: f64,
    pub texto: String,
}

/// Junta os caracteres seguidos (na ordem em que o PDF escreve) nas células do relatório.
fn pedacos(cs: &[Caractere]) -> Vec<Pedaco> {
    let mut v: Vec<Pedaco> = Vec::new();
    for c in cs {
        if let Some(p) = v.last_mut() {
            if (p.topo - c.top).abs() < 0.5 && (c.x0 - p.x1).abs() < 1.0 {
                p.x1 = c.x1;
                p.texto.push_str(&c.texto);
                continue;
            }
        }
        v.push(Pedaco {
            topo: c.top,
            x0: c.x0,
            x1: c.x1,
            texto: c.texto.clone(),
        });
    }
    v
}

/// "1.234,56" (ou "-1.234,56") -> valor; outra coisa não é valor.
fn valor(t: &str) -> Option<f64> {
    let t = t.trim();
    let (inteiro, centavos) = t.strip_prefix('-').unwrap_or(t).rsplit_once(',')?;
    let digitos = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    (centavos.len() == 2 && digitos(centavos) && digitos(&inteiro.replace('.', "")))
        .then(|| arred(val(t)))
}

/// Um pedaço de uma coluna de valor, mesmo sem algum algarismo (",00", "1.23").
fn so_valor(t: &str) -> bool {
    t.trim()
        .chars()
        .all(|c| c.is_ascii_digit() || ".,-".contains(c))
}

/// Largura de um valor de milhões na fonte do relatório: os pedaços do mesmo valor ("1.23" e ",56") ficam nela.
const LARGURA_VALOR: f64 = 60.0;

/// O valor `v` pode ser o que sobrou escrito em `lido`: são os mesmos sinais, na mesma ordem, faltando um ou dois, ou
/// só o começo coberto ("21,43" de "3.421,43").
fn completa(lido: &str, v: f64) -> bool {
    let inteiro = dinheiro(v);
    if lido.trim().len() >= 4 && inteiro.len() > lido.trim().len() && inteiro.ends_with(lido.trim())
    {
        return true;
    }
    let mut falta = inteiro.chars();
    let faltam = inteiro.chars().count() as i64 - lido.trim().chars().count() as i64;
    (1..=2).contains(&faltam) && lido.trim().chars().all(|c| falta.any(|f| f == c))
}

/// O crédito e o débito da linha. A observação comprida passa por cima do valor e, onde os dois têm o mesmo algarismo
/// no mesmo lugar, o leitor de PDF fica só com um ("0,00" vira ",00"). Aí o valor sai do saldo da linha: só vale se
/// completa o que está escrito e se a linha fica com crédito ou débito, não os dois.
fn credito_e_debito(cred: &str, deb: &str, saldo: f64, s: f64) -> Option<(f64, f64)> {
    let (c, d) = (valor(cred), valor(deb));
    if let (Some(c), Some(d)) = (c, d) {
        if (arred(saldo + c - d) - s).abs() <= 0.004 {
            return Some((c, d));
        }
    }
    let mut achados = Vec::new();
    if let Some(d) = d {
        achados.push((
            arred(s - saldo + d),
            d,
            completa(cred, arred(s - saldo + d)),
        ));
    }
    if let Some(c) = c {
        achados.push((c, arred(saldo + c - s), completa(deb, arred(saldo + c - s))));
    }
    achados.retain(|(c, d, ok)| *ok && *c >= 0.0 && *d >= 0.0 && (*c == 0.0 || *d == 0.0));
    match achados[..] {
        [(c, d, _)] => Some((c, d)),
        _ => None,
    }
}

fn data(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.trim(), "%d/%m/%Y").ok()
}

/// O nome que acha a conta: a observação sem o número da AP ou da duplicata, sem o valor digitado no fim
/// ("DESCONTO DUPLICATAS BANCO 1.234,56") e sem o CPF depois do nome da pessoa; na transferência entre contas, também sem o comentário entre parênteses.
fn nome_da_observacao(obs: &str) -> String {
    let o = norm(obs);
    let corte = ["- AP NR:", "- DPL NR:"]
        .iter()
        .filter_map(|k| o.find(k))
        .min()
        .unwrap_or(o.len());
    let mut n = o[..corte].trim().to_string();
    if let Some((antes, fim)) = n.rsplit_once(' ') {
        let cpf = fim.len() == 11 && super::so_digitos(fim);
        if cpf || valor(fim).is_some() {
            n = antes.trim().to_string();
        }
    }
    if n.starts_with("TRANSF ") {
        if let Some(i) = n.find('(') {
            n = n[..i].trim().to_string();
        }
    }
    n
}

/// Lê as células do relatório (uma lista por página). `None` = não é o relatório do Sisplan.
pub fn ler_pedacos(arquivo: &str, paginas: &[Vec<Pedaco>]) -> Option<Result<Importado, Erro>> {
    paginas
        .iter()
        .take(1)
        .flatten()
        .any(|p| norm(&p.texto).starts_with(TITULO))
        .then(|| ler_relatorio(arquivo, paginas))
}

fn ler_relatorio(arquivo: &str, paginas: &[Vec<Pedaco>]) -> Result<Importado, Erro> {
    let mut banco = String::new();
    let (mut inicial, mut fim): (Option<f64>, Option<f64>) = (None, None);
    // início das colunas de texto e fim (à direita) das de valor
    let mut col: HashMap<String, (f64, f64)> = HashMap::new();
    let mut linhas: Vec<LinhaSistema> = Vec::new();
    let (mut saldo, mut sc, mut sd) = (0.0, 0.0, 0.0);
    let mut usados: HashMap<String, usize> = HashMap::new();
    for pagina in paginas {
        // as células da mesma altura, de cima para baixo
        let mut alturas: Vec<Vec<&Pedaco>> = Vec::new();
        let mut ps: Vec<&Pedaco> = pagina
            .iter()
            .filter(|p| !p.texto.trim().is_empty())
            .collect();
        ps.sort_by(|a, b| a.topo.total_cmp(&b.topo));
        for p in ps {
            match alturas.last_mut() {
                Some(l) if (l[0].topo - p.topo).abs() < 2.0 => l.push(p),
                _ => alturas.push(vec![p]),
            }
        }
        for mut l in alturas {
            l.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            let texto = |i: usize| norm(&l[i].texto);
            let da_direita = || l.iter().rev().find_map(|p| valor(&p.texto));
            if texto(0).starts_with("CONTA:") {
                if inicial.is_some() {
                    return erro("NÃO IMPORTADO: o relatório do Sisplan tem mais de uma conta. Tire um relatório por conta.");
                }
                let todo: Vec<String> = (0..l.len()).map(texto).collect();
                let todo = todo.join(" ");
                let nome = todo.trim_start_matches("CONTA:");
                banco = nome
                    .split("SALDO INICIAL")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                inicial = da_direita();
                saldo = inicial.unwrap_or(0.0);
                continue;
            }
            if l.iter().any(|p| norm(&p.texto).starts_with("SALDO FINAL")) {
                fim = da_direita();
                continue;
            }
            if texto(0).starts_with("DT. CONT") {
                for p in &l {
                    col.insert(norm(&p.texto), (p.x0, p.x1));
                }
                continue;
            }
            let Some(dt) = data(&l[0].texto) else {
                continue;
            };
            let pos = |k: &str| col.get(k).copied();
            let (Some(classe), Some(obs), Some(cred), Some(deb), Some(sal)) = (
                pos("CLASSE GERENCIAL"),
                pos("OBSERVACOES"),
                pos("CREDITO"),
                pos("DEBITO"),
                pos("SALDO"),
            ) else {
                // a data da emissão, no alto da página, antes do cabeçalho
                continue;
            };
            // a data da emissão também fica à direita, nas outras páginas
            if l[0].x0 > classe.0 {
                continue;
            }
            // os valores são alinhados à direita com o título da coluna
            let na_coluna = |p: &Pedaco, x: f64| {
                so_valor(&p.texto) && p.x0 > x - LARGURA_VALOR && p.x1 < x + 2.0
            };
            let no_fim = |x: f64| {
                l.iter()
                    .filter(|p| na_coluna(p, x))
                    .map(|p| p.texto.trim())
                    .collect::<String>()
            };
            let entre = |de: f64, ate: f64| {
                l.iter()
                    .skip(1)
                    .filter(|p| p.x0 >= de - 2.0 && p.x0 < ate - 2.0)
                    .map(|p| p.texto.trim())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let fim_cred = cred.1;
            let (cred, deb, s) = (no_fim(cred.1), no_fim(deb.1), valor(&no_fim(sal.1)));
            let Some(s) = s.filter(|_| !cred.is_empty() && !deb.is_empty()) else {
                return erro(format!(
                    "NÃO IMPORTADO: não consegui ler os valores da linha de {} ({}).",
                    dt.format("%d/%m/%Y"),
                    entre(obs.0, obs.0 + 5.0)
                ));
            };
            let Some((c, d)) = credito_e_debito(&cred, &deb, saldo, s) else {
                let (c, d) = (valor(&cred).unwrap_or(0.0), valor(&deb).unwrap_or(0.0));
                return erro(format!(
                    "NÃO IMPORTADO: o saldo não fecha na linha de {} ({}): calculado {}, no relatório {}.",
                    dt.format("%d/%m/%Y"),
                    entre(obs.0, obs.0 + 5.0),
                    dinheiro(arred(saldo + c - d)),
                    dinheiro(s)
                ));
            };
            saldo = s;
            sc += c;
            sd += d;
            let doc = norm(&entre(l[0].x1 + 2.0, classe.0));
            let historico = norm(&entre(classe.0, obs.0));
            // a observação pode vir em mais de um pedaço ("COBRANCA ESCRITURAL. " e o cliente), por cima dos valores
            let observacao = norm(
                &l.iter()
                    .skip(1)
                    .filter(|p| p.x0 >= obs.0 - 2.0 && p.x0 < fim_cred && !na_coluna(p, fim_cred))
                    .map(|p| p.texto.trim())
                    .filter(|t| t.chars().any(char::is_alphanumeric))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            // o documento se repete (parcelas da mesma nota, em dias diferentes ou não)
            let chave = format!("{}|{doc}|{}", dt.format("%Y%m%d"), arred(c - d));
            let n = usados.entry(chave.clone()).or_insert(0);
            *n += 1;
            let interno = if *n > 1 {
                format!("{chave}#{n}")
            } else {
                chave
            };
            linhas.push(LinhaSistema {
                banco: banco.clone(),
                e: String::new(),
                data: Some(dt),
                tipo: TIPO.into(),
                interno,
                doc,
                credito: c,
                debito: d,
                historico,
                contra: String::new(),
                chave_nome: nome_da_observacao(&observacao),
                nome: nome_da_observacao(&observacao),
                obs: observacao,
            });
        }
    }
    let (Some(si), Some(sf)) = (inicial, fim) else {
        return erro("NÃO IMPORTADO: relatório do Sisplan sem o Saldo Inicial ou o Saldo Final. O arquivo pode estar cortado.");
    };
    if (saldo - sf).abs() > 0.004 {
        return erro(format!(
            "NÃO IMPORTADO: o saldo não fecha. Saldo calculado {} / Saldo Final do relatório {}.",
            dinheiro(saldo),
            dinheiro(sf)
        ));
    }
    if linhas.is_empty() {
        return erro("NÃO IMPORTADO: nenhum lançamento encontrado.");
    }
    Ok(Importado {
        arquivo: arquivo.to_string(),
        linhas,
        saldo_inicial: si,
        saldo_final: sf,
        creditos: arred(sc),
        debitos: arred(sd),
        repetidos: 0,
        bancos: vec![banco.clone()],
        banco,
        avisos: Vec::new(),
        so_pagamentos: false,
        vendas: false,
    })
}

// ---------- CSV ----------

/// Largura da coluna Classe Gerencial no relatório, em milésimos da fonte: cabe "ALIMENTACAO/PASSAGEM/HOSPEDA" e não
/// cabe "JUROS DESCONTO/ANTECIPACAO DE".
const LARGURA_CLASSE: u32 = 18_300;

/// Largura da letra na fonte do relatório (Arial), em milésimos.
fn largura(c: char) -> u32 {
    match c {
        ' ' | '/' | '.' | ',' | ':' | 'I' => 278,
        '-' | '(' | ')' => 333,
        'J' => 500,
        'F' | 'T' | 'Z' => 611,
        'A' | 'B' | 'E' | 'K' | 'P' | 'S' | 'V' | 'X' | 'Y' | '&' => 667,
        'C' | 'D' | 'H' | 'N' | 'R' | 'U' => 722,
        'G' | 'O' | 'Q' => 778,
        'M' => 833,
        'W' => 944,
        _ => 556,
    }
}

/// A classe como sai na primeira linha do PDF, que é a que está nas regras das empresas e no histórico do TXT
/// ("TRANSF ENTRE CONTAS MESMA EMPRESA" -> "TRANSF ENTRE CONTAS MESMA").
fn primeira_linha(classe: &str) -> String {
    let (mut usado, mut espaco) = (0, None);
    for (i, c) in classe.char_indices() {
        if c == ' ' {
            espaco = Some(i);
        }
        usado += largura(c);
        if usado > LARGURA_CLASSE && c != ' ' {
            return classe[..espaco.unwrap_or(i)].trim_end().to_string();
        }
    }
    classe.to_string()
}

/// "3830,7", "1.234,56" ou "1,78813934326172E-9" (o zero do Sisplan) -> valor.
fn valor_csv(t: &str) -> Option<f64> {
    let t = t.trim();
    let t = if t.contains(',') {
        t.replace('.', "").replace(',', ".")
    } else {
        t.to_string()
    };
    t.parse::<f64>().ok().filter(|v| v.is_finite()).map(arred)
}

/// Lê o relatório exportado em CSV, com a data da DtCont (a do PDF) ou da DtLanc. `None` = é um CSV, mas não o do
/// Sisplan.
pub fn ler_csv(arquivo: &str, texto: &str, dt_lanc: bool) -> Option<Result<Importado, Erro>> {
    let regs = crate::rj::registros_csv_com(texto, ';');
    let titulos: Vec<String> = regs.first()?.iter().map(|t| norm(t)).collect();
    let mut col = [0; 11];
    for (c, nome) in col.iter_mut().zip([
        "LANCAMENTO",
        "NUMERO",
        "CONTA",
        "DESC_CONTA",
        "VALOR",
        "SALDO",
        if dt_lanc { "DTLANC" } else { "DTCONT" },
        "DESGRUPO",
        "OPERACAO",
        "SALDOINI",
        "OBS",
    ]) {
        *c = titulos.iter().position(|t| t == nome)?;
    }
    Some(ler_registros(arquivo, &regs, col))
}

fn ler_registros(arquivo: &str, regs: &[Vec<String>], col: [usize; 11]) -> Result<Importado, Erro> {
    let mut banco = String::new();
    let (mut inicial, mut saldo, mut sc, mut sd) = (0.0, 0.0, 0.0, 0.0);
    let mut linhas: Vec<LinhaSistema> = Vec::new();
    for (i, r) in regs.iter().enumerate().skip(1) {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let [lanc, numero, conta, desc, v, s, dt, classe, operacao, si, obs] =
            col.map(|c| r.get(c).map_or("", |t| t.trim()));
        let da_linha = norm(&format!("{conta} - {desc}"));
        let sinal = match operacao {
            "+" => Some(1.0),
            "-" => Some(-1.0),
            _ => None,
        };
        let (Some(dt), Some(v), Some(s), Some(si), Some(sinal)) =
            (data(dt), valor_csv(v), valor_csv(s), valor_csv(si), sinal)
        else {
            return erro(format!(
                "NÃO IMPORTADO: não consegui ler a data ou os valores da linha {} do CSV do Sisplan.",
                i + 1
            ));
        };
        if linhas.is_empty() {
            (banco, inicial, saldo) = (da_linha, si, si);
        } else if banco != da_linha {
            return erro("NÃO IMPORTADO: o relatório do Sisplan tem mais de uma conta. Tire um relatório por conta.");
        }
        let (c, d) = if sinal > 0.0 { (v, 0.0) } else { (0.0, v) };
        saldo = arred(saldo + c - d);
        let observacao = norm(obs);
        if (saldo - s).abs() > 0.004 {
            return erro(format!(
                "NÃO IMPORTADO: o saldo não fecha na linha de {} ({observacao}): calculado {}, no relatório {}.",
                dt.format("%d/%m/%Y"),
                dinheiro(saldo),
                dinheiro(s)
            ));
        }
        sc += c;
        sd += d;
        linhas.push(LinhaSistema {
            banco: banco.clone(),
            e: String::new(),
            data: Some(dt),
            tipo: TIPO.into(),
            interno: lanc.to_string(),
            doc: norm(numero),
            credito: c,
            debito: d,
            historico: primeira_linha(&norm(classe)),
            contra: String::new(),
            chave_nome: nome_da_observacao(&observacao),
            nome: nome_da_observacao(&observacao),
            obs: observacao,
        });
    }
    if linhas.is_empty() {
        return erro("NÃO IMPORTADO: nenhum lançamento encontrado.");
    }
    Ok(Importado {
        arquivo: arquivo.to_string(),
        linhas,
        saldo_inicial: inicial,
        saldo_final: saldo,
        creditos: arred(sc),
        debitos: arred(sd),
        repetidos: 0,
        bancos: vec![banco.clone()],
        banco,
        avisos: Vec::new(),
        so_pagamentos: false,
        vendas: false,
    })
}

/// O que já foi lido (a busca abre todos os PDF da pasta para cada banco): vale enquanto o arquivo não muda.
type Lidos = HashMap<(String, Option<SystemTime>), Option<Result<Importado, Erro>>>;
static LIDOS: Mutex<Option<Lidos>> = Mutex::new(None);

/// Lê o PDF ou o CSV. `None` = não é o relatório do Sisplan (o extrato do banco, uma fatura...).
pub fn ler_arquivo(arquivo: &str, dt_lanc: bool) -> Option<Result<Importado, Erro>> {
    if super::extensao(arquivo) == "csv" {
        return match std::fs::read(arquivo) {
            Err(e) => Some(erro(format!("{arquivo}: {e}"))),
            Ok(b) => {
                let texto = crate::rj::decodificar(&b).unwrap_or_else(|| super::decodificar(&b));
                ler_csv(arquivo, &texto, dt_lanc)
            }
        };
    }
    let quando = std::fs::metadata(arquivo).and_then(|m| m.modified()).ok();
    let chave = (arquivo.to_string(), quando);
    if let Some(r) = LIDOS
        .lock()
        .ok()
        .and_then(|l| l.as_ref().and_then(|m| m.get(&chave).cloned()))
    {
        return r;
    }
    let r = match leitura::pdf::caracteres(Path::new(arquivo), true) {
        // erro de leitura não fica guardado (o arquivo pode estar aberto ou sendo copiado)
        Err(e) => return Some(erro(format!("{arquivo}: {e}"))),
        Ok(ps) => {
            let ps: Vec<Vec<Pedaco>> = ps.iter().map(|p| pedacos(p)).collect();
            ler_pedacos(arquivo, &ps)
        }
    };
    if let Ok(mut l) = LIDOS.lock() {
        l.get_or_insert_with(HashMap::new).insert(chave, r.clone());
    }
    r
}

/// A conta do relatório é a do cadastro. O PDF corta a descrição comprida, que no CSV vem inteira ("... - EMPRESA
/// MODELO" e "... - EMPRESA MODELO MICROEMP"): vale também quando uma é o começo da outra.
pub(super) fn mesma_conta(a: &str, b: &str) -> bool {
    let (curta, longa) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    longa
        .strip_prefix(curta)
        .is_some_and(|resto| resto.is_empty() || (curta.contains(" - ") && resto.starts_with(' ')))
}

/// O relatório tem lançamento do mês (`comp` = "MM/AAAA").
pub(super) fn do_mes(i: &Importado, comp: &str) -> bool {
    i.linhas
        .iter()
        .filter_map(|l| l.data)
        .any(|d| d.format("%m/%Y").to_string() == comp)
}

/// O relatório é da conta do banco escolhido (o `sistema` do `bancos.json` = a linha "Conta:" do relatório).
pub fn importar(arquivo: &str, banco: Option<&Banco>) -> Result<Importado, Erro> {
    let i = ler_arquivo(arquivo, banco.is_some_and(|b| b.dt_lanc)).unwrap_or_else(|| {
        erro("NÃO IMPORTADO: o arquivo não é o Relatório de Extrato do Conta Corrente do Sisplan.")
    })?;
    if let Some(b) = banco {
        let esperado = norm(&b.sistema);
        if !esperado.is_empty() && !mesma_conta(&i.banco, &esperado) {
            return erro(format!(
                "NÃO IMPORTADO: o banco escolhido é o {} ({}) e o arquivo tem a conta {}.",
                b.banco, b.sistema, i.banco
            ));
        }
    }
    Ok(i)
}

/// O cliente que pagou a duplicata descontada: a observação do relatório do fundo sem o "COBRANCA ESCRITURAL.".
pub fn cliente(nome: &str) -> String {
    nome.strip_prefix("COBRANCA ESCRITURAL.")
        .unwrap_or(nome)
        .trim()
        .to_string()
}

/// O que muda no lançamento deste relatório depois de achada a conta: o histórico como o escritório já importava
/// ("PGTO {observação} {classe}") e a transferência que tem a própria conta como contrapartida. Esta aparece nos
/// dois relatórios (o banco que recebeu e o cartão de onde saiu) e já sai no TXT do outro. No fundo de desconto, toda
/// transferência já saiu no TXT do banco (o desconto que entrou e a recompra que foi paga).
pub fn ajustar(l: &mut Lanc, banco: &Banco) {
    let p = if l.credito > 0.0 { "RCTO" } else { "PGTO" };
    l.texto = [p, &l.obs, &l.historico]
        .iter()
        .filter(|t| !t.is_empty())
        .map(|t| t.replace(';', ","))
        .collect::<Vec<_>>()
        .join(" ");
    if banco.desconto {
        if l.historico.starts_with(TRANSFERENCIA) {
            l.situacao = JA_LANCADO.into();
        }
        return;
    }
    let zeros = |s: &str| norm(s).trim_start_matches('0').to_string();
    if l.situacao != OK
        && !l.conta.is_empty()
        && l.historico.starts_with(TRANSFERENCIA)
        && zeros(&l.conta) == zeros(&banco.contabil)
    {
        l.situacao = JA_LANCADO.into();
    }
}
