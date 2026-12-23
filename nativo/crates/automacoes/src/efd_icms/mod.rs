//! EFD ICMS (porta do `Efd Icms/automacao_efd_icms.py`): para a empresa do cadastro (`nucleo::cadastro`,
//! adaptador "efd_icms": pasta, saída e estabelecimentos com CNPJ, filial e lançamentos) acha em
//! `{pasta}\AAAA\MM-AAAA\` os PDFs "REGISTROS FISCAIS DA APURAÇÃO DO ICMS - OPERAÇÕES PRÓPRIAS" do visualizador do
//! Sped (um por estabelecimento, identificado pelo CNPJ), lê os valores do E110 e, para quem tem lançamentos
//! `ipi_*`, o PDF da apuração do IPI (E520). Gera um TXT único `data;debito;;credito;;valor;historico;filial` com os
//! lançamentos de todos os estabelecimentos, no último dia do mês.
//!
//! O PDF é lido pelo `leitura::pdf` (pdfium); o resto é o mesmo do `.py`, conferido pelo teste
//! `paridade_efd_icms.rs`.

pub mod tela;

use crate::caminho;
use crate::comum::{self, arquivos, formatar, linhas_py, mtime, round2, ultimo_dia};
pub use crate::comum::{
    comp_valida, empresas_pedidas, mes_anterior, moeda, num_txt, sem_acento, valor_br,
};
use nucleo::py::texto_ou_vazio;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::fmt;
use std::path::Path;

pub const HISTORICO: &str = "efd_icms_historico.json";

/// valores lidos do PDF (registro E110), na ordem em que aparecem
pub const CAMPOS: [(&str, &str); 14] = [
    ("debitos", "Saídas e prestações com débito"),
    ("aj_deb_doc", "Ajustes a débito (documento fiscal)"),
    ("aj_deb", "Ajustes a débito do imposto"),
    ("estorno_cred", "Estornos de créditos"),
    ("creditos", "Créditos por entradas e aquisições"),
    ("aj_cred_doc", "Ajustes a crédito (documento fiscal)"),
    ("aj_cred", "Ajustes a crédito do imposto"),
    ("estorno_deb", "Estornos de débitos"),
    ("saldo_ant", "Saldo credor do período anterior"),
    ("saldo_devedor", "Saldo devedor"),
    ("deducoes", "Deduções"),
    ("recolher", "ICMS a recolher"),
    ("saldo_transp", "Saldo credor a transportar"),
    ("extra", "Recolhidos ou a recolher, extra-apuração"),
];
/// calculado: parte do débito do mês quitada com crédito (D ICMS a recolher / C ICMS a recuperar)
pub const CALCULADOS: [(&str, &str); 1] = [("compensado", "Débito compensado com créditos")];

/// IPI (registro E520, mesma pasta): só para estabelecimentos com lançamentos `ipi_*`.
pub const CAMPOS_IPI: [(&str, &str); 7] = [
    ("ipi_saldo_ant", "Saldo credor do período anterior"),
    ("ipi_debitos", "Débitos do período"),
    ("ipi_creditos", "Créditos do período"),
    ("ipi_outros_deb", "Outros débitos"),
    ("ipi_outros_cred", "Outros créditos"),
    ("ipi_saldo_credor", "Saldo credor apurado"),
    ("ipi_recolher", "Saldo devedor - IPI a recolher"),
];
pub const CALCULADOS_IPI: [(&str, &str); 1] =
    [("ipi_compensado", "Débito compensado com créditos")];

const ROTULOS_IPI: [(&str, &str); 7] = [
    ("SALDO CREDOR DE IPI DE PERIODO ANTERIOR", "ipi_saldo_ant"),
    ("TOTAL DOS DEBITOS DE IPI", "ipi_debitos"),
    ("TOTAL DOS CREDITOS DE IPI", "ipi_creditos"),
    ("OUTROS DEBITOS DE IPI", "ipi_outros_deb"),
    ("OUTROS CREDITOS DE IPI", "ipi_outros_cred"),
    ("SALDO CREDOR APURADO", "ipi_saldo_credor"),
    ("SALDO DEVEDOR DE IPI", "ipi_recolher"),
];

/// (trecho do rótulo sem acento, campo): os mais específicos primeiro
const ROTULOS: [(&str, &str); 14] = [
    ("SAIDAS E PRESTACOES COM DEBITO", "debitos"),
    ("AJUSTES A DEBITO (DECORRENTES", "aj_deb_doc"),
    ("AJUSTES A DEBITO DO IMPOSTO", "aj_deb"),
    ("ESTORNOS DE CREDITOS", "estorno_cred"),
    ("CREDITOS POR ENTRADAS", "creditos"),
    ("AJUSTES A CREDITO (DECORRENTES", "aj_cred_doc"),
    ("AJUSTES A CREDITO DO IMPOSTO", "aj_cred"),
    ("ESTORNOS DE DEBITOS", "estorno_deb"),
    ("SALDO CREDOR DO PERIODO ANTERIOR", "saldo_ant"),
    ("SALDO DEVEDOR", "saldo_devedor"),
    ("TOTAL DAS DEDUCOES", "deducoes"),
    ("ICMS A RECOLHER", "recolher"),
    ("SALDO CREDOR A TRANSPORTAR", "saldo_transp"),
    ("EXTRA-APURACAO", "extra"),
];

