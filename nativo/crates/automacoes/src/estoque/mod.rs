//! Estoque (porta do `Estoque/automacao_estoque.py`, v3.3): as contas e os históricos de cada inventário vêm do
//! cadastro (`nucleo::cadastro`, adaptador "estoque") e aqui só se digitam os valores do mês. Um TXT por empresa:
//!   01/MM/AAAA  D estoque inicial / C estoque  -> estoque do mês ANTERIOR (vem do histórico, pode corrigir)
//!   último dia  D estoque / C estoque final    -> estoque do mês (digitado)
//! um par de linhas por inventário (filial do estabelecimento dele). Cada TXT gerado grava os valores em
//! `estoque_historico.json` (mesmo arquivo da versão Python), e o final de um mês vira o inicial do seguinte.
//! O teste `paridade_estoque.rs` roda as funções do `.py` e confere que as daqui dão o mesmo resultado.

pub mod tela;

pub use crate::comum::{
    carregar_historico, comp_valida, empresas_pedidas, mes_anterior, moeda, num_txt,
};
use crate::{caminho, comum};
use nucleo::py::texto_ou_vazio;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// avisa se o estoque final variar mais que 30% do inicial
pub const LIMITE_VARIACAO: f64 = 0.30;
pub const HISTORICO: &str = "estoque_historico.json";

/// `ErroEstoque` do Python: o texto aparece como "ERRO: ..." no registro.
#[derive(Debug, Clone, PartialEq)]
pub struct Erro(pub String);

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erro {}

/// Valores digitados de um inventário.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Digitado {
    pub inicial: Option<f64>,
    pub final_: Option<f64>,
}

/// Resultado de `apurar`: (inventário, inicial, final) de cada um, as linhas do TXT e os avisos.
#[derive(Debug, Clone)]
pub struct Apuracao {
    pub inventarios: Vec<(Value, Option<f64>, f64)>,
    pub linhas: Vec<Vec<String>>,
    pub avisos: Vec<String>,
}

fn s(v: &Value) -> String {
    texto_ou_vazio(Some(v))
}

/// `float()` do Python para o que ele aceita e o Rust também (sem os `_` entre dígitos).
fn float_py(s: &str) -> Option<f64> {
    if s.contains('_') {
        return None;
    }
    s.parse::<f64>().ok()
}

/// "1.122.893,24", "1122893,24" ou "1122893.24" -> 1122893.24; em branco -> None.
pub fn valor_digitado(texto: &str) -> Result<Option<f64>, Erro> {
    let s: String = texto.trim().replace("R$", "").replace(' ', "");
    if s.is_empty() {
        return Ok(None);
    }
    let s = if s.contains(',') {
        s.replace('.', "").replace(',', ".")
    } else {
        s
    };
    match float_py(&s) {
        // round(x, 2) do Python: arredonda o valor binário exato, como o format do Rust
        Some(v) if v.is_finite() => Ok(Some(format!("{v:.2}").parse().unwrap_or(v))),
        Some(v) => Ok(Some(v)),
        None => Err(Erro(format!(
            "Valor inválido: \"{}\". Use o formato 1.122.893,24",
            texto.trim()
        ))),
    }
}

pub fn validar_comp(comp: &str) -> Result<(), Erro> {
    if comp_valida(comp) {
        Ok(())
    } else {
        Err(Erro(
            "Competência inválida. Use MM/AAAA (ex.: 09/2026).".into(),
        ))
    }
}

/// `{pasta}\AAAA\MM-AAAA`
pub fn pasta_mes(emp: &Value, comp: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    caminho::juntar(&s(&emp["pasta"]), &[a, &format!("{m}-{a}")])
}

/// Onde vai o TXT (o `saida` do cadastro com a pasta do mês e AAAAMM).
pub fn caminho_saida(emp: &Value, comp: &str) -> String {
    let aaaamm = format!("{}{}", &comp[3..], &comp[..2]);
    let t = s(&emp["saida"])
        .replace("{pasta_mes}", &pasta_mes(emp, comp))
        .replace("{aaaamm}", &aaaamm);
    caminho::normal(&t)
}

