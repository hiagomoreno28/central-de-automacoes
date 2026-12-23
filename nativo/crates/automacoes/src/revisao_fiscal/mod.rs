//! Revisão Fiscal × Balancete: confere se a apuração das EFDs chegou ao balancete do mês e se o imposto a
//! recolher do mês anterior foi pago.
//!
//! 1. **Apuração × balancete.** Monta, com as regras das próprias automações, os lançamentos que o TXT da EFD ICMS
//!    (E110 e IPI) e o da EFD Contribuições (recibo) levariam ao Domínio (`efd_icms::apurar`,
//!    `efd_contribuicoes::apurar`), soma o débito e o crédito esperados de cada conta e compara com o movimento da
//!    conta no balancete (`balancete::ler_balancete`). Pega TXT não importado (movimento zero), importado duas
//!    vezes (o dobro) e valor digitado errado.
//! 2. **Pagamento no mês seguinte.** Para cada papel de `liquidacao` (`cadastro/geral/revisao_fiscal.json`: ICMS,
//!    IPI, PIS, COFINS, INSS, FGTS a recolher), o saldo credor do mês anterior tem de sair no mês: os débitos da
//!    conta, tirando os que vêm da própria apuração (compensação), são o pagamento. Saldo que não foi pago (e que
//!    só cresce) vira ATENÇÃO.
//!
//! Só existe em Rust (nasceu depois da etapa 4): sem `.py` nem teste de paridade; os testes ficam aqui.

pub mod tela;

use crate::balancete::{self, achar_conta, brl, devedor, Apontamento, Balancete, Conta};
use crate::caminho;
use crate::comum::{arquivos, comp_valida, mes_anterior, mtime, round2, sem_acento, valor_br};
use crate::{efd_contribuicoes, efd_icms};
use nucleo::cadastro::{self, Cadastro};
use nucleo::empresas::Empresa;
use nucleo::py::texto_ou_vazio;
use serde_json::{json, Map, Value};
use std::fmt;
use std::path::{Path, PathBuf};

pub const AUTOMACAO: &str = "revisao_fiscal";
pub const HISTORICO: &str = "revisao_fiscal_historico.json";

pub const ERRO: &str = "ERRO";
pub const ATENCAO: &str = "ATENÇÃO";
pub const INFO: &str = "INFO";

pub const ICMS: &str = "EFD ICMS";
pub const CONTRIBUICOES: &str = "EFD Contribuições";
pub const PAGAMENTO: &str = "Pagamento";
pub const BALANCETE: &str = "Balancete";

#[derive(Debug, Clone, PartialEq)]
pub struct Erro(pub String);

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn erro<T>(msg: impl Into<String>) -> Result<T, Erro> {
    Err(Erro(msg.into()))
}

fn ap(
    sev: &'static str,
    grupo: &str,
    conta: &str,
    classificacao: &str,
    valor: Option<f64>,
    problema: impl Into<String>,
    sugestao: impl Into<String>,
) -> Apontamento {
    Apontamento {
        sev,
        grupo: grupo.to_string(),
        conta: conta.to_string(),
        classificacao: classificacao.to_string(),
        valor,
        problema: problema.into(),
        sugestao: sugestao.into(),
    }
}

fn v(x: f64) -> String {
    brl(Some(x))
}

// ---------------------------------------------------------------- regras

/// O que vem do `revisao_fiscal.json` (geral → perfil → empresa), já com as contas da empresa.
#[derive(Debug, Clone, PartialEq)]
pub struct Regras {
    pub tolerancia: f64,
    /// trechos do nome do PDF do balancete na pasta do mês (sem acento, maiúsculas)
    pub nomes_balancete: Vec<String>,
    pub liquidacao: Vec<Liquidacao>,
}

/// Um imposto ou encargo a recolher que tem de ser pago no mês seguinte.
#[derive(Debug, Clone, PartialEq)]
pub struct Liquidacao {
    pub papel: String,
    pub nome: String,
    /// a conta do papel no `contas.json` (classificação, código ou nome); `None` = não configurado
    pub conta: Option<String>,
}

impl Default for Regras {
    fn default() -> Self {
        Self {
            tolerancia: 0.01,
            nomes_balancete: vec!["BALANCETE".into()],
            liquidacao: Vec::new(),
        }
    }
}