const MARCA_ICMS: &str = "APURACAO DO ICMS - OPERACOES PROPRIAS";

/// `ErroEfd` do Python: o texto aparece como "ERRO: ..." no registro.
#[derive(Debug, Clone, PartialEq)]
pub struct Erro(pub String);

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erro {}

fn erro<T>(msg: impl Into<String>) -> Result<T, Erro> {
    Err(Erro(msg.into()))
}

fn s(v: &Value) -> String {
    texto_ou_vazio(Some(v))
}

pub fn validar_comp(comp: &str) -> Result<(), Erro> {
    if comp_valida(comp) {
        Ok(())
    } else {
        erro("Competência inválida. Use MM/AAAA (ex.: 09/2026).")
    }
}

/// `{pasta}\AAAA\MM-AAAA`
pub fn pasta_mes(emp: &Value, comp: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    caminho::juntar(&s(&emp["pasta"]), &[a, &format!("{m}-{a}")])
}

pub fn so_digitos(t: &str) -> String {
    // `\d` do `re` e do `regex`: qualquer dígito Unicode
    re(r"\D").replace_all(t, "").into_owned()
}

/// Onde vai o TXT (o `saida` do cadastro com a pasta do mês e AAAAMM).
pub fn caminho_saida(emp: &Value, comp: &str) -> Result<String, Erro> {
    let aaaamm = format!("{}{}", &comp[3..], &comp[..2]);
    let modelo = s(&emp["saida"]);
    match formatar(
        &modelo,
        &[("pasta_mes", &pasta_mes(emp, comp)), ("aaaamm", &aaaamm)],
    ) {
        Some(t) => Ok(caminho::normal(&t)),
        None => erro(format!("Saída do TXT com um nome desconhecido: {modelo}")),
    }
}

// ---------------------------------------------------------------- leitura dos PDFs

/// Uma apuração lida do PDF (ICMS ou IPI): identificação e valores, na ordem em que aparecem.
#[derive(Debug, Clone, PartialEq)]
pub struct Leitura {
    pub periodo: Option<String>,
    pub contribuinte: String,
    pub cnpj: String,
    pub ie: String,
    pub valores: Map<String, Value>,
    /// o PDF do IPI juntado a esta apuração do ICMS (`apurar`)
    pub arquivo_ipi: Option<String>,
}

impl Leitura {
    pub fn valor(&self, k: &str) -> f64 {
        self.valores.get(k).and_then(Value::as_f64).unwrap_or(0.0)
    }
}

fn re(p: &str) -> Regex {
    Regex::new(p).expect("regex da apuração")
}

fn identificacao(texto: &str, t: &str) -> Leitura {
    let periodo =
        re(r"PERIODO DE APURACAO:\s*(\d{2})/(\d{2})/(\d{4})\s*A\s*(\d{2})/(\d{2})/(\d{4})")
            .captures(t)
            .map(|m| format!("{}/{}", &m[2], &m[3]));
    let espacos = re(r"\s+");
    let contribuinte = re(r"(?i)CONTRIBUINTE:\s*(.+)")
        .captures(texto)
        .map(|m| espacos.replace_all(&m[1], " ").trim().to_string())
        .unwrap_or_default();
    let cnpj = re(r"\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}")
        .find(texto)
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    let ie = re(r"INSCRICAO ESTADUAL:\s*(\d+)")
        .captures(t)
        .map(|m| m[1].to_string())
        .unwrap_or_default();
    Leitura {
        periodo,
        contribuinte,
        cnpj,
        ie,
        valores: Map::new(),
        arquivo_ipi: None,
    }
}

/// O valor no fim da linha ("1.234,56"), se houver.
fn valor_no_fim(linha: &str) -> Option<f64> {
    re(r"(-?[\d.]+,\d{2})\s*$")
        .captures(linha)
        .and_then(|m| valor_br(&m[1]))
}

/// `round(max(x, 0), 2)` do Python: negativo vira o inteiro 0 (no histórico sai `0`, não `0.0`).
fn positivo(x: f64) -> Value {
    if x < 0.0 {
        json!(0)
    } else {
        json!(round2(x))
    }
}

/// Lê a apuração do IPI (E520) do texto do PDF; `None` se o PDF não for isso. `nome` = nome do arquivo.
pub fn ler_apuracao_ipi(texto: &str, nome: &str) -> Result<Option<Leitura>, Erro> {
    let t = sem_acento(texto);
    if !t.contains("APURACAO DOS VALORES DE IPI") {
        return Ok(None);
    }
    let mut d = identificacao(texto, &t);
    for linha in linhas_py(&t) {
        let Some(v) = valor_no_fim(linha) else {
            continue;
        };
        if let Some((_, campo)) = ROTULOS_IPI.iter().find(|(rot, _)| linha.contains(rot)) {
            if !d.valores.contains_key(*campo) {
                d.valores.insert(campo.to_string(), json!(v));
            }
        }
    }
    let falta: Vec<&str> = CAMPOS_IPI
        .iter()
        .filter(|(c, _)| !d.valores.contains_key(*c))
        .map(|(_, n)| *n)
        .collect();
    if !falta.is_empty() {
        return erro(format!(
            "{nome}: não achei os valores do IPI {} (layout do PDF diferente?).",
            falta.join(", ")
        ));
    }
    let v = |k: &str| d.valor(k);
    let comp = positivo(v("ipi_debitos") + v("ipi_outros_deb") - v("ipi_recolher"));
    d.valores.insert("ipi_compensado".into(), comp);
    Ok(Some(d))
}

