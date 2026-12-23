//! EFD Contribuições (porta do `Efd Contribuições/automacao_efd_contribuicoes.py`): para a empresa do cadastro
//! (`nucleo::cadastro`, adaptador "efd_contribuicoes": pasta, filial, saída e lançamentos com as contas) acha o
//! recibo de entrega da EFD-Contribuições do mês em `{pasta}\AAAA\MM-AAAA\` (qualquer PDF com "CONTRIBUI" no
//! nome ou numa pasta "CONTRIBUI..."), lê os valores do regime não-cumulativo de PIS e COFINS e gera o TXT
//! `data;debito;;credito;;valor;historico;filial` com os lançamentos do cadastro, no último dia do mês.
//!
//! O PDF é lido pelo `leitura::pdf` (pdfium); o resto é o mesmo do `.py`, conferido pelo teste
//! `paridade_efd_contribuicoes.rs`, que lê os mesmos recibos com o pypdf e com o pdfium.

pub mod tela;

use crate::caminho;
use crate::comum::{self, arquivos, formatar, linhas_py, mtime, round2, ultimo_dia};
pub use crate::comum::{
    comp_valida, empresas_pedidas, mes_anterior, moeda, num_txt, sem_acento, valor_br,
};
use nucleo::py::texto_ou_vazio;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::fmt;
use std::path::Path;

pub const HISTORICO: &str = "efd_historico.json";

/// valores lidos do recibo: {tributo}_{campo}, tributo = pis | cofins
pub const CAMPOS: [(&str, &str); 6] = [
    ("credito", "Crédito disponível do período"),
    ("apurada", "Contribuição apurada"),
    ("descontado", "Créditos descontados"),
    ("deducoes", "Retenções e outras deduções"),
    ("recolher", "Contribuição a recolher"),
    ("saldo", "Saldo de créditos para períodos futuros"),
];

/// (trecho do rótulo sem acento, campo); vale o primeiro que aparecer na linha
const ROTULOS: [(&str, Option<&str>); 8] = [
    ("CREDITO DISPONIVEL", Some("credito")),
    ("CONTRIBUICAO APURADA SOBRE RECEITAS", None),
    ("CONTRIBUICAO APURADA", Some("apurada")),
    ("CREDITOS DESCONTADOS", Some("descontado")),
    ("RETENCOES E OUTRAS DEDUCOES", Some("deducoes")),
    ("PREVIDENCIARIA A RECOLHER", Some("prev_recolher")),
    ("A RECOLHER", Some("recolher")),
    ("PERIODOS FUTUROS", Some("saldo")),
];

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

// ---------------------------------------------------------------- recibo

/// O recibo lido: identificação e valores (`pis_*`, `cofins_*`, `cum_*`, `prev_recolher`), na ordem em que
/// aparecem no PDF.
#[derive(Debug, Clone, PartialEq)]
pub struct Recibo {
    pub periodo: Option<String>,
    pub contribuinte: String,
    pub cnpj: String,
    pub tipo: String,
    pub valores: Map<String, Value>,
}

impl Recibo {
    pub fn valor(&self, k: &str) -> f64 {
        self.valores.get(k).and_then(Value::as_f64).unwrap_or(0.0)
    }
}

/// `str.title()` do Python: maiúscula no começo de cada palavra, o resto minúsculo.
fn titulo(t: &str) -> String {
    let mut s = String::new();
    let mut antes_letra = false;
    for c in t.chars() {
        if antes_letra {
            s.extend(c.to_lowercase());
        } else {
            s.extend(c.to_uppercase());
        }
        antes_letra = c.is_alphabetic();
    }
    s
}