/// `{icms_recolher}` ou `icms_recolher` -> `icms_recolher`.
fn papel(t: &str) -> String {
    t.trim()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .to_string()
}

/// As regras a partir do JSON juntado e das contas da empresa.
pub fn regras_de(r: &Value, contas: &Map<String, Value>, emp: Option<&Empresa>) -> Regras {
    let mut regras = Regras::default();
    if let Some(t) = r.get("tolerancia").and_then(Value::as_f64) {
        regras.tolerancia = t;
    }
    if let Some(Value::Array(a)) = r.get("balancete") {
        let nomes: Vec<String> = a
            .iter()
            .map(|x| sem_acento(&texto_ou_vazio(Some(x))))
            .filter(|x| !x.is_empty())
            .collect();
        if !nomes.is_empty() {
            regras.nomes_balancete = nomes;
        }
    }
    let referencia: Vec<String> = match r.get("referencia") {
        Some(Value::Array(a)) => a.iter().map(|x| texto_ou_vazio(Some(x))).collect(),
        _ => vec!["classificacao".into(), "codigo".into(), "nome".into()],
    };
    let ordem: Vec<&str> = referencia.iter().map(String::as_str).collect();
    for item in r
        .get("liquidacao")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if emp.is_some_and(|e| !cadastro::vale(item, e)) {
            continue;
        }
        let p = papel(&texto_ou_vazio(item.get("papel")));
        if p.is_empty() {
            continue;
        }
        let nome = texto_ou_vazio(item.get("nome"));
        regras.liquidacao.push(Liquidacao {
            conta: cadastro::conta_do_papel(contas, &p, None, &ordem),
            nome: if nome.is_empty() { p.clone() } else { nome },
            papel: p,
        });
    }
    regras
}

// ---------------------------------------------------------------- o que as EFDs levariam ao balancete

/// Os lançamentos que o TXT de uma EFD levaria ao Domínio (as mesmas linhas do TXT).
#[derive(Debug, Clone, PartialEq)]
pub struct Fiscal {
    /// `ICMS` ou `CONTRIBUICOES`
    pub origem: &'static str,
    pub arquivos: Vec<String>,
    pub avisos: Vec<String>,
    /// `data;debito;;credito;;valor;historico;filial`
    pub linhas: Vec<Vec<String>>,
}

/// Débito e crédito que as EFDs levam a uma conta (pelo código reduzido do TXT).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Esperado {
    pub conta: String,
    pub debito: f64,
    pub credito: f64,
    /// de qual EFD vem (para a mensagem)
    pub origens: Vec<&'static str>,
}

/// Soma as linhas dos TXT por conta, na ordem em que a conta aparece.
pub fn esperado(fiscais: &[Fiscal]) -> Vec<Esperado> {
    let mut lista: Vec<Esperado> = Vec::new();
    for f in fiscais {
        for l in &f.linhas {
            let valor = l.get(5).and_then(|x| valor_br(x)).unwrap_or(0.0);
            for (i, debito) in [(1, true), (3, false)] {
                let conta = l.get(i).map(|c| c.trim()).unwrap_or("");
                if conta.is_empty() {
                    continue;
                }
                let pos = match lista.iter().position(|e| e.conta == conta) {
                    Some(p) => p,
                    None => {
                        lista.push(Esperado {
                            conta: conta.to_string(),
                            ..Default::default()
                        });
                        lista.len() - 1
                    }
                };
                let e = &mut lista[pos];
                if debito {
                    e.debito = round2(e.debito + valor);
                } else {
                    e.credito = round2(e.credito + valor);
                }
                if !e.origens.contains(&f.origem) {
                    e.origens.push(f.origem);
                }
            }
        }
    }
    lista
}

/// Lado em que a conta costuma ter outros lançamentos além da apuração: débito do passivo (pagamento) e crédito
/// do ativo (compensação, restituição). A mais nesse lado não é erro.
fn lado_de_baixa(classificacao: &str, debito: bool) -> bool {
    match classificacao.chars().next() {
        Some('2') => debito,
        Some('1') => !debito,
        _ => false,
    }
}

fn conta_por_codigo<'a>(bal: &'a Balancete, codigo: &str) -> Option<&'a Conta> {
    bal.contas.iter().find(|c| c.codigo == codigo)
}