/// Lê a apuração do ICMS (operações próprias) do texto do PDF; `None` se o PDF não for isso.
pub fn ler_apuracao(texto: &str, nome: &str) -> Result<Option<Leitura>, Erro> {
    let t = sem_acento(texto);
    let Some((_, depois)) = t.split_once(MARCA_ICMS) else {
        return Ok(None);
    };
    let mut d = identificacao(texto, &t);
    // só a primeira apuração (operações próprias); se o PDF trouxer ST/DIFAL depois, para aí
    for linha in linhas_py(depois) {
        if linha.contains("SUBSTITUICAO TRIBUTARIA") || linha.contains("DIFAL") {
            break;
        }
        let Some(v) = valor_no_fim(linha) else {
            continue;
        };
        if let Some((_, campo)) = ROTULOS.iter().find(|(rot, _)| linha.contains(rot)) {
            if !d.valores.contains_key(*campo) {
                d.valores.insert(campo.to_string(), json!(v));
            }
        }
    }
    let falta: Vec<&str> = CAMPOS
        .iter()
        .filter(|(c, _)| !d.valores.contains_key(*c))
        .map(|(_, n)| *n)
        .collect();
    if !falta.is_empty() {
        return erro(format!(
            "{nome}: não achei os valores {} (layout do PDF diferente?).",
            falta.join(", ")
        ));
    }
    let v = |k: &str| d.valor(k);
    let deb_total = v("debitos") + v("aj_deb_doc") + v("aj_deb");
    let comp = positivo(deb_total - v("saldo_devedor"));
    d.valores.insert("compensado".into(), comp);
    Ok(Some(d))
}

/// O texto do PDF (pelo pdfium), com as mensagens do `texto_pdf` do Python.
pub fn texto_pdf(arq: &str) -> Result<String, Erro> {
    if let Err(e) = std::fs::File::open(arq) {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            return erro(format!(
                "Não consegui abrir o PDF (está aberto?). Feche e tente de novo:\n{arq}"
            ));
        }
    }
    leitura::pdf::texto(Path::new(arq)).map_err(|e| {
        Erro(format!(
            "Não consegui ler o PDF {}: {e}",
            caminho::nome(arq)
        ))
    })
}

/// Um PDF achado: (arquivo, data de modificação, leitura).
pub type Achado = (String, f64, Leitura);

/// {cnpj: [achados]} na ordem em que o CNPJ apareceu.
type PorCnpj = Vec<(String, Vec<Achado>)>;

fn juntar_por_cnpj(lista: &mut PorCnpj, achado: Achado) {
    let cnpj = so_digitos(&achado.2.cnpj);
    match lista.iter_mut().find(|(c, _)| *c == cnpj) {
        Some((_, v)) => v.push(achado),
        None => lista.push((cnpj, vec![achado])),
    }
}

/// Para cada CNPJ, o do período certo e o mais recente (com aviso se havia mais de um).
fn escolher(
    achados: PorCnpj,
    comp: &str,
    avisos: &mut Vec<String>,
    imposto: &str,
) -> Vec<(String, Achado)> {
    let mut escolhidos = Vec::new();
    for (cnpj, mut lista) in achados {
        if lista.iter().any(|x| x.2.periodo.as_deref() == Some(comp)) {
            lista.retain(|x| x.2.periodo.as_deref() == Some(comp));
        }
        // sort(reverse=True) do Python: estável, empates ficam na ordem de antes
        lista.sort_by(|a, b| b.1.total_cmp(&a.1));
        if lista.len() > 1 {
            let outros: Vec<String> = lista[1..].iter().map(|x| caminho::nome(&x.0)).collect();
            avisos.push(format!(
                "CNPJ {}: há mais de um PDF de {imposto} de {comp}; usei o mais recente ({}). Outros: {}",
                lista[0].2.cnpj,
                caminho::nome(&lista[0].0),
                outros.join(", ")
            ));
        }
        escolhidos.push((cnpj, lista.swap_remove(0)));
    }
    escolhidos
}

/// O que `localizar` devolve: apurações do ICMS e do IPI escolhidas por CNPJ, e avisos.
pub type Achados = (Vec<(String, Achado)>, Vec<(String, Achado)>, Vec<String>);