/// O recibo a partir do texto do PDF (`nome` = nome do arquivo, para as mensagens).
pub fn ler_recibo_texto(texto: &str, nome: &str) -> Result<Recibo, Erro> {
    let t = sem_acento(texto);
    if !t.contains("RECIBO DE ENTREGA") || !t.contains("CONTRIBUICOES") {
        return erro(format!(
            "{nome} não é um recibo de entrega da EFD-Contribuições."
        ));
    }
    let re = |p: &str| Regex::new(p).expect("regex do recibo");
    let periodo =
        re(r"PERIODO DE APURACAO:\s*(\d{2})/(\d{2})/(\d{4})\s*A\s*(\d{2})/(\d{2})/(\d{4})")
            .captures(&t)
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
    let tipo = re(r"TIPO:\s*(\w+)")
        .captures(&t)
        .map(|m| titulo(&m[1]))
        .unwrap_or_default();

    let numeros = re(r"R\$\s*(-?[\d.]+,\d{2})");
    let mut valores = Map::new();
    let mut secao: Option<&str> = None;
    for linha in linhas_py(&t) {
        if linha.contains("NAO-CUMULATIVO") {
            secao = Some("nc");
            continue;
        }
        if linha.contains("REGIME DE APURACAO CUMULATIVO") {
            secao = Some("cum");
            continue;
        }
        if linha.contains("PREVIDENCIARIA SOBRE RECEITAS") {
            secao = Some("prev");
            continue;
        }
        let nums: Vec<&str> = numeros
            .captures_iter(linha)
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        let Some(secao) = secao.filter(|_| !nums.is_empty()) else {
            continue;
        };
        let Some(campo) = ROTULOS
            .iter()
            .find(|(rot, _)| linha.contains(rot))
            .and_then(|(_, c)| *c)
        else {
            continue;
        };
        let v = |t: &str| json!(valor_br(t).unwrap_or(0.0));
        if campo == "prev_recolher" {
            valores.insert("prev_recolher".into(), v(nums[nums.len() - 1]));
            continue;
        }
        if secao == "prev" || nums.len() < 2 {
            continue;
        }
        let prefixo = if secao == "nc" { "" } else { "cum_" };
        valores.insert(format!("{prefixo}pis_{campo}"), v(nums[0]));
        valores.insert(format!("{prefixo}cofins_{campo}"), v(nums[1]));
    }
    let falta: Vec<String> = ["pis", "cofins"]
        .iter()
        .flat_map(|t| {
            ["credito", "apurada", "descontado", "deducoes", "recolher"]
                .iter()
                .map(move |c| format!("{t}_{c}"))
        })
        .filter(|k| !valores.contains_key(k))
        .collect();
    if !falta.is_empty() {
        return erro(format!(
            "Não achei no recibo os valores: {} (layout do PDF diferente?).",
            falta.join(", ")
        ));
    }
    valores.entry("pis_saldo").or_insert(json!(0.0));
    valores.entry("cofins_saldo").or_insert(json!(0.0));
    Ok(Recibo {
        periodo,
        contribuinte,
        cnpj,
        tipo,
        valores,
    })
}

/// Lê o recibo do PDF (texto pelo pdfium).
pub fn ler_recibo(arq: &str) -> Result<Recibo, Erro> {
    let nome = caminho::nome(arq);
    let texto = leitura::pdf::texto(Path::new(arq))
        .map_err(|e| Erro(format!("Não consegui ler o PDF {nome}: {e}")))?;
    ler_recibo_texto(&texto, &nome)
}

/// Acha e lê o recibo do mês: os PDFs com "CONTRIBUI" no nome ou numa pasta "CONTRIBUI...", ficando com os que
/// são de fato o recibo de entrega. Devolve (arquivo, recibo lido, avisos). `ler` lê um PDF (o `ler_recibo`).
pub fn localizar(
    emp: &Value,
    comp: &str,
    ler: &dyn Fn(&str) -> Result<Recibo, Erro>,
) -> Result<(String, Recibo, Vec<String>), Erro> {
    let pasta = pasta_mes(emp, comp);
    if !Path::new(&pasta).is_dir() {
        return erro(format!("Pasta do mês não encontrada:\n{pasta}"));
    }
    let mut todos = Vec::new();
    arquivos(Path::new(&pasta), "", &mut todos);
    let mut candidatos: Vec<(String, f64)> = todos
        .into_iter()
        .filter(|(arq, rel)| {
            Path::new(arq)
                .extension()
                .is_some_and(|e| e.to_string_lossy().to_lowercase() == "pdf")
                && sem_acento(rel).contains("CONTRIBUI")
        })
        .map(|(_, rel)| {
            let arq = caminho::juntar(&pasta, &[&rel]);
            let t = mtime(Path::new(&arq));
            (arq, t)
        })
        .collect();
    let com_recibo = |arq: &str| sem_acento(&caminho::nome(arq)).contains("RECIBO");
    candidatos.sort_by(|a, b| {
        (!com_recibo(&a.0))
            .cmp(&!com_recibo(&b.0))
            .then(b.1.total_cmp(&a.1))
    });
    let (mut recibos, mut erros) = (Vec::new(), Vec::new());
    for (arq, t) in candidatos {
        match ler(&arq) {
            Ok(r) => recibos.push((arq, t, r)),
            Err(e) if com_recibo(&arq) => erros.push(e.0),
            Err(_) => {}
        }
    }
    if recibos.is_empty() {
        if !erros.is_empty() {
            return erro(erros.join("\n"));
        }
        return erro(format!("Nenhum recibo da EFD-Contribuições em\n{pasta}"));
    }
    let mut avisos = Vec::new();
    if recibos.iter().any(|r| r.2.periodo.as_deref() == Some(comp)) {
        recibos.retain(|r| r.2.periodo.as_deref() == Some(comp));
    }
    if recibos.len() > 1 {
        // retificadora: fica com o mais recente, mas avisa
        recibos.sort_by(|a, b| b.1.total_cmp(&a.1));
        let outros: Vec<String> = recibos[1..].iter().map(|r| caminho::nome(&r.0)).collect();
        avisos.push(format!(
            "Há mais de um recibo de {comp} na pasta; usei o mais recente ({}). Outros: {}",
            caminho::nome(&recibos[0].0),
            outros.join(", ")
        ));
    }
    let (arq, _, rec) = recibos.swap_remove(0);
    Ok((arq, rec, avisos))
}

// ---------------------------------------------------------------- crédito separado pela base