/// 1. O movimento de cada conta dos TXT das EFDs comparado com o do balancete.
pub fn conferir_movimento(
    esperados: &[Esperado],
    bal: &Balancete,
    comp: &str,
    tol: f64,
) -> Vec<Apontamento> {
    let mut aps = Vec::new();
    for e in esperados {
        let conta = conta_por_codigo(bal, &e.conta);
        let nome = match conta {
            Some(c) => format!("{} {}", c.codigo, c.descricao),
            None => e.conta.clone(),
        };
        let clas = conta.map(|c| c.classificacao.as_str()).unwrap_or("");
        let origem = e.origens.join(" e ");
        let grupo = e.origens.first().copied().unwrap_or(ICMS);
        for (debito, esperado) in [(true, e.debito), (false, e.credito)] {
            if esperado <= tol {
                continue;
            }
            let lado = if debito { "Débito" } else { "Crédito" };
            let lido = conta.map_or(0.0, |c| if debito { c.debito } else { c.credito });
            let dif = round2(lido - esperado);
            let base = format!("{lado} no balancete {} x {origem} {}", v(lido), v(esperado));
            if dif.abs() <= tol {
                aps.push(ap(
                    INFO,
                    grupo,
                    &nome,
                    clas,
                    Some(esperado),
                    format!("{lado} confere com a {origem}"),
                    "",
                ));
            } else if lido <= tol {
                let falta = if conta.is_none() {
                    " (a conta nem aparece no balancete)"
                } else {
                    ""
                };
                aps.push(ap(
                    ERRO,
                    grupo,
                    &nome,
                    clas,
                    Some(esperado),
                    format!("{base}: nada lançado{falta}"),
                    format!("TXT da {origem} de {comp} não importado? Importar e emitir o balancete de novo"),
                ));
            } else if (lido - 2.0 * esperado).abs() <= tol {
                aps.push(ap(
                    ERRO,
                    grupo,
                    &nome,
                    clas,
                    Some(dif),
                    format!("{base}: o dobro"),
                    format!("TXT da {origem} importado duas vezes? Excluir a importação repetida"),
                ));
            } else if dif < 0.0 {
                aps.push(ap(
                    ERRO,
                    grupo,
                    &nome,
                    clas,
                    Some(dif),
                    format!("{base}: faltam {}", v(-dif)),
                    "Conferir no razão: lançamento a menos ou valor digitado errado",
                ));
            } else if lado_de_baixa(clas, debito) {
                aps.push(ap(
                    INFO,
                    grupo,
                    &nome,
                    clas,
                    Some(dif),
                    format!("{base}: {} a mais (pagamento ou compensação)", v(dif)),
                    "",
                ));
            } else {
                aps.push(ap(
                    ATENCAO,
                    grupo,
                    &nome,
                    clas,
                    Some(dif),
                    format!("{base}: {} a mais", v(dif)),
                    "Conferir no razão: lançamento manual ou de outra origem, ou valor digitado errado",
                ));
            }
        }
    }
    aps
}