/// Acha e lê os PDFs de apuração do mês. `ler` tira o texto de um PDF (o `texto_pdf`).
pub fn localizar(
    emp: &Value,
    comp: &str,
    ler: &dyn Fn(&str) -> Result<String, Erro>,
) -> Result<Achados, Erro> {
    let pasta = pasta_mes(emp, comp);
    if !Path::new(&pasta).is_dir() {
        return erro(format!("Pasta do mês não encontrada:\n{pasta}"));
    }
    let mut todos = Vec::new();
    arquivos(Path::new(&pasta), "", &mut todos);
    // em ordem de nome, pasta por pasta (`sorted(..., key=parts)` do Python)
    let partes = |rel: &str| -> Vec<String> {
        rel.split(['/', '\\'])
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect()
    };
    todos.sort_by_key(|(_, rel)| partes(rel));
    let mut candidatos = Vec::new();
    for (arq, rel) in todos {
        let pdf = Path::new(&arq)
            .extension()
            .is_some_and(|e| e.to_string_lossy().to_lowercase() == "pdf");
        if !pdf {
            continue;
        }
        let r = sem_acento(&caminho::normal(&rel));
        // nem todo PDF tem "ICMS" no nome (ex.: "EFD ELETRO 02-2025.pdf", "EFD CIMS BEIRA MAR")
        let nome = sem_acento(&caminho::nome(&rel));
        if (r.contains("ICMS") || r.contains("CIMS") || r.contains("IPI") || nome.contains("EFD"))
            && !r.contains("CONTRIBUI")
        {
            candidatos.push(caminho::juntar(&pasta, &[&rel]));
        }
    }
    let (mut achados, mut achados_ipi): (PorCnpj, PorCnpj) = (Vec::new(), Vec::new());
    for arq in candidatos {
        let texto = ler(&arq)?;
        let nome = caminho::nome(&arq);
        let t = mtime(Path::new(&arq));
        if let Some(d) = ler_apuracao(&texto, &nome)? {
            juntar_por_cnpj(&mut achados, (arq, t, d));
        } else if let Some(d) = ler_apuracao_ipi(&texto, &nome)? {
            juntar_por_cnpj(&mut achados_ipi, (arq, t, d));
        }
    }
    if achados.is_empty() {
        return erro(format!(
            "Nenhum PDF de apuração do ICMS (operações próprias) em\n{pasta}"
        ));
    }
    let mut avisos = Vec::new();
    let icms = escolher(achados, comp, &mut avisos, "ICMS");
    let ipi = escolher(achados_ipi, comp, &mut avisos, "IPI");
    Ok((icms, ipi, avisos))
}

// ---------------------------------------------------------------- conferência e TXT

