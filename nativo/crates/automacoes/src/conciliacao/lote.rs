//! Conciliação em lote: todas as contas bancárias da empresa de uma vez. Para cada banco do
//! `bancos.json` acha o extrato do mês pelo padrão do cadastro, acha a conta dele no razão (um ou mais arquivos,
//! achados na pasta do mês pelo nome "razão") e roda a mesma comparação dia a dia da tela de uma conta
//! (`comparar`). O saldo do extrato no fim do mês fica no `conciliacao_bancaria_historico.json`, de onde a
//! Revisão do Balancete o leva para a aba Bancos, sem digitar.
//!
//! Só existe em Rust (a `conciliacao_bancaria.py` continua de uma conta por vez): não entra no teste de paridade,
//! os testes ficam aqui embaixo.

use super::{
    arquivos_do_mes, brl, comparar, conta_do_banco, extrato_do_mes, norm, resumo, so_digitos,
    Conta, Cor, Erro, Extrato, Linha, Razao, TOL,
};
use crate::balancete;
use crate::caminho;
use chrono::NaiveDate;
use nucleo::cadastro;
use nucleo::py::{texto_ou_vazio, verdadeiro};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// O histórico da conciliação em lote, na pasta da automação: `{empresa: {"MM/AAAA": {...}}}`.
pub const HISTORICO: &str = "conciliacao_bancaria_historico.json";

/// O resultado de um banco do cadastro.
#[derive(Debug, Clone, PartialEq)]
pub struct Banco {
    /// posição em `bancos` da configuração (o combo "Banco do cadastro" da tela de uma conta)
    pub indice: usize,
    /// "SICOOB 95.678-9"
    pub nome: String,
    /// número da conta no banco, como está no cadastro
    pub conta: String,
    /// código contábil: o do cadastro, senão o da conta achada no razão
    pub contabil: String,
    pub arquivos: Vec<String>,
    pub extrato: Option<Extrato>,
    /// posição da conta no razão juntado
    pub conta_razao: Option<usize>,
    pub linhas: Vec<Linha>,
    pub saldo_extrato: Option<f64>,
    pub saldo_razao: Option<f64>,
    /// o que impediu de comparar (sem extrato, extrato ilegível, conta fora do razão)
    pub falta: Option<String>,
}

impl Banco {
    pub fn diferenca(&self) -> Option<f64> {
        match (self.saldo_extrato, self.saldo_razao) {
            (Some(e), Some(r)) if !self.linhas.is_empty() => Some(crate::comum::round2(r - e)),
            _ => None,
        }
    }

    /// Dias em que a diferença mudou (sem contar o saldo anterior).
    pub fn dias_divergentes(&self) -> usize {
        self.linhas
            .iter()
            .filter(|l| l.mudou && l.data.is_some())
            .count()
    }

    /// Batendo, diferença que vem de antes do mês (só o saldo anterior difere), divergente ou incompleto.
    pub fn cor(&self) -> Cor {
        if self.falta.is_some() || self.linhas.is_empty() {
            Cor::Arrasta
        } else if self.dias_divergentes() > 0 {
            Cor::Erro
        } else if self.linhas.iter().any(|l| l.mudou) {
            Cor::Arrasta
        } else {
            Cor::Ok
        }
    }

    pub fn situacao(&self) -> String {
        if let Some(f) = &self.falta {
            return f.clone();
        }
        if self.dias_divergentes() == 0 && self.linhas.iter().any(|l| l.mudou) {
            return format!(
                "Diferença de {} vem de antes do mês (saldo anterior); nenhuma divergência nova",
                brl(self.linhas[0].dif)
            );
        }
        resumo(&self.linhas)
    }
}

/// Último dia da competência "MM/AAAA".
pub fn fim_do_mes(comp: &str) -> Option<NaiveDate> {
    let m: u32 = comp.get(..2)?.parse().ok()?;
    let a: i32 = comp.get(3..)?.parse().ok()?;
    let (a2, m2) = if m == 12 { (a + 1, 1) } else { (a, m + 1) };
    NaiveDate::from_ymd_opt(a2, m2, 1)?.pred_opt()
}