/// 2. O saldo a recolher do mês anterior foi pago no mês?
pub fn conferir_liquidacao(
    regras: &[Liquidacao],
    bal: &Balancete,
    esperados: &[Esperado],
    comp: &str,
    tol: f64,
) -> Vec<Apontamento> {
    let anterior = mes_anterior(comp);
    let mut aps = Vec::new();
    for l in regras {
        let Some(r) = &l.conta else {
            aps.push(ap(
                INFO,
                PAGAMENTO,
                &l.nome,
                "",
                None,
                format!("Não configurado ({{{}}} sem conta no contas.json)", l.papel),
                "",
            ));
            continue;
        };
        let Some(c) = achar_conta(&bal.contas, r) else {
            aps.push(ap(
                INFO,
                PAGAMENTO,
                &format!("{} ({r})", l.nome),
                "",
                None,
                "A conta não aparece no balancete (sem saldo nem movimento)",
                "",
            ));
            continue;
        };
        let nome = format!("{} {}", c.codigo, c.descricao);
        // saldos do passivo: credor positivo
        let s0 = round2(-devedor(&c.saldo_anterior));
        let s1 = round2(-devedor(&c.saldo_atual));
        let da_apuracao = esperados
            .iter()
            .find(|e| e.conta == c.codigo)
            .map_or(0.0, |e| e.debito);
        let pago = round2((c.debito - da_apuracao).max(0.0));
        if s1 < -tol {
            aps.push(ap(
                ATENCAO,
                PAGAMENTO,
                &nome,
                &c.classificacao,
                Some(s1),
                format!("{}: saldo devedor de {} no fim de {comp}", l.nome, v(-s1)),
                "Pagamento a mais ou em duplicidade, ou a apuração do mês não foi lançada",
            ));
        }
        if s0 > tol {
            if pago < s0 - tol {
                let mut problema = if pago <= tol {
                    format!(
                        "{}: saldo de {anterior} ({}) sem pagamento em {comp}",
                        l.nome,
                        v(s0)
                    )
                } else {
                    format!(
                        "{}: pago {} de {} do saldo de {anterior}",
                        l.nome,
                        v(pago),
                        v(s0)
                    )
                };
                if s1 > s0 + tol {
                    problema.push_str(&format!("; o saldo só cresce ({} → {})", v(s0), v(s1)));
                }
                aps.push(ap(
                    ATENCAO,
                    PAGAMENTO,
                    &nome,
                    &c.classificacao,
                    Some(round2(s0 - pago)),
                    problema,
                    "Conferir se a guia foi paga e lançada; se foi parcelada, transferir para o parcelamento",
                ));
            } else {
                aps.push(ap(
                    INFO,
                    PAGAMENTO,
                    &nome,
                    &c.classificacao,
                    Some(pago),
                    format!("{}: saldo de {anterior} pago em {comp}", l.nome),
                    "",
                ));
            }
        } else if s1 > tol {
            aps.push(ap(
                INFO,
                PAGAMENTO,
                &nome,
                &c.classificacao,
                Some(s1),
                format!("{}: {} a recolher no mês seguinte", l.nome, v(s1)),
                "",
            ));
        }
    }
    aps
}

// ---------------------------------------------------------------- arquivos do mês

/// `{pasta}\AAAA\MM-AAAA`
pub fn pasta_mes(pasta: &str, comp: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    caminho::juntar(pasta, &[a, &format!("{m}-{a}")])
}

/// O balancete na pasta do mês (o mais recente com um dos nomes; o Excel do Domínio, se houver, antes do PDF) e o
/// aviso se havia mais de um.
pub fn localizar_balancete(
    pasta: &str,
    comp: &str,
    nomes: &[String],
) -> Result<(String, Option<String>), Erro> {
    let pm = pasta_mes(pasta, comp);
    if !Path::new(&pm).is_dir() {
        return erro(format!("Pasta do mês não encontrada:\n{pm}"));
    }
    let mut todos = Vec::new();
    arquivos(Path::new(&pm), "", &mut todos);
    let mut achados: Vec<(String, f64)> = todos
        .into_iter()
        .filter(|(arq, rel)| {
            let pdf = Path::new(arq)
                .extension()
                .is_some_and(|e| e.to_string_lossy().to_lowercase() == "pdf");
            let nome = sem_acento(&caminho::nome(rel));
            (pdf || balancete::eh_planilha(arq)) && nomes.iter().any(|n| nome.contains(n.as_str()))
        })
        .map(|(_, rel)| {
            let arq = caminho::juntar(&pm, &[&rel]);
            let t = mtime(Path::new(&arq));
            (arq, t)
        })
        .collect();
    // Excel do Domínio na pasta = usa o Excel (lê os números direto, sem depender do layout do PDF).
    if achados.iter().any(|(a, _)| balancete::eh_planilha(a)) {
        achados.retain(|(a, _)| balancete::eh_planilha(a));
    }
    if achados.is_empty() {
        return erro(format!(
            "Nenhum balancete (PDF ou Excel) em\n{pm}\n(use \"Escolher balancete...\")"
        ));
    }
    achados.sort_by(|a, b| b.1.total_cmp(&a.1));
    let aviso = (achados.len() > 1).then(|| {
        let outros: Vec<String> = achados[1..].iter().map(|x| caminho::nome(&x.0)).collect();
        format!(
            "Há mais de um balancete na pasta do mês; usei o mais recente ({}). Outros: {}",
            caminho::nome(&achados[0].0),
            outros.join(", ")
        )
    });
    Ok((achados.swap_remove(0).0, aviso))
}

// ---------------------------------------------------------------- a revisão inteira