fn dias_no_mes(m: u32, a: i32) -> u32 {
    let (am, mm) = if m == 12 { (a + 1, 1) } else { (a, m + 1) };
    chrono::NaiveDate::from_ymd_opt(am, mm, 1)
        .and_then(|d| d.pred_opt())
        .map_or(31, |d| chrono::Datelike::day(&d))
}

/// Linhas do TXT de um inventário; valor zero ou em branco não entra.
pub fn montar_linhas(inv: &Value, comp: &str, valores: Digitado) -> Vec<Vec<String>> {
    let m: u32 = comp[..2].parse().unwrap_or(1);
    let a: i32 = comp[3..].parse().unwrap_or(2000);
    let mut linhas = Vec::new();
    for l in inv["lancamentos"].as_array().into_iter().flatten() {
        let v = match l["valor"].as_str() {
            Some("inicial") => valores.inicial,
            Some("final") => valores.final_,
            _ => None,
        };
        // `if not v or v <= 0` do Python
        let Some(v) = v.filter(|v| !(*v == 0.0 || *v <= 0.0)) else {
            continue;
        };
        let hist = s(&l["historico"])
            .replace("{competencia}", comp)
            .replace("{mm}", &comp[..2])
            .replace("{aaaa}", &comp[3..]);
        let dia = if l["dia"] == "ultimo" {
            format!("{:02}", dias_no_mes(m, a))
        } else {
            "01".into()
        };
        linhas.push(vec![
            format!("{dia}/{comp}"),
            s(&l["debito"]),
            String::new(),
            s(&l["credito"]),
            String::new(),
            num_txt(v),
            hist,
            s(&inv["filial"]),
        ]);
    }
    linhas
}

/// O TXT: campos com ";" e CRLF.
pub fn montar_txt(linhas: &[Vec<String>]) -> String {
    linhas.iter().map(|l| l.join(";") + "\r\n").collect()
}

fn do_mes<'a>(hist: &'a Value, inv: &Value, comp: &str) -> Option<&'a Value> {
    hist.get(s(&inv["chave"]))
        .and_then(|h| h.get(comp))
        .filter(|d| d.as_object().is_some_and(|o| !o.is_empty()))
}

/// Estoque inicial = final do mês anterior no histórico.
pub fn inicial_sugerido(hist: &Value, inv: &Value, comp: &str) -> Option<f64> {
    do_mes(hist, inv, &mes_anterior(comp)).and_then(|d| d["estoque_final"].as_f64())
}

/// Confere os valores digitados (por id do inventário) e monta o TXT, sem gravar nada.
pub fn apurar(
    emp: &Value,
    hist: &Value,
    comp: &str,
    digitados: &HashMap<String, Digitado>,
) -> Result<Apuracao, Erro> {
    validar_comp(comp)?;
    let invs = emp["inventarios"].as_array().cloned().unwrap_or_default();
    if invs.is_empty() {
        return Err(Erro(
            "A empresa não tem inventário no cadastro (tela de cadastro da Central, aba Estoque)."
                .into(),
        ));
    }
    let (mut avisos, mut linhas, mut feitos) = (Vec::new(), Vec::new(), Vec::new());
    for inv in invs {
        let nome = s(&inv["nome"]);
        let v = digitados.get(&s(&inv["id"])).copied().unwrap_or_default();
        let ini = v.inicial;
        let Some(fim) = v.final_ else {
            return Err(Erro(format!("Digite o estoque final de {nome}.")));
        };
        if inv["lancamentos"].as_array().is_none_or(Vec::is_empty) {
            avisos.push(format!(
                "{nome}: nenhum lançamento ligado com conta (cadastro): NÃO entra no TXT."
            ));
        }
        if !nucleo::py::verdadeiro(inv.get("filial")) {
            avisos.push(format!("{nome}: estabelecimento sem filial no cadastro."));
        }
        let sugerido = inicial_sugerido(hist, &inv, comp);
        match (ini, sugerido) {
            (None, _) => avisos.push(format!(
                "{nome}: sem estoque inicial: a linha do inicial NÃO entra no TXT."
            )),
            (Some(i), Some(sug)) if (sug - i).abs() > 0.005 => avisos.push(format!(
                "{nome}: inicial {} diferente do final de {} no histórico ({}).",
                moeda(i),
                mes_anterior(comp),
                moeda(sug)
            )),
            _ => {}
        }
        if let Some(i) = ini.filter(|i| *i != 0.0) {
            let var = (fim - i) / i;
            if var.abs() > LIMITE_VARIACAO {
                avisos.push(format!(
                    "{nome}: variação de {:+.0}% em relação ao estoque inicial.",
                    var * 100.0
                ));
            }
        }
        if let Some(atual) = do_mes(hist, &inv, comp) {
            let antes = atual["estoque_final"].as_f64().unwrap_or(0.0);
            if (antes - fim).abs() > 0.005 {
                avisos.push(format!(
                    "{nome}: {comp} já foi gerado com {}; agora {}.",
                    moeda(antes),
                    moeda(fim)
                ));
            }
        }
        linhas.extend(montar_linhas(
            &inv,
            comp,
            Digitado {
                inicial: ini,
                final_: Some(fim),
            },
        ));
        feitos.push((inv, ini, fim));
    }
    if linhas.is_empty() {
        return Err(Erro(
            "Nada a lançar: valores zerados ou nenhum lançamento configurado.".into(),
        ));
    }
    Ok(Apuracao {
        inventarios: feitos,
        linhas,
        avisos,
    })
}