/// (extrato, razão) no fim do dia `fim`: a última linha até ele (a primeira é o saldo anterior).
pub fn saldos_no_fim(linhas: &[Linha], fim: NaiveDate) -> Option<(f64, f64)> {
    linhas
        .iter()
        .take_while(|l| l.data.is_none_or(|d| d <= fim))
        .last()
        .map(|l| (l.ext, l.raz))
}

/// Os razões (`.xls`/`.xlsx` com "razão" no nome) dentro da pasta do mês, do mais novo para o mais velho.
pub fn razoes_do_mes(pasta: &str, comp: &str) -> Result<Vec<String>, Erro> {
    let (m, a) = (&comp[..2], &comp[3..]);
    let mes = caminho::juntar(pasta, &[a, &format!("{m}-{a}")]);
    if !Path::new(&mes).is_dir() {
        return Err(Erro(format!("Pasta do mês não encontrada:\n{mes}")));
    }
    let mut achados = Vec::new();
    procurar_razoes(Path::new(&mes), 0, &mut achados);
    achados.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(achados.into_iter().map(|(p, _)| p).collect())
}

fn procurar_razoes(pasta: &Path, nivel: usize, saida: &mut Vec<(String, std::time::SystemTime)>) {
    let Ok(itens) = std::fs::read_dir(pasta) else {
        return;
    };
    for d in itens.flatten() {
        let p = d.path();
        let nome = d.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if nivel < 4 {
                procurar_razoes(&p, nivel + 1, saida);
            }
            continue;
        }
        let n = norm(&nome);
        if n.starts_with("~$") || !n.contains("razao") {
            continue;
        }
        if n.ends_with(".xls") || n.ends_with(".xlsx") {
            let quando = d
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            saida.push((p.display().to_string(), quando));
        }
    }
}

/// Junta as contas de vários razões; conta repetida (mesmo nome) vale a do primeiro (o mais novo).
pub fn juntar_razoes(razoes: Vec<Razao>) -> Razao {
    let mut junto = Razao {
        info: Vec::new(),
        contas: Vec::new(),
    };
    for r in razoes {
        if junto.info.is_empty() {
            junto.info = r.info;
        }
        for c in r.contas {
            if !junto.contas.iter().any(|j| j.nome == c.nome) {
                junto.contas.push(c);
            }
        }
    }
    junto
}

fn nome_do_banco(b: &Value) -> String {
    format!(
        "{} {}",
        texto_ou_vazio(b.get("banco")),
        texto_ou_vazio(b.get("conta"))
    )
    .trim()
    .to_string()
}

/// Os arquivos do extrato do banco no mês: vários OFX valem (um por dia); Excel, só um.
fn extrato_do_banco(pasta: &str, comp: &str, padrao: &str) -> Result<Vec<String>, Erro> {
    let ps = arquivos_do_mes(pasta, comp, padrao)?;
    let todos_ofx = ps.iter().all(|p| p.to_lowercase().ends_with(".ofx"));
    if ps.is_empty() || (ps.len() > 1 && !todos_ofx) {
        // a mesma mensagem da tela de uma conta
        return extrato_do_mes(pasta, comp, padrao).map(|p| vec![p]);
    }
    Ok(ps)
}

/// O que a conciliação em lote de um mês leu e achou.
pub struct ConciliadoMes {
    pub bancos: Vec<Banco>,
    pub razao: Option<Razao>,
    /// os razões que entraram
    pub usados: Vec<String>,
    /// o que vale contar no registro (razão usado, razão faltando, arquivo que não abriu)
    pub notas: Vec<String>,
}