/// Quem lê cada arquivo (os leitores de verdade ou os do teste).
pub struct Leitores<'a> {
    pub icms: &'a dyn Fn(&str) -> Result<String, efd_icms::Erro>,
    pub recibo: &'a dyn Fn(&str) -> Result<efd_contribuicoes::Recibo, efd_contribuicoes::Erro>,
    pub balancete: &'a dyn Fn(&str) -> Result<Balancete, String>,
}

impl Leitores<'static> {
    pub fn de_verdade() -> Self {
        Self {
            icms: &efd_icms::texto_pdf,
            recibo: &efd_contribuicoes::ler_recibo,
            balancete: &balancete::ler_balancete,
        }
    }
}

/// O resultado da revisão.
#[derive(Debug, Clone)]
pub struct Revisao {
    pub balancete: Balancete,
    pub fiscais: Vec<Fiscal>,
    pub esperados: Vec<Esperado>,
    pub apontamentos: Vec<Apontamento>,
}

/// A empresa do cadastro aberta pela Central, com a revisão ligada.
pub fn empresa_do_cadastro(base: &Path, pedida: &str) -> Result<(Cadastro, Empresa), String> {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return Err("Não achei a pasta cadastro/ acima desta automação.".into());
    };
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    if let Some((arq, e)) = erros.first() {
        return Err(format!("Erro no cadastro/:\n{}: {e}", arq.display()));
    }
    let Some(emp) = cadastro::achar(&todas, pedida) else {
        return Err(format!("A empresa \"{pedida}\" não está no cadastro."));
    };
    if !emp.automacoes.iter().any(|a| a == AUTOMACAO) {
        return Err(format!(
            "A Revisão Fiscal × Balancete não está ligada no cadastro da {}.",
            emp.nome
        ));
    }
    Ok((cad, emp.clone()))
}

/// As regras da revisão para a empresa.
pub fn regras(cad: &Cadastro, emp: &Empresa) -> Result<Regras, Erro> {
    let r = cad
        .regras(emp, AUTOMACAO)
        .map_err(|e| Erro(e.to_string()))?;
    let contas = cadastro::contas(emp).map_err(|e| Erro(e.to_string()))?;
    Ok(regras_de(&r, &contas, Some(emp)))
}

/// Uma EFD da empresa: `Ok(None)` se ela não está ligada; `Err` = o que impediu a conferência.
fn efd(
    cad: &Cadastro,
    emp: &Empresa,
    automacao: &str,
    apurar: impl Fn(&Value) -> Result<(Vec<String>, Vec<String>, Vec<Vec<String>>), String>,
    origem: &'static str,
) -> Result<Option<Fiscal>, String> {
    if !emp.automacoes.iter().any(|a| a == automacao) {
        return Ok(None);
    }
    let dados = match cad.adaptar(emp, automacao, &mut Vec::new()) {
        Some(Ok(d)) => d,
        Some(Err(e)) => return Err(format!("Erro no cadastro: {e}")),
        None => return Ok(None),
    };
    let (arquivos, avisos, linhas) = apurar(&dados)?;
    Ok(Some(Fiscal {
        origem,
        arquivos,
        avisos,
        linhas,
    }))
}