fn usados(est: &Value) -> HashSet<String> {
    est["lancamentos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| s(&l["valor"]))
        .collect()
}

/// Confere as contas da apuração de um estabelecimento. Devolve (avisos, notas).
pub fn conferir(est: &Value, apu: &Leitura, comp: &str) -> (Vec<String>, Vec<String>) {
    let v = |k: &str| apu.valor(k);
    let n = s(&est["nome"]);
    let (mut avisos, mut notas) = (Vec::new(), Vec::new());
    if apu.periodo.as_deref() != Some(comp) {
        avisos.push(format!(
            "{n}: o PDF é do período {}, não de {comp}! (arquivo na pasta errada?)",
            apu.periodo.as_deref().unwrap_or("None")
        ));
    }
    let deb = v("debitos") + v("aj_deb_doc") + v("aj_deb") + v("estorno_cred");
    let cred = v("creditos") + v("aj_cred_doc") + v("aj_cred") + v("estorno_deb") + v("saldo_ant");
    let saldo = round2(deb - cred);
    if (f64::max(saldo, 0.0) - v("saldo_devedor")).abs() > 0.01 {
        avisos.push(format!(
            "{n}: débitos - créditos = {}, mas o saldo devedor do PDF é {}.",
            moeda(saldo),
            moeda(v("saldo_devedor"))
        ));
    }
    if saldo < 0.0 && (-saldo - v("saldo_transp")).abs() > 0.01 {
        avisos.push(format!(
            "{n}: créditos - débitos = {}, mas o saldo credor a transportar é {}.",
            moeda(-saldo),
            moeda(v("saldo_transp"))
        ));
    }
    if (v("saldo_devedor") - v("deducoes") - v("recolher")).abs() > 0.01 {
        avisos.push(format!(
            "{n}: saldo devedor - deduções = {}, mas o ICMS a recolher é {}.",
            moeda(v("saldo_devedor") - v("deducoes")),
            moeda(v("recolher"))
        ));
    }
    if v("saldo_ant") != 0.0 {
        notas.push(format!(
            "{n}: usou saldo credor do mês anterior de {} (já está no ICMS a recuperar).",
            moeda(v("saldo_ant"))
        ));
    }
    if v("saldo_transp") != 0.0 {
        notas.push(format!(
            "{n}: sobra saldo credor de {} para o próximo mês (fica no ICMS a recuperar).",
            moeda(v("saldo_transp"))
        ));
    }
    if v("extra") != 0.0 {
        avisos.push(format!(
            "{n}: tem ICMS extra-apuração de {}: NÃO entra no TXT.",
            moeda(v("extra"))
        ));
    }
    let usados = usados(est);
    let direto = debito_direto_no_recuperar(est);
    if direto && v("saldo_devedor") != 0.0 {
        avisos.push(format!(
            "{n}: saldo devedor de {}, mas o débito sai todo do ICMS a recuperar: falta lançar o ICMS a recolher.",
            moeda(v("saldo_devedor"))
        ));
    }
    for (c, nome) in CAMPOS.iter().chain(CALCULADOS.iter()) {
        if *c == "compensado" && direto {
            continue;
        }
        if [
            "saldo_ant",
            "saldo_devedor",
            "recolher",
            "saldo_transp",
            "extra",
        ]
        .contains(c)
        {
            continue;
        }
        if v(c) != 0.0 && !usados.contains(*c) {
            avisos.push(format!(
                "{n}: {} = {} sem lançamento configurado: NÃO entra no TXT.",
                nome.to_lowercase(),
                moeda(v(c))
            ));
        }
    }
    (avisos, notas)
}

/// O débito do mês sai direto do ICMS a recuperar (crédito do lançamento `debitos` na mesma conta do débito do
/// `creditos`, como na C D F, que tem saldo credor o ano todo): a compensação já está nele e não tem lançamento.
fn debito_direto_no_recuperar(est: &Value) -> bool {
    let conta = |valor: &str, lado: &str| {
        est["lancamentos"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|l| s(&l["valor"]) == valor)
            .map(|l| s(&l[lado]))
            .filter(|c| !c.is_empty())
    };
    matches!((conta("debitos", "credito"), conta("creditos", "debito")), (Some(a), Some(b)) if a == b)
}

/// Confere a apuração do IPI de um estabelecimento. Devolve (avisos, notas).
pub fn conferir_ipi(est: &Value, ipi: &Leitura, comp: &str) -> (Vec<String>, Vec<String>) {
    let v = |k: &str| ipi.valor(k);
    let n = s(&est["nome"]);
    let (mut avisos, mut notas) = (Vec::new(), Vec::new());
    if ipi.periodo.as_deref() != Some(comp) {
        avisos.push(format!(
            "{n}: o PDF do IPI é do período {}, não de {comp}! (arquivo na pasta errada?)",
            ipi.periodo.as_deref().unwrap_or("None")
        ));
    }
    let saldo = round2(
        v("ipi_saldo_ant") + v("ipi_creditos") + v("ipi_outros_cred")
            - v("ipi_debitos")
            - v("ipi_outros_deb"),
    );
    if saldo >= 0.0 && ((saldo - v("ipi_saldo_credor")).abs() > 0.01 || v("ipi_recolher") != 0.0) {
        avisos.push(format!(
            "IPI {n}: saldo anterior + créditos - débitos = {}, mas o PDF diz saldo credor {} e a recolher {}.",
            moeda(saldo),
            moeda(v("ipi_saldo_credor")),
            moeda(v("ipi_recolher"))
        ));
    }
    if saldo < 0.0 && (-saldo - v("ipi_recolher")).abs() > 0.01 {
        avisos.push(format!(
            "IPI {n}: débitos - créditos = {}, mas o IPI a recolher do PDF é {}.",
            moeda(-saldo),
            moeda(v("ipi_recolher"))
        ));
    }
    if v("ipi_saldo_credor") != 0.0 {
        notas.push(format!(
            "IPI {n}: sobra saldo credor de {} para o próximo mês (fica no IPI a recuperar).",
            moeda(v("ipi_saldo_credor"))
        ));
    }
    let usados = usados(est);
    for c in [
        "ipi_creditos",
        "ipi_outros_deb",
        "ipi_outros_cred",
        "ipi_compensado",
        "ipi_debitos",
    ] {
        if v(c) != 0.0 && !usados.contains(c) {
            let nome = CAMPOS_IPI
                .iter()
                .chain(CALCULADOS_IPI.iter())
                .find(|(k, _)| *k == c)
                .unwrap()
                .1;
            avisos.push(format!(
                "IPI {n}: {} = {} sem lançamento configurado: NÃO entra no TXT.",
                nome.to_lowercase(),
                moeda(v(c))
            ));
        }
    }
    (avisos, notas)
}

/// As linhas do TXT de um estabelecimento: um lançamento por valor, no último dia do mês; valor zero não entra.
pub fn montar_linhas(
    est: &Value,
    comp: &str,
    valores: &Map<String, Value>,
) -> Result<Vec<Vec<String>>, Erro> {
    let m: u32 = comp[..2].parse().unwrap_or(1);
    let a: i32 = comp[3..].parse().unwrap_or(2000);
    let data = format!("{:02}/{comp}", ultimo_dia(m, a));
    let cnpj = s(&est["cnpj"]);
    let mut linhas = Vec::new();
    for l in est["lancamentos"].as_array().into_iter().flatten() {
        let valor = s(&l["valor"]);
        let Some(v) = valores.get(&valor) else {
            return erro(format!(
                "Lançamento com valor '{valor}' desconhecido em efd_icms_empresas.json."
            ));
        };
        let v = round2(v.as_f64().unwrap_or(0.0));
        if v <= 0.0 {
            continue;
        }
        let modelo = s(&l["historico"]);
        let hist = formatar(
            &modelo,
            &[
                ("competencia", comp),
                ("mm", &comp[..2]),
                ("aaaa", &comp[3..]),
                ("cnpj", &cnpj),
            ],
        )
        .ok_or_else(|| Erro(format!("Histórico com um nome desconhecido: {modelo}")))?;
        linhas.push(vec![
            data.clone(),
            s(&l["debito"]),
            String::new(),
            s(&l["credito"]),
            String::new(),
            num_txt(v),
            hist,
            s(&est["filial"]),
        ]);
    }
    Ok(linhas)
}

pub fn montar_txt(linhas: &[Vec<String>]) -> String {
    linhas.iter().map(|l| l.join(";") + "\r\n").collect()
}

/// Um estabelecimento apurado: o do cadastro (sem os lançamentos do IPI, se faltou o PDF dele), o PDF e a apuração.
#[derive(Debug, Clone)]
pub struct Estabelecimento {
    pub est: Value,
    pub arquivo: String,
    pub apu: Leitura,
}

/// Resultado de `apurar`.
#[derive(Debug, Clone)]
pub struct Apuracao {
    pub estabelecimentos: Vec<Estabelecimento>,
    pub avisos: Vec<String>,
    pub notas: Vec<String>,
    pub linhas: Vec<Vec<String>>,
}

/// Acha e lê os PDFs, confere cada estabelecimento e monta as linhas, sem gravar nada.
pub fn apurar(
    emp: &Value,
    comp: &str,
    ler: &dyn Fn(&str) -> Result<String, Erro>,
) -> Result<Apuracao, Erro> {
    validar_comp(comp)?;
    let (mut achados, achados_ipi, mut avisos) = localizar(emp, comp, ler)?;
    let (mut notas, mut linhas, mut ests) = (Vec::new(), Vec::new(), Vec::new());
    let mut conhecidos = HashSet::new();
    for est in emp["estabelecimentos"].as_array().into_iter().flatten() {
        let cnpj = so_digitos(&s(&est["cnpj"]));
        conhecidos.insert(cnpj.clone());
        let nome = s(&est["nome"]);
        let Some((_, (arq, _, apu))) = achados.iter_mut().find(|(c, _)| *c == cnpj) else {
            if est["lancamentos"].as_array().is_some_and(|l| !l.is_empty()) {
                avisos.push(format!(
                    "{nome}: não achei o PDF da apuração ({}).",
                    s(&est["cnpj"])
                ));
            } else {
                notas.push(format!(
                    "{nome}: sem PDF no mês (estabelecimento sem lançamentos configurados)."
                ));
            }
            continue;
        };
        let (av, nt) = conferir(est, apu, comp);
        avisos.extend(av);
        notas.extend(nt);
        let com_ipi = usados(est).iter().any(|v| v.starts_with("ipi_"));
        let mut est = est.clone();
        if let Some((_, (arq_ipi, _, ipi))) = achados_ipi.iter().find(|(c, _)| *c == cnpj) {
            for (k, v) in &ipi.valores {
                apu.valores.insert(k.clone(), v.clone());
            }
            apu.arquivo_ipi = Some(arq_ipi.clone());
            let (av, nt) = conferir_ipi(&est, ipi, comp);
            avisos.extend(av);
            notas.extend(nt);
        } else if com_ipi {
            avisos.push(format!(
                "{nome}: não achei o PDF da apuração do IPI ({}): os lançamentos do IPI NÃO entram no TXT.",
                s(&est["cnpj"])
            ));
            let sem_ipi: Vec<Value> = est["lancamentos"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|l| !s(&l["valor"]).starts_with("ipi_"))
                .cloned()
                .collect();
            est["lancamentos"] = json!(sem_ipi);
        }
        linhas.extend(montar_linhas(&est, comp, &apu.valores)?);
        ests.push(Estabelecimento {
            est,
            arquivo: arq.clone(),
            apu: apu.clone(),
        });
    }
    for (cnpj, (arq, _, apu)) in achados.iter().chain(achados_ipi.iter()) {
        if !conhecidos.contains(cnpj) {
            avisos.push(format!(
                "PDF de CNPJ não cadastrado ({}): {}. NÃO entra no TXT.",
                apu.cnpj,
                caminho::nome(arq)
            ));
        }
    }
    if linhas.is_empty() {
        return erro(format!(
            "Todos os valores das apurações estão zerados: nada a lançar.\n{}",
            avisos.join("\n")
        ));
    }
    Ok(Apuracao {
        estabelecimentos: ests,
        avisos,
        notas,
        linhas,
    })
}

// ---------------------------------------------------------------- tela (textos)

/// Linhas da tabela do histórico da empresa (mês, a recolher, saldo credor, lançamentos, gerado em), do mais novo.
pub fn linhas_historico(emp: &Value, hist: &Value) -> Vec<[String; 5]> {
    let Some(Value::Object(dados)) = hist.get(s(&emp["nome"])) else {
        return Vec::new();
    };
    let mut meses: Vec<(&String, &Value)> = dados.iter().collect();
    // sorted(key=(ano, mês), reverse=True): estável, então empates ficam na ordem de entrada
    meses.sort_by(|x, y| {
        let k = |c: &str| {
            (
                c.chars().skip(3).collect::<String>(),
                c.chars().take(2).collect::<String>(),
            )
        };
        k(y.0).cmp(&k(x.0))
    });
    meses
        .into_iter()
        .map(|(comp, d)| {
            [
                comp.clone(),
                moeda(d["recolher"].as_f64().unwrap_or(0.0)),
                moeda(d["saldo_credor"].as_f64().unwrap_or(0.0)),
                texto_ou_vazio(d.get("lancamentos")),
                texto_ou_vazio(d.get("gerado_em")),
            ]
        })
        .collect()
}

/// `f"{moeda(x)[3:]:>15}"`: o valor sem o "R$ ".
fn coluna(x: Option<f64>) -> String {
    let t = x.map_or("-".to_string(), |x| moeda(x).chars().skip(3).collect());
    format!("{t:>15}")
}

/// O que "Simular" escreve no registro: estabelecimentos, apuração, notas, avisos, onde vai o TXT e as linhas.
pub fn texto_simulacao(emp: &Value, comp: &str, r: &Apuracao) -> Result<String, Erro> {
    let mut t = vec![format!("{}  -  {comp}\n", s(&emp["nome"]))];
    let ests = &r.estabelecimentos;
    for e in ests {
        let ipi = e
            .apu
            .arquivo_ipi
            .as_ref()
            .map_or(String::new(), |a| format!(" + {}", caminho::nome(a)));
        let filial = s(&e.est["filial"]);
        t.push(format!(
            "{:10} CNPJ {}  IE {}  filial {}  ({}{ipi})",
            s(&e.est["nome"]),
            e.apu.cnpj,
            e.apu.ie,
            if filial.is_empty() { "-" } else { &filial },
            caminho::nome(&e.arquivo)
        ));
    }
    let cab: String = ests
        .iter()
        .map(|e| {
            let n: String = s(&e.est["nome"]).chars().take(13).collect();
            format!("{n:>15}")
        })
        .collect();
    t.push(format!("\n{:42}{cab}", "APURAÇÃO (OPERAÇÕES PRÓPRIAS)"));
    for (c, nome) in CAMPOS.iter().chain(CALCULADOS.iter()) {
        let vals: Vec<f64> = ests.iter().map(|e| e.apu.valor(c)).collect();
        if c.starts_with("aj_") && vals.iter().all(|x| *x == 0.0) {
            continue;
        }
        let cols: String = vals.iter().map(|x| coluna(Some(*x))).collect();
        t.push(format!("{nome:42}{cols}"));
    }
    if ests.iter().any(|e| e.apu.arquivo_ipi.is_some()) {
        t.push(format!("\n{:42}{cab}", "APURAÇÃO DO IPI"));
        for (c, nome) in CAMPOS_IPI.iter().chain(CALCULADOS_IPI.iter()) {
            let cols: String = ests
                .iter()
                .map(|e| coluna(e.apu.valores.get(*c).and_then(Value::as_f64)))
                .collect();
            t.push(format!("{nome:42}{cols}"));
        }
    }
    if !r.notas.is_empty() {
        t.push(String::new());
        t.extend(r.notas.iter().map(|n| format!("  - {n}")));
    }
    if !r.avisos.is_empty() {
        t.push("\nAVISOS (conferir):".into());
        t.extend(r.avisos.iter().map(|a| format!("  ! {a}")));
    }
    t.push(format!(
        "\nTXT que será gerado em:\n{}\n",
        caminho_saida(emp, comp)?
    ));
    t.push(montar_txt(&r.linhas).trim_end().to_string());
    Ok(t.join("\n"))
}

/// (ICMS a recolher, saldo credor a transportar) somados dos estabelecimentos.
pub fn totais(r: &Apuracao) -> (f64, f64) {
    let soma = |k: &str| {
        round2(
            r.estabelecimentos
                .iter()
                .fold(0.0, |t, e| t + e.apu.valor(k)),
        )
    };
    (soma("recolher"), soma("saldo_transp"))
}

/// Texto da confirmação antes de gravar o TXT.
pub fn pergunta_gerar(emp: &Value, comp: &str, r: &Apuracao) -> Result<String, Erro> {
    let (recolher, saldo) = totais(r);
    let saida = caminho_saida(emp, comp)?;
    let mut msg = format!(
        "Gerar o TXT de {} {comp}?\n\n{} lançamentos\nICMS a recolher (total): {}\nSaldo credor a transportar: {}",
        s(&emp["nome"]),
        r.linhas.len(),
        moeda(recolher),
        moeda(saldo)
    );
    if !r.avisos.is_empty() {
        msg += &format!(
            "\n\nHá {} aviso(s) para conferir no registro.",
            r.avisos.len()
        );
    }
    if Path::new(&saida).exists() {
        msg += &format!(
            "\n\nO arquivo já existe e será SUBSTITUÍDO:\n{}",
            caminho::nome(&saida)
        );
    }
    Ok(msg)
}

/// Grava o TXT e os valores no histórico (`agora` = "dd/mm/aaaa hh:mm"). Devolve o TXT.
pub fn gravar(
    emp: &Value,
    comp: &str,
    r: &Apuracao,
    hist: &mut Value,
    arq_hist: &Path,
    agora: &str,
) -> Result<String, Erro> {
    let (recolher, saldo) = totais(r);
    let saida = caminho_saida(emp, comp)?;
    let txt = (|| {
        if let Some(pasta) = Path::new(&saida)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            std::fs::create_dir_all(pasta)?;
        }
        nucleo::arquivo::gravar(&saida, montar_txt(&r.linhas))
    })();
    txt.map_err(|e| Erro(format!("Não consegui gravar:\n{saida}\n{e}")))?;
    if !hist.is_object() {
        *hist = json!({});
    }
    let meses = hist
        .as_object_mut()
        .unwrap()
        .entry(s(&emp["nome"]))
        .or_insert_with(|| json!({}));
    if !meses.is_object() {
        *meses = json!({});
    }
    let mut por_est = Map::new();
    for e in &r.estabelecimentos {
        let mut d = Map::new();
        for c in [
            "debitos",
            "creditos",
            "estorno_cred",
            "compensado",
            "recolher",
            "saldo_transp",
        ] {
            d.insert(
                c.into(),
                e.apu.valores.get(c).cloned().unwrap_or(Value::Null),
            );
        }
        d.insert("arquivo".into(), json!(caminho::nome(&e.arquivo)));
        por_est.insert(s(&e.est["nome"]), Value::Object(d));
    }
    let d = json!({
        "recolher": recolher,
        "saldo_credor": saldo,
        "lancamentos": r.linhas.len(),
        "estabelecimentos": por_est,
        "txt": saida,
        "gerado_em": agora,
    });
    meses.as_object_mut().unwrap().insert(comp.to_string(), d);
    nucleo::json::gravar_sem_quebra(arq_hist, hist).map_err(|e| {
        Erro(format!(
            "Não consegui gravar o histórico:\n{}\n{e}",
            arq_hist.display()
        ))
    })?;
    Ok(saida)
}