/// A conciliação em lote do mês inteiro: acha os razões na pasta do mês (ou usa os de `texto_razao`, separados por
/// ";"), lê e junta, e concilia todos os bancos. É o "Conciliar todas" da tela e a parte da conciliação no
/// "Fechar o mês em lote". Não grava nada.
pub fn conciliar_mes(cfg: &Value, comp: &str, texto_razao: &str) -> ConciliadoMes {
    let pasta = texto_ou_vazio(cfg.get("pasta"));
    let mut notas = Vec::new();
    let caminhos: Vec<String> = if texto_razao.trim().is_empty() {
        match razoes_do_mes(&pasta, comp) {
            Ok(ps) if ps.is_empty() => {
                notas.push("Nenhum razão na pasta do mês (arquivo Excel com \"razão\" no nome): só o saldo do extrato.".into());
                ps
            }
            Ok(ps) => ps,
            Err(e) => {
                notas.push(e.0.replace('\n', " "));
                Vec::new()
            }
        }
    } else {
        texto_razao
            .split(';')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    };
    let (mut lidos, mut usados) = (Vec::new(), Vec::new());
    for p in &caminhos {
        match super::ler_razao(p) {
            Ok(r) if !r.contas.is_empty() => {
                lidos.push(r);
                usados.push(p.clone());
            }
            Ok(_) => notas.push(format!("{}: nenhum lançamento", caminho::nome(p))),
            Err(e) => notas.push(format!("{}: {e}", caminho::nome(p))),
        }
    }
    let razao = (!lidos.is_empty()).then(|| juntar_razoes(lidos));
    let bancos = conciliar_todas(cfg, comp, razao.as_ref(), &|ps| super::ler_extrato(ps));
    if let Some(r) = &razao {
        notas.insert(
            0,
            format!(
                "Razão: {} ({} conta(s))",
                usados
                    .iter()
                    .map(|p| caminho::nome(p))
                    .collect::<Vec<_>>()
                    .join(", "),
                r.contas.len()
            ),
        );
    }
    ConciliadoMes {
        bancos,
        razao,
        usados,
        notas,
    }
}

/// Concilia todos os bancos da configuração da empresa (o adaptador do cadastro: `pasta`, `bancos`) na
/// competência, contra o razão juntado (`None` = sem razão: só o saldo do extrato). `ler` lê o extrato
/// (`ler_extrato`; o teste troca).
pub fn conciliar_todas(
    cfg: &Value,
    comp: &str,
    razao: Option<&Razao>,
    ler: &dyn Fn(&[String]) -> Result<Extrato, Erro>,
) -> Vec<Banco> {
    let pasta = texto_ou_vazio(cfg.get("pasta"));
    let fim = fim_do_mes(comp);
    let bancos = cfg["bancos"].as_array().cloned().unwrap_or_default();
    let vazia = Conta {
        nome: String::new(),
        saldo_anterior: 0.0,
        movs: Vec::new(),
    };
    bancos
        .iter()
        .enumerate()
        .map(|(indice, b)| {
            let contabil = if verdadeiro(b.get("contabil")) {
                texto_ou_vazio(b.get("contabil")).trim().to_string()
            } else {
                String::new()
            };
            let mut r = Banco {
                indice,
                nome: nome_do_banco(b),
                conta: texto_ou_vazio(b.get("conta")),
                contabil,
                arquivos: Vec::new(),
                extrato: None,
                conta_razao: None,
                linhas: Vec::new(),
                saldo_extrato: None,
                saldo_razao: None,
                falta: None,
            };
            if let Some(rz) = razao {
                r.conta_razao = conta_do_banco(&rz.contas, b);
                if let (Some(i), true) = (r.conta_razao, r.contabil.is_empty()) {
                    r.contabil = rz.contas[i]
                        .nome
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_string();
                }
            }
            let padrao = texto_ou_vazio(b.get("arquivo"));
            match extrato_do_banco(&pasta, comp, &padrao) {
                Err(e) => r.falta = Some(e.0.replace('\n', " ")),
                Ok(ps) => {
                    r.arquivos = ps;
                    match ler(&r.arquivos) {
                        Err(e) => r.falta = Some(format!("Não consegui ler o extrato: {e}")),
                        Ok(o) => r.extrato = Some(o),
                    }
                }
            }
            let Some(o) = &r.extrato else {
                return r;
            };
            // saldo do extrato mesmo sem o razão (vai para o Balancete)
            let so_extrato = comparar(o, &vazia).0;
            r.saldo_extrato = fim.and_then(|f| saldos_no_fim(&so_extrato, f)).map(|s| s.0);
            match (razao, r.conta_razao) {
                (None, _) => r.falta = Some("Sem razão: só o saldo do extrato".into()),
                (Some(_), None) => {
                    r.falta = Some(format!(
                        "Conta não achada no razão (conta contábil {}, número {})",
                        if r.contabil.is_empty() {
                            "?"
                        } else {
                            &r.contabil
                        },
                        if r.conta.is_empty() { "?" } else { &r.conta }
                    ))
                }
                (Some(rz), Some(i)) => {
                    // só até o fim do mês: o que o extrato ou o razão já têm do mês seguinte não é divergência
                    r.linhas = comparar(o, &rz.contas[i]).0;
                    if let Some(f) = fim {
                        r.linhas.retain(|l| l.data.is_none_or(|d| d <= f));
                    }
                    if let Some((e, z)) = fim.and_then(|f| saldos_no_fim(&r.linhas, f)) {
                        r.saldo_extrato = Some(e);
                        r.saldo_razao = Some(z);
                    }
                }
            }
            r
        })
        .collect()
}