/// Lê as EFDs e o balancete do mês e confere. `balancete` = PDF escolhido à mão (senão o da pasta do mês).
pub fn revisar(
    cad: &Cadastro,
    emp: &Empresa,
    comp: &str,
    balancete: Option<&str>,
    ler: &Leitores,
) -> Result<Revisao, Erro> {
    if !comp_valida(comp) {
        return erro("Competência inválida. Use MM/AAAA (ex.: 09/2026).");
    }
    let regras = regras(cad, emp)?;
    let tol = regras.tolerancia;
    let mut aps = Vec::new();

    let (arq_bal, aviso_bal) = match balancete {
        Some(a) if !a.trim().is_empty() => (a.trim().to_string(), None),
        _ => localizar_balancete(&emp.pasta, comp, &regras.nomes_balancete)?,
    };
    let bal = (ler.balancete)(&arq_bal)
        .map_err(|e| Erro(format!("Não consegui ler o balancete: {e}")))?;
    if bal.contas.is_empty() {
        return erro(format!(
            "Não achei contas no balancete (layout diferente?):\n{arq_bal}"
        ));
    }
    if let Some(a) = aviso_bal {
        aps.push(ap(INFO, BALANCETE, "", "", None, a, ""));
    }
    if let Some((m, a)) = balancete::competencia(&bal) {
        let do_bal = format!("{m:02}/{a}");
        if do_bal != comp {
            aps.push(ap(
                ERRO,
                BALANCETE,
                "",
                "",
                None,
                format!("O balancete é de {do_bal}, não de {comp}"),
                "Escolher o balancete do mês certo",
            ));
        }
    }
    if bal.cab.iter().any(|(k, _)| k == "Consolidado") {
        aps.push(ap(
            INFO,
            BALANCETE,
            "",
            "",
            None,
            "Balancete consolidado: o movimento das contas soma todas as empresas do consolidado",
            "Se outra empresa do consolidado também apura imposto nas mesmas contas, a diferença pode vir dela",
        ));
    }

    let mut fiscais = Vec::new();
    let icms = efd(
        cad,
        emp,
        "efd_icms",
        |d| {
            efd_icms::apurar(d, comp, ler.icms)
                .map(|r| {
                    let mut arqs = Vec::new();
                    for e in &r.estabelecimentos {
                        arqs.push(e.arquivo.clone());
                        arqs.extend(e.apu.arquivo_ipi.clone());
                    }
                    (arqs, r.avisos, r.linhas)
                })
                .map_err(|e| e.0)
        },
        ICMS,
    );
    let contrib = efd(
        cad,
        emp,
        "efd_contribuicoes",
        |d| {
            efd_contribuicoes::apurar(d, comp, ler.recibo)
                .map(|r| (vec![r.arquivo], r.avisos, r.linhas))
                .map_err(|e| e.0)
        },
        CONTRIBUICOES,
    );
    for (origem, res) in [(ICMS, icms), (CONTRIBUICOES, contrib)] {
        match res {
            Ok(Some(f)) => {
                for a in &f.avisos {
                    aps.push(ap(
                        ATENCAO,
                        origem,
                        "",
                        "",
                        None,
                        a.clone(),
                        "Aviso da leitura da EFD",
                    ));
                }
                fiscais.push(f);
            }
            Ok(None) => aps.push(ap(
                INFO,
                origem,
                "",
                "",
                None,
                format!("A {origem} não está ligada para a empresa: não conferida"),
                "",
            )),
            Err(e) if e.starts_with("Todos os valores") => aps.push(ap(
                INFO,
                origem,
                "",
                "",
                None,
                format!("{origem} sem valores no mês: nada a conferir"),
                "",
            )),
            Err(e) => aps.push(ap(
                ATENCAO,
                origem,
                "",
                "",
                None,
                format!("{origem} não conferida: {}", e.replace('\n', " ")),
                format!("Pôr na pasta do mês o PDF da {origem}"),
            )),
        }
    }
    let esperados = esperado(&fiscais);
    aps.extend(conferir_movimento(&esperados, &bal, comp, tol));
    aps.extend(conferir_liquidacao(
        &regras.liquidacao,
        &bal,
        &esperados,
        comp,
        tol,
    ));
    Ok(Revisao {
        balancete: bal,
        fiscais,
        esperados,
        apontamentos: aps,
    })
}

// ---------------------------------------------------------------- tela (textos) e histórico

pub use crate::balancete::{contagem, resumo};

/// Linhas da tabela: (gravidade, [gravidade, grupo, conta, valor, problema, o que conferir]); com `so_problemas`,
/// sem as INFO.
pub fn linhas_apontamentos(
    aps: &[Apontamento],
    so_problemas: bool,
) -> Vec<(&'static str, [String; 6])> {
    let mut lista: Vec<&Apontamento> = aps
        .iter()
        .filter(|a| !so_problemas || a.sev != INFO)
        .collect();
    // ERRO, ATENÇÃO, INFO; dentro de cada uma, a ordem da revisão
    lista.sort_by_key(|a| balancete::SEV.iter().position(|s| *s == a.sev));
    lista
        .into_iter()
        .map(|a| {
            (
                a.sev,
                [
                    a.sev.to_string(),
                    a.grupo.clone(),
                    a.conta.clone(),
                    brl(a.valor),
                    a.problema.clone(),
                    a.sugestao.clone(),
                ],
            )
        })
        .collect()
}