/// (empresas, aviso): as do cadastro com a EFD ICMS ligada, no formato que a automação usa.
pub fn empresas_do_cadastro(base: &Path) -> (Vec<Value>, Option<String>) {
    match comum::empresas_ligadas(base, "efd_icms") {
        Ok(lista) if !lista.is_empty() => (lista, None),
        Ok(_) => (
            Vec::new(),
            Some("Nenhuma empresa do cadastro/ tem a EFD ICMS ligada.".into()),
        ),
        Err(e) => (Vec::new(), Some(e)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn leitura(debitos: f64, creditos: f64, saldo_ant: f64) -> Leitura {
        let saldo = debitos - creditos - saldo_ant;
        let mut valores = Map::new();
        for (c, _) in CAMPOS {
            valores.insert(c.to_string(), json!(0.0));
        }
        valores.insert("debitos".into(), json!(debitos));
        valores.insert("creditos".into(), json!(creditos));
        valores.insert("saldo_ant".into(), json!(saldo_ant));
        valores.insert("saldo_devedor".into(), json!(saldo.max(0.0)));
        valores.insert("recolher".into(), json!(saldo.max(0.0)));
        valores.insert("saldo_transp".into(), json!((-saldo).max(0.0)));
        valores.insert("compensado".into(), json!(debitos - saldo.max(0.0)));
        Leitura {
            periodo: Some("07/2026".into()),
            contribuinte: "EMPRESA TESTE".into(),
            cnpj: "11.222.333/0001-81".into(),
            ie: String::new(),
            valores,
            arquivo_ipi: None,
        }
    }

    /// Saldo credor o ano todo: o débito sai direto do ICMS a recuperar, sem compensação (C D F).
    fn direto() -> Value {
        json!({"nome": "MATRIZ", "filial": "15", "lancamentos": [
            {"valor": "creditos", "debito": "30", "credito": "622", "historico": "CREDITO {mm}-{aaaa}"},
            {"valor": "debitos", "debito": "426", "credito": "30", "historico": "DEBITO {mm}-{aaaa}"}
        ]})
    }

    #[test]
    fn debito_direto_no_recuperar_dispensa_a_compensacao() {
        let apu = leitura(1000.0, 3000.0, 500.0);
        let (avisos, _) = conferir(&direto(), &apu, "07/2026");
        assert!(avisos.is_empty(), "{avisos:?}");
        let linhas = montar_linhas(&direto(), "07/2026", &apu.valores).unwrap();
        assert_eq!(
            linhas.iter().map(|l| l.join(";")).collect::<Vec<_>>(),
            [
                "31/07/2026;30;;622;;3000,00;CREDITO 07-2026;15",
                "31/07/2026;426;;30;;1000,00;DEBITO 07-2026;15"
            ]
        );
    }

    #[test]
    fn debito_direto_com_saldo_devedor_avisa() {
        let apu = leitura(5000.0, 1000.0, 0.0);
        let (avisos, _) = conferir(&direto(), &apu, "07/2026");
        assert_eq!(
            avisos,
            ["MATRIZ: saldo devedor de R$ 4.000,00, mas o débito sai todo do ICMS a recuperar: falta lançar o ICMS a recolher."]
        );
    }

    #[test]
    fn sem_lancamento_de_compensacao_continua_avisando() {
        let mut est = direto();
        est["lancamentos"][1]["credito"] = json!("80");
        let apu = leitura(1000.0, 3000.0, 0.0);
        let (avisos, _) = conferir(&est, &apu, "07/2026");
        assert_eq!(
            avisos,
            ["MATRIZ: débito compensado com créditos = R$ 1.000,00 sem lançamento configurado: NÃO entra no TXT."]
        );
    }
}