/// Linha do detalhamento da base de cálculo do crédito (M105) que é serviço tomado.
const LINHA_SERVICOS: &str = "03 AQUISICAO DE SERVICOS";
/// Linhas da base que são mercadoria para revenda ou devolução de venda.
const LINHAS_REVENDA: [&str; 2] = ["01 AQUISICAO DE BENS PARA REVENDA", "12 DEVOLUCAO DE VENDA"];

/// Partes do crédito que a empresa pode lançar em contas separadas (`{tributo}_credito_{parte}`): em pares, a que
/// sai da base do demonstrativo e o resto do crédito.
const PARTES: [(&str, &str); 2] = [("servicos", "bens"), ("revenda", "materia_prima")];

/// O que o Demonstrativo dos Créditos dá: o período e o crédito (PIS, COFINS) dos serviços tomados e o da revenda
/// com as devoluções.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Demonstrativo {
    pub periodo: Option<String>,
    pub servicos: (f64, f64),
    pub revenda: (f64, f64),
}

fn usa_partes(emp: &Value, (parte, resto): (&str, &str)) -> bool {
    emp["lancamentos"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|l| {
            let v = s(&l["valor"]);
            v.ends_with(&format!("_credito_{parte}")) || v.ends_with(&format!("_credito_{resto}"))
        })
}

/// A empresa lança o crédito separado: bens e serviços (`{tributo}_credito_bens` / `_servicos`) ou matéria-prima e
/// revenda (`_materia_prima` / `_revenda`).
pub fn separa_credito(emp: &Value) -> bool {
    PARTES.iter().any(|p| usa_partes(emp, *p))
}

/// Crédito de serviços tomados e de revenda (PIS, COFINS) do "Demonstração dos Créditos Apurados no Período" do
/// visualizador da EFD-Contribuições: em cada tipo de crédito, a base da linha 03 (serviços utilizados como
/// insumo), da 01 (revenda) e da 12 (devolução de vendas) × a alíquota, arredondado. `None` se o texto não é o
/// demonstrativo.
pub fn ler_demonstrativo(texto: &str) -> Option<Demonstrativo> {
    let t = sem_acento(texto);
    if !t.contains("DEMONSTRACAO DOS CREDITOS") {
        return None;
    }
    let periodo = Regex::new(r"PERIODO DE APURACAO:\s*\d{2}/(\d{2})/(\d{4})")
        .expect("regex do período")
        .captures(&t)
        .map(|m| format!("{}/{}", &m[1], &m[2]));
    let aliq = Regex::new(r"(\d+,\d{4})").expect("regex da alíquota");
    let valor = Regex::new(r"(-?[\d.]+,\d{2})\b").expect("regex do valor");
    let mut aliquotas = (0.0, 0.0);
    let mut d = Demonstrativo {
        periodo,
        ..Default::default()
    };
    for linha in linhas_py(&t) {
        if linha.contains("ALIQUOTA DO CREDITO") {
            let a: Vec<f64> = aliq
                .captures_iter(linha)
                .filter_map(|c| valor_br(&c[1]))
                .collect();
            if a.len() >= 2 {
                aliquotas = (a[0], a[1]);
            }
            continue;
        }
        let l = linha.trim_start();
        let parte = if l.starts_with(LINHA_SERVICOS) {
            &mut d.servicos
        } else if LINHAS_REVENDA.iter().any(|x| l.starts_with(x)) {
            &mut d.revenda
        } else {
            continue;
        };
        let v: Vec<f64> = valor
            .captures_iter(linha)
            .filter_map(|c| valor_br(&c[1]))
            .collect();
        if v.len() >= 2 {
            parte.0 = round2(parte.0 + round2(v[v.len() - 2] * aliquotas.0 / 100.0));
            parte.1 = round2(parte.1 + round2(v[v.len() - 1] * aliquotas.1 / 100.0));
        }
    }
    Some(d)
}

/// Acha o Demonstrativo dos Créditos do mês entre os PDFs da EFD-Contribuições (o mais recente do período).
pub fn localizar_demonstrativo(
    emp: &Value,
    comp: &str,
    ler_texto: &dyn Fn(&str) -> Result<String, String>,
) -> Option<(String, Demonstrativo)> {
    let pasta = pasta_mes(emp, comp);
    let mut todos = Vec::new();
    arquivos(Path::new(&pasta), "", &mut todos);
    let mut achados: Vec<(String, f64, Demonstrativo)> = todos
        .into_iter()
        .filter(|(arq, rel)| {
            Path::new(arq)
                .extension()
                .is_some_and(|e| e.to_string_lossy().to_lowercase() == "pdf")
                && sem_acento(rel).contains("CONTRIBUI")
        })
        .filter_map(|(_, rel)| {
            let arq = caminho::juntar(&pasta, &[&rel]);
            let d = ler_demonstrativo(&ler_texto(&arq).ok()?)?;
            (d.periodo.as_deref() == Some(comp)).then(|| {
                let t = mtime(Path::new(&arq));
                (arq, t, d)
            })
        })
        .collect();
    achados.sort_by(|a, b| b.1.total_cmp(&a.1));
    achados.into_iter().next().map(|(a, _, v)| (a, v))
}