/// (inicial, final) dos campos de um inventário: os já gerados nesta competência ou, no inicial, o final do
/// mês anterior. Competência inválida: campos vazios.
pub fn campos_iniciais(hist: &Value, inv: &Value, comp: &str) -> (String, String) {
    if !comp_valida(comp) {
        return (String::new(), String::new());
    }
    let sem_rs = |v: f64| moeda(v)[3..].to_string();
    let sugerido = inicial_sugerido(hist, inv, comp);
    let atual = do_mes(hist, inv, comp);
    let ini = match (atual.and_then(|a| a["estoque_inicial"].as_f64()), sugerido) {
        (Some(v), _) => sem_rs(v),
        (None, Some(v)) => sem_rs(v),
        _ => String::new(),
    };
    let fim = atual
        .and_then(|a| a["estoque_final"].as_f64())
        .map(sem_rs)
        .unwrap_or_default();
    (ini, fim)
}

/// Linhas da tabela do histórico da empresa (mês, inventário, inicial, final, gerado em), do mais novo.
pub fn linhas_historico(emp: &Value, hist: &Value) -> Vec<[String; 5]> {
    let mut linhas: Vec<(String, String, &Value)> = Vec::new();
    for inv in emp["inventarios"].as_array().into_iter().flatten() {
        if let Some(Value::Object(meses)) = hist.get(s(&inv["chave"])) {
            for (comp, d) in meses {
                linhas.push((comp.clone(), s(&inv["nome"]), d));
            }
        }
    }
    // sorted(..., key=(ano, mês, inventário), reverse=True): estável, então empates ficam na ordem de entrada
    linhas.sort_by(|x, y| {
        let k = |l: &(String, String, &Value)| {
            (
                l.0.get(3..).unwrap_or("").to_string(),
                l.0.get(..2).unwrap_or("").to_string(),
                l.1.clone(),
            )
        };
        k(y).cmp(&k(x))
    });
    linhas
        .into_iter()
        .map(|(comp, nome, d)| {
            let ini = d["estoque_inicial"].as_f64().map(moeda).unwrap_or_default();
            [
                comp,
                nome,
                ini,
                moeda(d["estoque_final"].as_f64().unwrap_or(0.0)),
                texto_ou_vazio(d.get("gerado_em")),
            ]
        })
        .collect()
}

/// `f"{x:24}"`: texto à esquerda com no mínimo `n` caracteres.
fn esq(t: &str, n: usize) -> String {
    format!("{t:<n$}")
}