/// "3 conta(s): 1 batendo, 1 com divergência, 1 incompleta".
pub fn resumo_lote(bancos: &[Banco]) -> String {
    let n = |c: &dyn Fn(&Banco) -> bool| bancos.iter().filter(|b| c(b)).count();
    let ok = n(&|b| b.cor() == Cor::Ok);
    let div = n(&|b| b.cor() == Cor::Erro);
    let antes = n(&|b| b.falta.is_none() && !b.linhas.is_empty() && b.cor() == Cor::Arrasta);
    let falta = n(&|b| b.falta.is_some() || b.linhas.is_empty());
    let mut partes = vec![format!("{ok} batendo")];
    if div > 0 {
        partes.push(format!("{div} com divergência"));
    }
    if antes > 0 {
        partes.push(format!("{antes} com diferença de antes"));
    }
    if falta > 0 {
        partes.push(format!("{falta} incompleta(s)"));
    }
    format!("{} conta(s): {}", bancos.len(), partes.join(", "))
}

fn valor(v: Option<f64>) -> String {
    v.map(brl).unwrap_or_default()
}

/// Linhas da tabela das contas: (cor, valores).
pub fn linhas_lote(bancos: &[Banco]) -> Vec<(Cor, [String; 8])> {
    bancos
        .iter()
        .map(|b| {
            let arquivo = match b.arquivos.len() {
                0 => String::new(),
                1 => caminho::nome(&b.arquivos[0]).to_string(),
                n => format!("{n} OFX"),
            };
            let dif = match b.diferenca() {
                Some(d) if d.abs() <= TOL => "OK".to_string(),
                d => valor(d),
            };
            (
                b.cor(),
                [
                    b.nome.clone(),
                    b.contabil.clone(),
                    arquivo,
                    valor(b.saldo_extrato),
                    valor(b.saldo_razao),
                    dif,
                    if b.linhas.is_empty() {
                        String::new()
                    } else {
                        b.dias_divergentes().to_string()
                    },
                    b.situacao(),
                ],
            )
        })
        .collect()
}

/// A chave da empresa no histórico: a que já existe com o mesmo nome (sem acento e maiúsculas), senão a pedida.
fn chave_empresa(hist: &Value, empresa: &str) -> String {
    let k = cadastro::chave(empresa);
    hist.as_object()
        .and_then(|m| m.keys().find(|e| cadastro::chave(e) == k).cloned())
        .unwrap_or_else(|| empresa.to_string())
}