/// Põe no recibo as partes do crédito (`{tributo}_credito_servicos` e `_bens`, `_revenda` e `_materia_prima`): a que
/// sai do demonstrativo e o resto do crédito disponível. Sem o demonstrativo, o crédito todo vai no resto (bens ou
/// matéria-prima). Devolve os avisos das partes que a empresa usa.
pub fn separar_credito(rec: &mut Recibo, demo: Option<&Demonstrativo>, emp: &Value) -> Vec<String> {
    let mut avisos = Vec::new();
    let vazio = Demonstrativo::default();
    let d = demo.unwrap_or(&vazio);
    for (par, (pis, cofins)) in PARTES.into_iter().zip([d.servicos, d.revenda]) {
        if !usa_partes(emp, par) {
            continue;
        }
        let (parte, resto) = par;
        for (t, mut v) in [("pis", pis), ("cofins", cofins)] {
            let credito = rec.valor(&format!("{t}_credito"));
            if v > credito + 0.005 {
                avisos.push(format!(
                    "{}: crédito de {} do demonstrativo ({}) maior que o crédito disponível do recibo ({}); usei o do recibo.",
                    t.to_uppercase(),
                    if parte == "servicos" { "serviços" } else { parte },
                    moeda(v),
                    moeda(credito)
                ));
                v = credito;
            }
            rec.valores
                .insert(format!("{t}_credito_{parte}"), json!(round2(v)));
            rec.valores
                .insert(format!("{t}_credito_{resto}"), json!(round2(credito - v)));
        }
    }
    avisos
}

// ---------------------------------------------------------------- conferência e TXT