/// O que "Simular" escreve no registro: valores, avisos, onde vai o TXT e as linhas.
pub fn texto_simulacao(emp: &Value, comp: &str, r: &Apuracao) -> String {
    let mut t = vec![format!("{}  -  {comp}\n", s(&emp["nome"]))];
    for (inv, ini, fim) in &r.inventarios {
        let filial = if nucleo::py::verdadeiro(inv.get("filial")) {
            s(&inv["filial"])
        } else {
            "-".into()
        };
        let ini = ini.map(moeda).unwrap_or_else(|| "-".into());
        t.push(format!(
            "{} filial {} inicial {ini:>18}   final {:>18}",
            esq(&s(&inv["nome"]), 24),
            esq(&filial, 6),
            moeda(*fim)
        ));
    }
    if !r.avisos.is_empty() {
        t.push("\nAVISOS (conferir):".into());
        t.extend(r.avisos.iter().map(|a| format!("  ! {a}")));
    }
    t.push(format!(
        "\nTXT que será gerado em:\n{}\n",
        caminho_saida(emp, comp)
    ));
    t.push(
        r.linhas
            .iter()
            .map(|l| l.join(";"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    t.join("\n")
}

/// Texto da confirmação antes de gravar o TXT.
pub fn pergunta_gerar(emp: &Value, comp: &str, r: &Apuracao) -> String {
    let saida = caminho_saida(emp, comp);
    let mut msg = format!(
        "Gerar o TXT de {} {comp}?\n\n{} lançamento(s)",
        s(&emp["nome"]),
        r.linhas.len()
    );
    for (inv, ini, fim) in &r.inventarios {
        let ini = ini.map(moeda).unwrap_or_else(|| "-".into());
        msg += &format!(
            "\n{}: inicial {ini}, final {}",
            s(&inv["nome"]),
            moeda(*fim)
        );
    }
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
    msg
}

/// Grava o TXT e os valores de cada inventário no histórico (`agora` = "dd/mm/aaaa hh:mm"). Devolve o TXT.
pub fn gravar(
    emp: &Value,
    comp: &str,
    r: &Apuracao,
    hist: &mut Value,
    arq_hist: &Path,
    agora: &str,
) -> std::io::Result<String> {
    let saida = caminho_saida(emp, comp);
    let arq = PathBuf::from(&saida);
    if let Some(pasta) = arq.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta)?;
    }
    nucleo::arquivo::gravar(&arq, montar_txt(&r.linhas))?;
    if !hist.is_object() {
        *hist = json!({});
    }
    for (inv, ini, fim) in &r.inventarios {
        let meses = hist
            .as_object_mut()
            .unwrap()
            .entry(s(&inv["chave"]))
            .or_insert_with(|| json!({}));
        if !meses.is_object() {
            *meses = json!({});
        }
        meses.as_object_mut().unwrap().insert(
            comp.to_string(),
            json!({"estoque_inicial": ini, "estoque_final": fim, "digitado": true, "txt": saida, "gerado_em": agora}),
        );
    }
    nucleo::json::gravar_sem_quebra(arq_hist, hist)?;
    Ok(saida)
}

/// (empresas, aviso): as do cadastro com o Estoque ligado, no formato que a automação usa.
pub fn empresas_do_cadastro(base: &Path) -> (Vec<Value>, Option<String>) {
    match comum::empresas_ligadas(base, "estoque") {
        Ok(lista) if !lista.is_empty() => (lista, None),
        Ok(_) => (
            Vec::new(),
            Some("Nenhuma empresa do cadastro/ tem o Estoque ligado.".into()),
        ),
        Err(e) => (Vec::new(), Some(e)),
    }
}

/// O mapa de um JSON de valores digitados ({id: {"inicial", "final"}}), usado nos testes.
pub fn digitados_de(v: &Value) -> HashMap<String, Digitado> {
    v.as_object()
        .map(|m: &Map<String, Value>| {
            m.iter()
                .map(|(k, d)| {
                    (
                        k.clone(),
                        Digitado {
                            inicial: d["inicial"].as_f64(),
                            final_: d["final"].as_f64(),
                        },
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}