/// O texto do registro: arquivos lidos e o resumo.
pub fn texto_lido(r: &Revisao) -> String {
    let mut t = format!("Balancete: {}\n", r.balancete.caminho);
    for (k, x) in &r.balancete.cab {
        t.push_str(&format!("  {k}: {x}\n"));
    }
    for f in &r.fiscais {
        t.push_str(&format!("{}:\n", f.origem));
        for a in &f.arquivos {
            t.push_str(&format!("  {a}\n"));
        }
    }
    if !r.esperados.is_empty() {
        t.push_str("\nO que os TXT das EFDs levam a cada conta:\n");
        for e in &r.esperados {
            t.push_str(&format!(
                "  {:<8} D {:>16}   C {:>16}   ({})\n",
                e.conta,
                v(e.debito),
                v(e.credito),
                e.origens.join(", ")
            ));
        }
    }
    t.push('\n');
    t.push_str(&resumo(&r.apontamentos));
    t
}

/// Nome do CSV exportado.
pub fn nome_csv(comp: &str) -> String {
    format!("Revisao Fiscal x Balancete {}.csv", comp.replace('/', "-"))
}

/// As linhas do "Exportar CSV".
pub fn linhas_csv(r: &Revisao) -> Vec<Vec<String>> {
    let mut w: Vec<Vec<String>> = r
        .balancete
        .cab
        .iter()
        .map(|(k, x)| vec![k.clone(), x.clone()])
        .collect();
    w.push(vec!["Balancete".into(), r.balancete.caminho.clone()]);
    w.push(vec![]);
    w.push(
        [
            "Gravidade",
            "Grupo",
            "Conta",
            "Valor",
            "Problema",
            "O que conferir",
        ]
        .iter()
        .map(|x| x.to_string())
        .collect(),
    );
    for (_, l) in linhas_apontamentos(&r.apontamentos, false) {
        w.push(l.to_vec());
    }
    w
}

/// Grava no histórico `{empresa: {"MM/AAAA": {...}}}` (o "feito" da Home e do Mês).
pub fn gravar_historico(
    hist: &mut Value,
    arq: &Path,
    empresa: &str,
    comp: &str,
    r: &Revisao,
    agora: &str,
) -> Result<(), Erro> {
    if !hist.is_object() {
        *hist = json!({});
    }
    let n = contagem(&r.apontamentos);
    let d = hist
        .as_object_mut()
        .unwrap()
        .entry(empresa.to_string())
        .or_insert_with(|| json!({}));
    if !d.is_object() {
        *d = json!({});
    }
    d.as_object_mut().unwrap().insert(
        comp.to_string(),
        json!({
            "erros": n[0],
            "atencao": n[1],
            "info": n[2],
            "balancete": r.balancete.caminho,
            "revisado_em": agora,
        }),
    );
    nucleo::json::gravar(arq, hist).map_err(|e| {
        Erro(format!(
            "Não consegui gravar o histórico:\n{}\n{e}",
            arq.display()
        ))
    })
}

/// Linhas do histórico da empresa (mês, erros, atenção, revisado em), do mais novo.
pub fn linhas_historico(hist: &Value, empresa: &str) -> Vec<[String; 4]> {
    let Some(Value::Object(dados)) = hist.get(empresa) else {
        return Vec::new();
    };
    let mut meses: Vec<(&String, &Value)> = dados.iter().collect();
    meses.sort_by_key(|(c, _)| {
        std::cmp::Reverse((
            c.get(3..).unwrap_or("").to_string(),
            c.get(..2).unwrap_or("").to_string(),
        ))
    });
    meses
        .into_iter()
        .map(|(c, x)| {
            [
                c.clone(),
                texto_ou_vazio(x.get("erros")),
                texto_ou_vazio(x.get("atencao")),
                texto_ou_vazio(x.get("revisado_em")),
            ]
        })
        .collect()
}

/// Pasta da empresa (para escolher o balancete à mão).
pub fn pasta_para_escolher(emp: &Empresa, comp: &str) -> PathBuf {
    if comp_valida(comp) {
        let pm = PathBuf::from(pasta_mes(&emp.pasta, comp));
        if pm.is_dir() {
            return pm;
        }
    }
    PathBuf::from(&emp.pasta)
}

#[cfg(test)]
mod testes;