/// Confere as contas do recibo e se todo valor diferente de zero tem lançamento. Devolve (avisos, notas): avisos
/// são problemas a conferir; notas são só informação.
pub fn conferir(rec: &Recibo, comp: &str, emp: &Value) -> (Vec<String>, Vec<String>) {
    let v = |k: &str| rec.valor(k);
    let (mut avisos, mut notas) = (Vec::new(), Vec::new());
    if rec.periodo.as_deref() != Some(comp) {
        avisos.push(format!(
            "O recibo é do período {}, não de {comp}! (arquivo na pasta errada?)",
            rec.periodo.as_deref().unwrap_or("None")
        ));
    }
    if !rec.tipo.is_empty() && rec.tipo.to_lowercase() != "original" {
        notas.push(format!("Recibo do tipo {}.", rec.tipo));
    }
    for t in ["pis", "cofins"] {
        let tt = t.to_uppercase();
        let k = |c: &str| format!("{t}_{c}");
        let calc = round2(v(&k("apurada")) - v(&k("descontado")) - v(&k("deducoes")));
        if (calc - v(&k("recolher"))).abs() > 0.01 {
            avisos.push(format!(
                "{tt}: apurado - descontado - deduções = {}, mas o recibo diz a recolher {}.",
                moeda(calc),
                moeda(v(&k("recolher")))
            ));
        }
        let sobra = round2(v(&k("credito")) - v(&k("descontado")));
        if sobra < 0.0 {
            notas.push(format!(
                "{tt}: descontou {} a mais que o crédito do mês (usou saldo de meses anteriores).",
                moeda(-sobra)
            ));
        } else if (sobra - v(&k("saldo"))).abs() > 0.01 {
            avisos.push(format!(
                "{tt}: crédito - descontado = {}, mas o saldo para períodos futuros é {}.",
                moeda(sobra),
                moeda(v(&k("saldo")))
            ));
        }
        if v(&k("saldo")) != 0.0 {
            notas.push(format!(
                "{tt}: sobra crédito de {} para os próximos meses (fica na conta a recuperar).",
                moeda(v(&k("saldo")))
            ));
        }
    }
    let usados: Vec<String> = emp["lancamentos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| s(&l["valor"]))
        .collect();
    for k in ["cum_pis_apurada", "cum_cofins_apurada", "prev_recolher"] {
        if v(k) != 0.0 && !usados.iter().any(|u| u == k) {
            let onde = if k.starts_with("cum") {
                "regime cumulativo"
            } else {
                "INSS sobre receita"
            };
            avisos.push(format!(
                "Recibo tem valor no {onde} ({}): NÃO entra no TXT.",
                moeda(v(k))
            ));
        }
    }
    for t in ["pis", "cofins"] {
        for c in ["credito", "apurada", "descontado", "deducoes"] {
            let k = format!("{t}_{c}");
            let separado = c == "credito"
                && PARTES
                    .iter()
                    .any(|(_, resto)| usados.contains(&format!("{k}_{resto}")));
            if v(&k) != 0.0 && !usados.contains(&k) && !separado {
                let nome = CAMPOS.iter().find(|(id, _)| *id == c).unwrap().1;
                avisos.push(format!(
                    "{} {} = {} sem lançamento configurado: NÃO entra no TXT.",
                    t.to_uppercase(),
                    nome.to_lowercase(),
                    moeda(v(&k))
                ));
            }
        }
        // regime cumulativo lançado pela empresa (C D F): a retenção também tem de ter lançamento
        let cum = |c: &str| format!("cum_{t}_{c}");
        if usados.contains(&cum("apurada")) {
            if v(&cum("deducoes")) != 0.0 && !usados.contains(&cum("deducoes")) {
                avisos.push(format!(
                    "{} cumulativo: retenções e outras deduções = {} sem lançamento configurado: NÃO entra no TXT.",
                    t.to_uppercase(),
                    moeda(v(&cum("deducoes")))
                ));
            }
            let dif = round2(v(&cum("apurada")) - v(&cum("deducoes")) - v(&cum("recolher")));
            if dif.abs() > 0.01 {
                avisos.push(format!(
                    "{} cumulativo: apurada - deduções não bate com o a recolher (diferença de {}).",
                    t.to_uppercase(),
                    moeda(dif)
                ));
            }
        }
    }
    (avisos, notas)
}

/// As linhas do TXT: um lançamento por valor do recibo, no último dia do mês; valor zero não entra.
pub fn montar_linhas(
    emp: &Value,
    comp: &str,
    valores: &Map<String, Value>,
) -> Result<Vec<Vec<String>>, Erro> {
    let m: u32 = comp[..2].parse().unwrap_or(1);
    let a: i32 = comp[3..].parse().unwrap_or(2000);
    let data = format!("{:02}/{comp}", ultimo_dia(m, a));
    let mut linhas = Vec::new();
    for l in emp["lancamentos"].as_array().into_iter().flatten() {
        let valor = s(&l["valor"]);
        let Some(v) = valores.get(&valor) else {
            // regime cumulativo configurado na empresa, mas o recibo do mês não tem a seção: nada a lançar
            if valor.starts_with("cum_") {
                continue;
            }
            return erro(format!(
                "Lançamento com valor '{valor}' desconhecido em efd_empresas.json."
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
            s(&emp["filial"]),
        ]);
    }
    Ok(linhas)
}

pub fn montar_txt(linhas: &[Vec<String>]) -> String {
    linhas.iter().map(|l| l.join(";") + "\r\n").collect()
}

/// Resultado de `apurar`.
#[derive(Debug, Clone)]
pub struct Apuracao {
    pub arquivo: String,
    pub recibo: Recibo,
    pub avisos: Vec<String>,
    pub notas: Vec<String>,
    pub linhas: Vec<Vec<String>>,
}

/// Acha e lê o recibo, confere e monta as linhas, sem gravar nada.
pub fn apurar(
    emp: &Value,
    comp: &str,
    ler: &dyn Fn(&str) -> Result<Recibo, Erro>,
) -> Result<Apuracao, Erro> {
    let texto = |arq: &str| leitura::pdf::texto(Path::new(arq)).map_err(|e| e.to_string());
    apurar_com(emp, comp, ler, &texto)
}

/// O `apurar` com o leitor de texto do Demonstrativo dos Créditos (só usado pela empresa que separa o
/// crédito em bens e serviços ou em matéria-prima e revenda).
pub fn apurar_com(
    emp: &Value,
    comp: &str,
    ler: &dyn Fn(&str) -> Result<Recibo, Erro>,
    ler_texto: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Apuracao, Erro> {
    validar_comp(comp)?;
    let (arquivo, mut recibo, mut avisos) = localizar(emp, comp, ler)?;
    let mut notas_demo = Vec::new();
    if separa_credito(emp) {
        let revenda = usa_partes(emp, PARTES[1]);
        let achado = localizar_demonstrativo(emp, comp, ler_texto);
        match &achado {
            Some((arq, _)) => notas_demo.push(format!(
                "Crédito de {} pelo Demonstrativo dos Créditos ({}).",
                if revenda {
                    "revenda e devolução"
                } else {
                    "serviços tomados"
                },
                caminho::nome(arq)
            )),
            None => avisos.push(format!(
                "Demonstrativo dos Créditos de {comp} não encontrado na pasta: o crédito todo foi como {}.",
                if revenda {
                    "matéria-prima (sem separar a revenda e as devoluções)"
                } else {
                    "bens (sem separar os serviços tomados)"
                }
            )),
        }
        avisos.extend(separar_credito(
            &mut recibo,
            achado.as_ref().map(|(_, d)| d),
            emp,
        ));
    }
    let (av, mut notas) = conferir(&recibo, comp, emp);
    avisos.extend(av);
    notas.extend(notas_demo);
    let linhas = montar_linhas(emp, comp, &recibo.valores)?;
    if linhas.is_empty() {
        return erro("Todos os valores do recibo estão zerados: nada a lançar.");
    }
    Ok(Apuracao {
        arquivo,
        recibo,
        avisos,
        notas,
        linhas,
    })
}

// ---------------------------------------------------------------- tela (textos)

/// Linhas da tabela do histórico da empresa (mês, PIS, COFINS, recibo, gerado em), do mais novo.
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
                moeda(d["pis_recolher"].as_f64().unwrap_or(0.0)),
                moeda(d["cofins_recolher"].as_f64().unwrap_or(0.0)),
                texto_ou_vazio(d.get("arquivo")),
                texto_ou_vazio(d.get("gerado_em")),
            ]
        })
        .collect()
}