/// Grava o resultado da competência no histórico (o saldo do extrato de cada banco vai para o Balancete).
pub fn gravar_historico(
    hist: &mut Value,
    arq: &Path,
    empresa: &str,
    comp: &str,
    bancos: &[Banco],
    agora: &str,
) -> Result<(), Erro> {
    if !hist.is_object() {
        *hist = json!({});
    }
    let chave = chave_empresa(hist, empresa);
    let d = hist
        .as_object_mut()
        .unwrap()
        .entry(chave)
        .or_insert_with(|| json!({}));
    if !d.is_object() {
        *d = json!({});
    }
    let lista: Vec<Value> = bancos
        .iter()
        .map(|b| {
            json!({
                "banco": b.nome,
                "conta": b.conta,
                "contabil": b.contabil,
                "saldo_extrato": b.saldo_extrato,
                "saldo_razao": b.saldo_razao,
                "diferenca": b.diferenca(),
                "dias_divergentes": b.dias_divergentes(),
                "situacao": b.situacao(),
            })
        })
        .collect();
    d.as_object_mut().unwrap().insert(
        comp.to_string(),
        json!({"conciliado_em": agora, "bancos": lista}),
    );
    nucleo::json::gravar(arq, hist).map_err(|e| {
        Erro(format!(
            "Não consegui gravar o histórico:\n{}\n{e}",
            arq.display()
        ))
    })
}

/// O histórico da conciliação a partir da pasta de qualquer automação (a Revisão do Balancete): raiz das
/// automações + pasta da Conciliação Bancária no catálogo.
pub fn historico_da_raiz(base: &Path) -> Option<PathBuf> {
    let raiz = base.ancestors().find(|p| nucleo::raiz::e_raiz(p))?;
    let aut = nucleo::central::padrao().get("conciliacao_bancaria")?;
    Some(nucleo::central::pasta_da(raiz, aut).join(HISTORICO))
}

/// Um saldo de extrato guardado pela conciliação em lote.
#[derive(Debug, Clone, PartialEq)]
pub struct SaldoGuardado {
    pub banco: String,
    pub conta: String,
    pub contabil: String,
    pub saldo: f64,
}

/// Os saldos do extrato da empresa na competência e quando foram conciliados.
pub fn saldos_guardados(hist: &Value, empresa: &str, comp: &str) -> (Vec<SaldoGuardado>, String) {
    let chave = chave_empresa(hist, empresa);
    let Some(mes) = hist.get(&chave).and_then(|e| e.get(comp)) else {
        return (Vec::new(), String::new());
    };
    let saldos = mes["bancos"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|b| {
                    Some(SaldoGuardado {
                        banco: texto_ou_vazio(b.get("banco")),
                        conta: texto_ou_vazio(b.get("conta")),
                        contabil: texto_ou_vazio(b.get("contabil")),
                        saldo: b.get("saldo_extrato")?.as_f64()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (saldos, texto_ou_vazio(mes.get("conciliado_em")))
}

/// Os saldos guardados nas contas de banco do balancete: pelo código contábil e, sem ele, pelo número da conta
/// na descrição (só se uma conta casar). Devolve {código: saldo} e os bancos que não acharam conta.
pub fn extratos_no_balancete(
    contas: &[&balancete::Conta],
    saldos: &[SaldoGuardado],
) -> (BTreeMap<String, f64>, Vec<String>) {
    let (mut achados, mut sem_conta) = (BTreeMap::new(), Vec::new());
    for s in saldos {
        let mut conta = contas
            .iter()
            .find(|c| !s.contabil.is_empty() && c.codigo == s.contabil);
        let num = so_digitos(&s.conta);
        if conta.is_none() && num.len() >= 4 {
            let casam: Vec<_> = contas
                .iter()
                .filter(|c| so_digitos(&c.descricao).contains(&num))
                .collect();
            if casam.len() == 1 {
                conta = Some(casam[0]);
            }
        }
        match conta {
            Some(c) => {
                achados.insert(c.codigo.clone(), s.saldo);
            }
            None => sem_conta.push(s.banco.clone()),
        }
    }
    (achados, sem_conta)
}

#[cfg(test)]
mod testes {
    use super::super::Mov;
    use super::*;

    fn d(dia: u32, mes: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, mes, dia).unwrap()
    }

    fn mov(data: NaiveDate, valor: f64, hist: &str) -> Mov {
        Mov {
            data,
            valor,
            historico: hist.into(),
            doc: String::new(),
            saldo: None,
            cpart: String::new(),
        }
    }

    fn extrato(conta: &str, anterior: f64, movs: Vec<Mov>) -> Extrato {
        let total: f64 = movs.iter().map(|m| m.valor).sum();
        Extrato {
            banco: "BANCO".into(),
            conta: conta.into(),
            data_saldo: movs.last().map(|m| m.data).unwrap_or(d(1, 8)),
            movs,
            saldo_final: anterior + total,
            depois: 0.0,
            saldo_anterior: anterior,
            saldos_dia: None,
            outros_saldos: Vec::new(),
        }
    }

    /// Pasta da empresa em /tmp com os extratos do mês (só o nome importa: o leitor é de mentira).
    fn pasta(nome: &str, arquivos: &[&str]) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lote_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        let mes = p.join("2026").join("08-2026").join("EXTRATOS");
        std::fs::create_dir_all(&mes).unwrap();
        for a in arquivos {
            std::fs::write(mes.join(a), "x").unwrap();
        }
        p
    }

    fn cfg(p: &Path) -> Value {
        json!({
            "pasta": p.display().to_string(),
            "bancos": [
                {"banco": "SICOOB", "conta": "95.678-9", "contabil": "13", "arquivo": "EXTRATOS\\*95678*.ofx"},
                {"banco": "SICOOB", "conta": "97.345-7", "contabil": "", "arquivo": "EXTRATOS\\*97345*.ofx"},
                {"banco": "ITAU", "conta": "1234", "contabil": "11", "arquivo": "EXTRATOS\\*Itau*.ofx"},
                {"banco": "SAFRA", "conta": "999", "contabil": "20", "arquivo": "EXTRATOS\\*Safra*.ofx"},
            ]
        })
    }

    fn razao() -> Razao {
        let conta = |nome: &str, ant: f64, movs: Vec<Mov>| Conta {
            nome: nome.into(),
            saldo_anterior: ant,
            movs,
        };
        Razao {
            info: Vec::new(),
            contas: vec![
                // batendo
                conta(
                    "13 1.1.1.02.00014 BANCO SICOOB C/C 95678-9",
                    100.0,
                    vec![mov(d(3, 8), 50.0, "REC"), mov(d(10, 8), -30.0, "PAG")],
                ),
                // falta um lançamento no dia 20
                conta(
                    "41 1.1.1.02.00015 BANCO SICOOB C/C 97345-7",
                    0.0,
                    vec![mov(d(5, 8), 200.0, "REC")],
                ),
                // diferença que vem de antes
                conta(
                    "11 1.1.1.02.00001 BANCO ITAU",
                    441.82,
                    vec![mov(d(4, 8), 10.0, "X")],
                ),
            ],
        }
    }

    fn ler(ps: &[String]) -> Result<Extrato, Erro> {
        let n = ps[0].to_lowercase();
        if n.contains("95678") {
            Ok(extrato(
                "95678",
                100.0,
                vec![
                    mov(d(3, 8), 50.0, "REC"),
                    mov(d(10, 8), -30.0, "PAG"),
                    // depois do mês: não entra no saldo do fim de agosto
                    mov(d(2, 9), 1000.0, "SET"),
                ],
            ))
        } else if n.contains("97345") {
            Ok(extrato(
                "97345",
                0.0,
                vec![mov(d(5, 8), 200.0, "REC"), mov(d(20, 8), -15.5, "TARIFA")],
            ))
        } else if n.contains("itau") {
            Ok(extrato("1234", 0.0, vec![mov(d(4, 8), 10.0, "X")]))
        } else {
            Err(Erro("ilegível".into()))
        }
    }

    #[test]
    fn fim_do_mes_e_saldo_no_fim() {
        assert_eq!(
            fim_do_mes("02/2028"),
            Some(NaiveDate::from_ymd_opt(2028, 2, 29).unwrap())
        );
        assert_eq!(fim_do_mes("12/2026"), Some(d(31, 12)));
        assert_eq!(fim_do_mes("13/2026"), None);
    }

    #[test]
    fn concilia_todos_os_bancos() {
        let p = pasta(
            "todos",
            &[
                "Sicoob 95678.ofx",
                "Sicoob 97345.ofx",
                "Itau 01.ofx",
                "Itau 02.ofx",
            ],
        );
        let rz = razao();
        let bs = conciliar_todas(&cfg(&p), "08/2026", Some(&rz), &ler);
        assert_eq!(bs.len(), 4);

        let b = &bs[0];
        assert_eq!(b.cor(), Cor::Ok);
        assert_eq!(
            b.saldo_extrato,
            Some(120.0),
            "o lançamento de setembro fica fora"
        );
        assert_eq!(b.saldo_razao, Some(120.0));
        assert_eq!(b.diferenca(), Some(0.0));

        // sem código no cadastro: achada pelo número e o código vem do razão
        let b = &bs[1];
        assert_eq!(b.contabil, "41");
        assert_eq!(b.cor(), Cor::Erro);
        assert_eq!(b.dias_divergentes(), 1);
        assert_eq!(b.diferenca(), Some(15.5));
        assert!(b.situacao().contains("20/08/2026"), "{}", b.situacao());

        let b = &bs[2];
        assert_eq!(b.arquivos.len(), 2);
        assert_eq!(b.cor(), Cor::Arrasta);
        assert_eq!(b.dias_divergentes(), 0);
        assert!(b.situacao().contains("vem de antes"), "{}", b.situacao());

        let b = &bs[3];
        assert!(
            b.falta.as_deref().unwrap().starts_with("Nenhum extrato"),
            "{:?}",
            b.falta
        );
        assert_eq!(b.saldo_extrato, None);

        assert_eq!(
            resumo_lote(&bs),
            "4 conta(s): 1 batendo, 1 com divergência, 1 com diferença de antes, 1 incompleta(s)"
        );
        let linhas = linhas_lote(&bs);
        assert_eq!(linhas[0].1[5], "OK");
        assert_eq!(linhas[1].1[5], "15,50");
        assert_eq!(linhas[2].1[2], "2 OFX");
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn sem_razao_guarda_so_o_saldo_do_extrato() {
        let p = pasta("sem_razao", &["Sicoob 95678.ofx"]);
        let bs = conciliar_todas(&cfg(&p), "08/2026", None, &ler);
        assert_eq!(bs[0].saldo_extrato, Some(120.0));
        assert_eq!(bs[0].saldo_razao, None);
        assert_eq!(
            bs[0].falta.as_deref(),
            Some("Sem razão: só o saldo do extrato")
        );
        // conta fora do razão
        let rz = Razao {
            info: Vec::new(),
            contas: Vec::new(),
        };
        let bs = conciliar_todas(&cfg(&p), "08/2026", Some(&rz), &ler);
        assert!(bs[0]
            .falta
            .as_deref()
            .unwrap()
            .contains("conta contábil 13"));
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn excel_repetido_pede_para_deixar_um() {
        let p = pasta("excel", &["Sicoob 95678 a.xlsx", "Sicoob 95678 b.xlsx"]);
        let c = json!({"pasta": p.display().to_string(), "bancos": [
            {"banco": "SICOOB", "conta": "95.678-9", "contabil": "13", "arquivo": "EXTRATOS\\*95678*.xls*"}
        ]});
        let bs = conciliar_todas(&c, "08/2026", None, &ler);
        assert!(bs[0]
            .falta
            .as_deref()
            .unwrap()
            .starts_with("Mais de um extrato"));
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn acha_e_junta_os_razoes_do_mes() {
        let p = pasta("razoes", &[]);
        let mes = p.join("2026").join("08-2026");
        std::fs::create_dir_all(mes.join("FOLHA").join("MATRIZ")).unwrap();
        std::fs::write(mes.join("FOLHA").join("MATRIZ").join("Razão.xls"), "x").unwrap();
        std::fs::write(mes.join("razao bancos.xlsx"), "x").unwrap();
        std::fs::write(mes.join("~$razao bancos.xlsx"), "x").unwrap();
        std::fs::write(mes.join("balancete.pdf"), "x").unwrap();
        let achados = razoes_do_mes(&p.display().to_string(), "08/2026").unwrap();
        assert_eq!(achados.len(), 2, "{achados:?}");
        assert!(razoes_do_mes(&p.display().to_string(), "09/2026").is_err());

        let um = razao();
        let mut outro = razao();
        outro.contas[0].saldo_anterior = 0.0;
        outro.contas.push(Conta {
            nome: "9 BANCO BRADESCO".into(),
            saldo_anterior: 0.0,
            movs: Vec::new(),
        });
        let j = juntar_razoes(vec![um, outro]);
        assert_eq!(j.contas.len(), 4);
        assert_eq!(
            j.contas[0].saldo_anterior, 100.0,
            "vale a do primeiro (mais novo)"
        );
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn historico_leva_o_saldo_para_o_balancete() {
        let p = pasta(
            "hist",
            &["Sicoob 95678.ofx", "Sicoob 97345.ofx", "Itau 01.ofx"],
        );
        let rz = razao();
        let bs = conciliar_todas(&cfg(&p), "08/2026", Some(&rz), &ler);
        let arq = p.join(HISTORICO);
        let mut hist = json!({"Cd Produtos": {"07/2026": {"conciliado_em": "x", "bancos": []}}});
        gravar_historico(
            &mut hist,
            &arq,
            "CD PRODUTOS",
            "08/2026",
            &bs,
            "05/12/2026 10:00",
        )
        .unwrap();
        let lido: Value = serde_json::from_str(&std::fs::read_to_string(&arq).unwrap()).unwrap();
        assert!(
            lido["Cd Produtos"]["07/2026"].is_object(),
            "a chave da empresa é a que já existia"
        );
        assert_eq!(
            lido["Cd Produtos"]["08/2026"]["bancos"][0]["saldo_extrato"],
            json!(120.0)
        );
        assert_eq!(
            lido["Cd Produtos"]["08/2026"]["bancos"][3]["saldo_extrato"],
            Value::Null
        );

        let (saldos, quando) = saldos_guardados(&lido, "Cd Produtos", "08/2026");
        assert_eq!(quando, "05/12/2026 10:00");
        assert_eq!(saldos.len(), 3, "o Safra sem extrato não vai");
        assert_eq!(
            saldos_guardados(&lido, "Cd Produtos", "09/2026").0,
            Vec::new()
        );

        let conta = |codigo: &str, descricao: &str| balancete::Conta {
            codigo: codigo.into(),
            classificacao: "1.1.1.02".into(),
            descricao: descricao.into(),
            saldo_anterior: (0.0, String::new()),
            debito: 0.0,
            credito: 0.0,
            saldo_atual: (0.0, String::new()),
            analitica: true,
        };
        let contas = [
            conta("13", "BANCO SICOOB C/C 95678-9"),
            conta("77", "BANCO SICOOB C/C 97345-7"),
            conta("12", "BANCO ITAU 9999"),
        ];
        let refs: Vec<&balancete::Conta> = contas.iter().collect();
        // o 97.345-7 veio com o código 41 do razão, mas no balancete é 77: casa pelo número da conta
        let mut saldos = saldos;
        saldos[1].contabil = "".into();
        let (ext, sem) = extratos_no_balancete(&refs, &saldos);
        assert_eq!(ext.get("13"), Some(&120.0));
        assert_eq!(ext.get("77"), Some(&184.5));
        assert_eq!(sem, vec!["ITAU 1234".to_string()]);
        let _ = std::fs::remove_dir_all(&p);
    }
}