/// O que "Simular" escreve no registro: recibo, valores, notas, avisos, onde vai o TXT e as linhas.
pub fn texto_simulacao(emp: &Value, comp: &str, r: &Apuracao) -> Result<String, Erro> {
    let rec = &r.recibo;
    let mut t = vec![
        format!("{}  -  {comp}", s(&emp["nome"])),
        format!("Recibo: {}", r.arquivo),
        format!(
            "Contribuinte: {}  CNPJ {}  ({}, período {})\n",
            rec.contribuinte,
            rec.cnpj,
            rec.tipo,
            rec.periodo.as_deref().unwrap_or("None")
        ),
        format!("{:42}{:>16}{:>16}", "NÃO-CUMULATIVO", "PIS", "COFINS"),
    ];
    for (c, nome) in CAMPOS {
        t.push(format!(
            "{nome:42}{:>16}{:>16}",
            moeda(rec.valor(&format!("pis_{c}"))),
            moeda(rec.valor(&format!("cofins_{c}")))
        ));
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

/// Texto da confirmação antes de gravar o TXT.
pub fn pergunta_gerar(emp: &Value, comp: &str, r: &Apuracao) -> Result<String, Erro> {
    let saida = caminho_saida(emp, comp)?;
    let mut msg = format!(
        "Gerar o TXT de {} {comp}?\n\n{} lançamentos\nPIS a recolher: {}\nCOFINS a recolher: {}",
        s(&emp["nome"]),
        r.linhas.len(),
        moeda(r.recibo.valor("pis_recolher")),
        moeda(r.recibo.valor("cofins_recolher"))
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

/// Grava o TXT e os valores do recibo no histórico (`agora` = "dd/mm/aaaa hh:mm"). Devolve o TXT.
pub fn gravar(
    emp: &Value,
    comp: &str,
    r: &Apuracao,
    hist: &mut Value,
    arq_hist: &Path,
    agora: &str,
) -> Result<String, Erro> {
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
    let mut d = Map::new();
    for t in ["pis", "cofins"] {
        for (c, _) in CAMPOS {
            let k = format!("{t}_{c}");
            d.insert(
                k.clone(),
                r.recibo.valores.get(&k).cloned().unwrap_or(Value::Null),
            );
        }
    }
    d.insert("arquivo".into(), json!(caminho::nome(&r.arquivo)));
    d.insert("txt".into(), json!(saida));
    d.insert("gerado_em".into(), json!(agora));
    meses
        .as_object_mut()
        .unwrap()
        .insert(comp.to_string(), Value::Object(d));
    nucleo::json::gravar_sem_quebra(arq_hist, hist).map_err(|e| {
        Erro(format!(
            "Não consegui gravar o histórico:\n{}\n{e}",
            arq_hist.display()
        ))
    })?;
    Ok(saida)
}

/// (empresas, aviso): as do cadastro com a EFD Contribuições ligada, no formato que a automação usa.
pub fn empresas_do_cadastro(base: &Path) -> (Vec<Value>, Option<String>) {
    match comum::empresas_ligadas(base, "efd_contribuicoes") {
        Ok(lista) if !lista.is_empty() => (lista, None),
        Ok(_) => (
            Vec::new(),
            Some("Nenhuma empresa do cadastro/ tem a EFD Contribuições ligada.".into()),
        ),
        Err(e) => (Vec::new(), Some(e)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Recibo com os dois regimes (empresa de mentira; desenho do recibo da EFD-Contribuições 6.2.0).
    const RECIBO: &str = "RECIBO DE ENTREGA DE ESCRITURAÇÃO FISCAL DIGITAL - CONTRIBUIÇÕES
Contribuinte: EMPRESA TESTE LTDA
CNPJ: 11.222.333/0001-81 SCP: Tipo: Original
Período de apuração: 01/09/2026 a 30/09/2026
REGIME DE APURAÇÃO NÃO-CUMULATIVO
Valor Total do crédito disponível relativo ao período R$ 100,00 R$ 400,00
Valor Total da Contribuição Apurada R$ 300,00 R$ 1.200,00
(-) Valor total dos créditos descontados R$ 100,00 R$ 400,00
(-) Valor total de retenções e outras deduções R$ 50,00 R$ 200,00
= Valor da contribuição Social a Recolher R$ 150,00 R$ 600,00
Saldo de créditos relativo ao período a utilizar em períodos futuros R$ 0,00 R$ 0,00
REGIME DE APURAÇÃO CUMULATIVO
Valor Total da Contribuição Apurada R$ 65,00 R$ 300,00
(-) Valor total de retenções e outras deduções R$ 15,00 R$ 70,00
= Valor da Contribuição Social a Recolher R$ 50,00 R$ 230,00
APURAÇÃO DA CONTRIBUIÇÃO PREVIDENCIARIA SOBRE RECEITAS
Valor Total da Contribuição Apurada sobre Receitas R$ 0,00
Valor da Contribuição Previdenciária a Recolher R$ 0,00";

    fn lanc(valor: &str, d: &str, c: &str) -> Value {
        json!({"valor": valor, "debito": d, "credito": c, "historico": format!("{valor} {{mm}}-{{aaaa}}")})
    }

    fn empresa(cumulativo: bool) -> Value {
        let mut l = vec![
            lanc("pis_credito", "41", "624"),
            lanc("pis_apurada", "429", "179"),
            lanc("pis_descontado", "179", "41"),
            lanc("pis_deducoes", "179", "37"),
            lanc("cofins_credito", "40", "625"),
            lanc("cofins_apurada", "428", "180"),
            lanc("cofins_descontado", "180", "40"),
            lanc("cofins_deducoes", "180", "36"),
        ];
        if cumulativo {
            l.push(lanc("cum_pis_apurada", "429", "179"));
            l.push(lanc("cum_pis_deducoes", "179", "37"));
            l.push(lanc("cum_cofins_apurada", "428", "180"));
            l.push(lanc("cum_cofins_deducoes", "180", "36"));
        }
        json!({"filial": "15", "lancamentos": l})
    }

    #[test]
    fn cumulativo_configurado_entra_no_txt() {
        let r = ler_recibo_texto(RECIBO, "recibo.pdf").unwrap();
        let emp = empresa(true);
        let (avisos, _) = conferir(&r, "09/2026", &emp);
        assert!(avisos.is_empty(), "{avisos:?}");
        let linhas = montar_linhas(&emp, "09/2026", &r.valores).unwrap();
        let txt: Vec<String> = linhas.iter().map(|l| l.join(";")).collect();
        assert!(txt.contains(&"30/09/2026;429;;179;;65,00;cum_pis_apurada 09-2026;15".to_string()));
        assert!(
            txt.contains(&"30/09/2026;180;;36;;70,00;cum_cofins_deducoes 09-2026;15".to_string())
        );
        assert_eq!(linhas.len(), 12);
    }

    #[test]
    fn cumulativo_sem_lancamento_continua_avisando() {
        let r = ler_recibo_texto(RECIBO, "recibo.pdf").unwrap();
        let emp = empresa(false);
        let (avisos, _) = conferir(&r, "09/2026", &emp);
        assert_eq!(
            avisos,
            [
                "Recibo tem valor no regime cumulativo (R$ 65,00): NÃO entra no TXT.",
                "Recibo tem valor no regime cumulativo (R$ 300,00): NÃO entra no TXT."
            ]
        );
        assert_eq!(montar_linhas(&emp, "09/2026", &r.valores).unwrap().len(), 8);
    }

    #[test]
    fn cumulativo_sem_retencao_configurada_avisa() {
        let r = ler_recibo_texto(RECIBO, "recibo.pdf").unwrap();
        let mut emp = empresa(true);
        let l = emp["lancamentos"].as_array_mut().unwrap();
        l.retain(|x| x["valor"] != "cum_pis_deducoes");
        let (avisos, _) = conferir(&r, "09/2026", &emp);
        assert_eq!(
            avisos,
            ["PIS cumulativo: retenções e outras deduções = R$ 15,00 sem lançamento configurado: NÃO entra no TXT."]
        );
    }

    #[test]
    fn mes_sem_cumulativo_nao_lanca_nada_dele() {
        let so_nc: String = RECIBO
            .lines()
            .take_while(|l| !l.starts_with("REGIME DE APURAÇÃO CUMULATIVO"))
            .collect::<Vec<_>>()
            .join("\n");
        let r = ler_recibo_texto(&so_nc, "recibo.pdf").unwrap();
        let emp = empresa(true);
        assert!(conferir(&r, "09/2026", &emp).0.is_empty());
        assert_eq!(montar_linhas(&emp, "09/2026", &r.valores).unwrap().len(), 8);
    }

    /// Demonstrativo de mentira, no desenho do visualizador 6.2.0 (dois tipos de crédito).
    const DEMONSTRATIVO: &str = "DEMONSTRAÇÃO DOS CRÉDITOS APURADOS NO PERÍODO
Contribuinte: EMPRESA TESTE LTDA
Período de Apuração: 01/09/2026 a 30/09/2026
Crédito vinculado à receita tributada no mercado interno - Alíquota Básica
1. Código do Tipo de Crédito 101 101
2. Base de Cálculo do Crédito em Reais 3.000,00 3.000,00
4. Alíquota do Crédito 1,6500 7,6000
5. Valor Total do Crédito Apurado 49,50 228,00
01 Aquisição de bens para revenda 1.000,00 1.000,00
03 Aquisição de serviços utilizados como insumo 2.000,00 2.000,00
Crédito vinculado à receita tributada no mercado interno - Alíquotas Diferenciadas
1. Código do Tipo de Crédito 102 102
4. Alíquota do Crédito 0,6500 3,0000
03 Aquisição de serviços utilizados como insumo 100,00 100,00";

    fn empresa_separada() -> Value {
        let mut emp = empresa(true);
        let l = emp["lancamentos"].as_array_mut().unwrap();
        for x in l.iter_mut() {
            if x["valor"] == "pis_credito" {
                x["valor"] = json!("pis_credito_bens");
            }
            if x["valor"] == "cofins_credito" {
                x["valor"] = json!("cofins_credito_bens");
            }
        }
        l.push(lanc("pis_credito_servicos", "41", "12179"));
        l.push(lanc("cofins_credito_servicos", "40", "12180"));
        emp
    }

    #[test]
    fn demonstrativo_da_o_credito_de_servicos() {
        // 2.000 × 1,65% + 100 × 0,65% = 33,65; 2.000 × 7,6% + 100 × 3% = 155,00
        assert_eq!(
            ler_demonstrativo(DEMONSTRATIVO),
            Some(Demonstrativo {
                periodo: Some("09/2026".into()),
                servicos: (33.65, 155.0),
                revenda: (16.5, 76.0),
            })
        );
        assert_eq!(ler_demonstrativo(RECIBO), None);
    }

    #[test]
    fn credito_separado_em_bens_e_servicos() {
        let mut r = ler_recibo_texto(RECIBO, "recibo.pdf").unwrap();
        let emp = empresa_separada();
        let d = ler_demonstrativo(DEMONSTRATIVO).unwrap();
        assert!(separar_credito(&mut r, Some(&d), &emp).is_empty());
        assert!(!r.valores.contains_key("pis_credito_revenda"));
        assert!(separa_credito(&emp) && !separa_credito(&empresa(true)));
        assert!(conferir(&r, "09/2026", &emp).0.is_empty());
        let txt: Vec<String> = montar_linhas(&emp, "09/2026", &r.valores)
            .unwrap()
            .iter()
            .map(|l| l.join(";"))
            .collect();
        for l in [
            "30/09/2026;41;;624;;66,35;pis_credito 09-2026;15",
            "30/09/2026;41;;12179;;33,65;pis_credito_servicos 09-2026;15",
            "30/09/2026;40;;625;;245,00;cofins_credito 09-2026;15",
            "30/09/2026;40;;12180;;155,00;cofins_credito_servicos 09-2026;15",
        ] {
            assert!(txt.contains(&l.to_string()), "{l} fora de {txt:?}");
        }
    }

    #[test]
    fn credito_separado_em_materia_prima_e_revenda() {
        let mut emp = empresa_separada();
        for l in emp["lancamentos"].as_array_mut().unwrap() {
            let v = s(&l["valor"])
                .replace("_credito_bens", "_credito_materia_prima")
                .replace("_credito_servicos", "_credito_revenda");
            l["valor"] = json!(v);
        }
        assert!(separa_credito(&emp));
        // a devolução de venda soma com a revenda: (1.000 + 200) × 1,65% e × 7,6%
        let d = ler_demonstrativo(&DEMONSTRATIVO.replace(
            "03 Aquisição de serviços utilizados como insumo 2.000,00 2.000,00",
            "12 Devolução de Vendas Sujeitas à Incidência Não-Cumulativa 200,00 200,00",
        ))
        .unwrap();
        assert_eq!(d.revenda, (19.8, 91.2));
        let mut r = ler_recibo_texto(RECIBO, "recibo.pdf").unwrap();
        assert!(separar_credito(&mut r, Some(&d), &emp).is_empty());
        assert!(conferir(&r, "09/2026", &emp).0.is_empty());
        assert_eq!(r.valor("pis_credito_revenda"), 19.8);
        assert_eq!(r.valor("pis_credito_materia_prima"), 80.2);
        assert_eq!(r.valor("cofins_credito_materia_prima"), 308.8);
        // sem o demonstrativo, tudo como matéria-prima
        separar_credito(&mut r, None, &emp);
        assert_eq!(r.valor("pis_credito_revenda"), 0.0);
        assert_eq!(r.valor("pis_credito_materia_prima"), 100.0);
    }

    #[test]
    fn apurar_acha_o_demonstrativo_na_pasta() {
        let raiz = std::env::temp_dir().join(format!("efd-demo-{}", std::process::id()));
        let pasta = raiz.join("2026").join("09-2026").join("EFD CONTRIBUIÇÕES");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("RECIBO 09-2026.pdf"), "x").unwrap();
        std::fs::write(pasta.join("DEMONSTRATIVO.pdf"), "x").unwrap();
        let mut emp = empresa_separada();
        emp["pasta"] = json!(raiz.to_string_lossy());
        let ler = |a: &str| {
            if a.contains("RECIBO") {
                ler_recibo_texto(RECIBO, "recibo.pdf")
            } else {
                erro("não é recibo")
            }
        };
        let demo = |a: &str| {
            if a.contains("DEMONSTRATIVO") {
                Ok(DEMONSTRATIVO.to_string())
            } else {
                Ok(String::new())
            }
        };
        let r = apurar_com(&emp, "09/2026", &ler, &demo).unwrap();
        assert!(r.avisos.is_empty(), "{:?}", r.avisos);
        assert_eq!(r.recibo.valor("pis_credito_servicos"), 33.65);
        assert!(r.notas[0].contains("DEMONSTRATIVO.pdf"));
        std::fs::remove_file(pasta.join("DEMONSTRATIVO.pdf")).unwrap();
        let sem = apurar_com(&emp, "09/2026", &ler, &demo).unwrap();
        assert_eq!(
            sem.avisos,
            ["Demonstrativo dos Créditos de 09/2026 não encontrado na pasta: o crédito todo foi como bens (sem separar os serviços tomados)."]
        );
        assert_eq!(sem.recibo.valor("pis_credito_bens"), 100.0);
        std::fs::remove_dir_all(raiz).unwrap();
    }
}
