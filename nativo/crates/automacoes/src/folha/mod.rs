//! Relatórios da Folha: a regra do `Folha/automacao_dominio_folha.py` sem tela. As receitas (passos de teclado e
//! mouse no Domínio Folha) com as variáveis do `str.format`, as esperas com o `FATOR_ESPERA`, a lista de empresas
//! (`empresas.json` e os nomes no F8 do cadastro), o que fica marcado ao abrir e o laço do "Iniciar" (`rodar`),
//! que recebe quem faz cada passo: o robô (`robo`) ou ninguém (Simular). Testada contra o `.py` pelo
//! `tests/paridade_folha.rs`.

pub mod andamento;
pub mod robo;
pub mod teclas;
pub mod tela;

use crate::caminho;
use nucleo::cadastro::{self, Cadastro};
use nucleo::py;
use serde_json::{json, Map, Value};
use std::path::Path;

/// Todas as esperas ficam 60% maiores (notebook lento), menos as de 30 s ou mais e as `"exato"`.
pub const FATOR_ESPERA: f64 = 1.6;
pub const RECEITAS: &str = "receitas.json";
pub const EMPRESAS: &str = "empresas.json";
pub const CALIBRACAO: &str = "calibracao.json";
pub const ALVOS: &str = "alvos";
/// (nome, o que deixar visível na tela) de cada posição que o "Calibrar cliques" grava.
pub const ALVOS_CALIBRAR: [(&str, &str); 1] = [(
    "icone_pdf",
    "o ÍCONE PDF na barra esquerda da pré-visualização do relatório",
)];

fn passo(acao: &str, valor: &str) -> Value {
    json!({"acao": acao, "valor": valor})
}

fn exato(acao: &str, valor: &str) -> Value {
    json!({"acao": acao, "valor": valor, "exato": true})
}

/// Depois dos parâmetros: espera o relatório, clica no ícone PDF, dá o nome e salva.
fn salvar_pdf() -> Vec<Value> {
    vec![
        passo("verificar_relatorio", "35"),
        passo("clicar_alvo", "icone_pdf"),
        passo("esperar_janela_salvar", "15"),
        passo("nome_arquivo", "{arquivo_nome}"),
        passo("atalho", "alt+s"),
        passo("conferir_salvou", "10"),
        exato("esperar", "6"),
        passo("tecla", "esc"),
        exato("esperar", "3"),
        passo("tecla", "esc"),
        exato("esperar", "3"),
    ]
}

/// Troca de empresa (F8): uma vez por empresa, antes do 1º relatório.
pub fn abrir() -> Vec<Value> {
    vec![
        passo("tecla", "f8"),
        passo("esperar", "1"),
        passo("digitar", "{empresa}"),
        passo("tecla", "enter"),
        passo("esperar", "2"),
    ]
}

fn receita(letra: &str, params: Vec<Value>) -> Value {
    let mut r = vec![
        passo("atalho", "alt+r"),
        passo("esperar", "0.6"),
        passo("tecla", "f"),
        passo("esperar", "0.6"),
        passo("tecla", letra),
        passo("esperar", "2"),
    ];
    r.extend(params);
    r.extend(salvar_pdf());
    Value::Array(r)
}

/// As receitas de fábrica (o `PADRAO` do `.py`), gravadas no `receitas.json` quando ele não existe.
pub fn padrao() -> Value {
    let comp = || {
        vec![
            passo("esperar", "1.5"),
            passo("escrever", "{competencia_digitos}"),
            passo("tecla", "tab"),
            passo("escrever", "{competencia_digitos}"),
            passo("esperar", "0.5"),
            passo("atalho", "alt+o"),
        ]
    };
    let datas = || {
        vec![
            passo("esperar", "1.5"),
            passo("escrever", "{data_inicial}"),
            passo("tecla", "tab"),
            passo("escrever", "{data_final}"),
            passo("esperar", "0.5"),
            passo("atalho", "alt+o"),
        ]
    };
    let resumo = vec![
        passo("esperar", "1.5"),
        passo("tecla", "tab"),
        passo("escrever", "{competencia_digitos}"),
        passo("tecla", "tab"),
        passo("escrever", "{competencia_digitos}"),
        passo("tecla", "tab"),
        passo("tecla", "f"),
        passo("tecla", "enter"),
        passo("esperar", "0.5"),
        passo("atalho", "alt+o"),
    ];
    json!({
        "Resumo da Folha": receita("r", resumo),
        "Relação de Férias": receita("f", datas()),
        "Relação de Rescisões": receita("s", datas()),
        "Relação da Folha": receita("a", comp()),
    })
}

/// `Path.write_text(json.dumps(v, ensure_ascii=False, indent=1))`: no Windows cada `\n` vira `\r\n`.
pub fn gravar_json(arq: &Path, v: &Value) -> Result<(), String> {
    let mut texto = nucleo::json::texto(v).trim_end_matches('\n').to_string();
    if cfg!(windows) {
        texto = texto.replace('\n', "\r\n");
    }
    nucleo::arquivo::gravar(arq, texto).map_err(|e| format!("{}: {e}", arq.display()))
}

/// As receitas do `receitas.json` (criado com as de fábrica se não existir).
pub fn carregar(base: &Path) -> Result<Value, String> {
    let arq = base.join(RECEITAS);
    if arq.exists() {
        return nucleo::json::ler(&arq).map_err(|e| format!("{}: {e}", arq.display()));
    }
    let p = padrao();
    gravar_json(&arq, &p)?;
    Ok(p)
}

/// `str.lower()` do Python.
fn minusculo(t: &str) -> String {
    t.to_lowercase()
}

/// Nomes no F8 das empresas do cadastro com a Folha ligada; erro no cadastro: nenhum.
pub fn nomes_do_cadastro(base: &Path) -> Vec<String> {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return Vec::new();
    };
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    if !erros.is_empty() {
        return Vec::new();
    }
    let mut nomes = Vec::new();
    for e in todas
        .iter()
        .filter(|e| e.automacoes.iter().any(|a| a == "folha"))
    {
        match cad.adaptar(e, "folha", &mut Vec::new()) {
            Some(Ok(r)) => nomes.extend(py::lista(&r, "nomes").iter().map(py::texto)),
            _ => return Vec::new(),
        }
    }
    nomes
}

/// As regras da empresa pedida pela Central (`{"nomes": [...], "relatorios_fora": [...]}`), se ela estiver no
/// cadastro com a Folha ligada.
pub fn regras_da_empresa(base: &Path, pedida: &str) -> Option<Value> {
    let raiz = base.ancestors().find(|p| nucleo::raiz::e_raiz(p))?;
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    if !erros.is_empty() {
        return None;
    }
    let emp = cadastro::achar(&todas, pedida)?;
    if !emp.automacoes.iter().any(|a| a == "folha") {
        return None;
    }
    cad.adaptar(emp, "folha", &mut Vec::new())?.ok()
}

/// A lista salva no `empresas.json` + os nomes no F8 do cadastro que ainda não estão nela; e as marcadas.
pub fn carregar_empresas(base: &Path) -> (Vec<String>, Vec<String>) {
    let (mut emps, mut marcadas) = (Vec::new(), Vec::new());
    if let Ok(d) = nucleo::json::ler(&base.join(EMPRESAS)) {
        emps = py::lista(&d, "empresas").iter().map(py::texto).collect();
        marcadas = py::lista(&d, "marcadas").iter().map(py::texto).collect();
    }
    let mut ja: Vec<String> = emps.iter().map(|n| minusculo(n)).collect();
    for n in nomes_do_cadastro(base) {
        if !ja.contains(&minusculo(&n)) {
            ja.push(minusculo(&n));
            emps.push(n);
        }
    }
    (emps, marcadas)
}

pub fn salvar_empresas(base: &Path, todas: &[String], marcadas: &[String]) -> Result<(), String> {
    gravar_json(
        &base.join(EMPRESAS),
        &json!({"empresas": todas, "marcadas": marcadas}),
    )
}

/// `chave` do `achar_empresa`: sem acento (NFKD, só ASCII), minúsculas, só letras e números separados por um espaço.
fn chave(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let ascii: String = s
        .nfkd()
        .filter(char::is_ascii)
        .collect::<String>()
        .to_lowercase();
    ascii
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Índice da empresa pedida pela Central: nome igual, ou um começando pelo outro (sem acento e pontuação).
pub fn achar_empresa(nomes: &[String], pedida: &str) -> Option<usize> {
    let p = chave(pedida);
    for exato in [true, false] {
        for (i, n) in nomes.iter().enumerate() {
            let k = chave(n);
            if k == p
                || (!exato
                    && (format!("{k} ").starts_with(&format!("{p} "))
                        || format!("{p} ").starts_with(&format!("{k} "))))
            {
                return Some(i);
            }
        }
    }
    None
}

/// Empresas marcadas ao abrir: (índices, regras da empresa do cadastro, aviso).
pub fn selecao_inicial(
    base: &Path,
    emps: &[String],
    marcadas: &[String],
    pedida: Option<&str>,
) -> (Vec<usize>, Option<Value>, Option<String>) {
    let mut sel: Vec<usize> = (0..emps.len())
        .filter(|i| marcadas.contains(&emps[*i]))
        .collect();
    let pedida = pedida.filter(|p| !p.is_empty());
    let do_cadastro = pedida.and_then(|p| regras_da_empresa(base, p));
    if let Some(r) = &do_cadastro {
        // empresa do cadastro: marca todos os nomes dela no F8 (matriz, filiais)
        let todos: Vec<String> = emps.iter().map(|n| minusculo(n)).collect();
        sel = py::lista(r, "nomes")
            .iter()
            .filter_map(|n| todos.iter().position(|t| *t == minusculo(&py::texto(n))))
            .collect();
    } else if let Some(p) = pedida {
        match achar_empresa(emps, p) {
            Some(i) => sel = vec![i],
            None => {
                return (
                    sel,
                    None,
                    Some(format!(
                        "A empresa \"{p}\" não está na lista. Adicione com o nome usado no F8 do Domínio."
                    )),
                )
            }
        }
    }
    (sel, do_cadastro, None)
}

/// Relatórios marcados ao abrir: todos, menos os que a empresa não tira (`relatorios_fora` do cadastro).
pub fn relatorios_marcados(receitas: &Value, do_cadastro: Option<&Value>) -> Vec<usize> {
    let fora: Vec<String> = do_cadastro
        .map(|r| py::lista(r, "relatorios_fora"))
        .unwrap_or(&[])
        .iter()
        .map(|r| minusculo(&py::texto(r)))
        .collect();
    nomes_receitas(receitas)
        .iter()
        .enumerate()
        .filter(|(_, n)| !fora.contains(&minusculo(n)))
        .map(|(i, _)| i)
        .collect()
}

pub fn nomes_receitas(receitas: &Value) -> Vec<String> {
    receitas
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

/// (título, aviso) se faltar algo para o Iniciar.
pub fn validar_inicio(
    emps: &[String],
    rels: &[String],
    comp: &str,
) -> Option<(&'static str, &'static str)> {
    if emps.is_empty() || rels.is_empty() {
        return Some((
            "Faltam dados",
            "Marque ao menos uma empresa e um relatório.",
        ));
    }
    if !crate::comum::comp_valida(comp) {
        return Some(("Competência", "Use o formato MM/AAAA."));
    }
    None
}

/// Troca `\ / : * ? " < > |` por `_` (nome de arquivo).
pub fn limpo(t: &str) -> String {
    t.chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
        .collect()
}

/// Variáveis das receitas para uma empresa e um relatório (`comp` já validada).
pub fn contexto(
    nome: &str,
    relatorio: &str,
    comp: &str,
    pasta_destino: &str,
) -> Map<String, Value> {
    let (mm, aaaa) = comp.split_once('/').unwrap_or((comp, ""));
    let ultimo = crate::comum::ultimo_dia(mm.parse().unwrap_or(1), aaaa.parse().unwrap_or(0));
    let arq = caminho::juntar(
        pasta_destino,
        &[
            &format!("{aaaa}-{mm}"),
            &limpo(nome),
            &format!("{}.pdf", limpo(relatorio)),
        ],
    );
    let mut ctx = Map::new();
    for (k, v) in [
        ("empresa", nome.to_string()),
        ("empresa_nome", limpo(nome)),
        ("competencia", comp.to_string()),
        ("competencia_digitos", format!("{mm}{aaaa}")),
        ("data_inicial", format!("01{mm}{aaaa}")),
        ("data_final", format!("{ultimo:02}{mm}{aaaa}")),
        ("arquivo", arq),
        (
            "arquivo_nome",
            limpo(&format!("{nome} - {relatorio} {mm}-{aaaa}")),
        ),
    ] {
        ctx.insert(k.into(), Value::String(v));
    }
    ctx
}

/// `texto.format(**ctx)` do Python, com os mesmos erros (`'nome'` do KeyError e os do ValueError/IndexError).
pub fn formatar(modelo: &str, ctx: &Map<String, Value>) -> Result<String, String> {
    const INDICE: &str = "Replacement index 0 out of range for positional args tuple";
    let (mut t, mut cs) = (String::new(), modelo.chars().peekable());
    while let Some(c) = cs.next() {
        match c {
            '{' if cs.peek() == Some(&'{') => {
                cs.next();
                t.push('{');
            }
            '}' if cs.peek() == Some(&'}') => {
                cs.next();
                t.push('}');
            }
            '}' => return Err("Single '}' encountered in format string".into()),
            '{' => {
                if cs.peek().is_none() {
                    return Err("Single '{' encountered in format string".into());
                }
                let mut campo = String::new();
                loop {
                    match cs.next() {
                        Some('}') => break,
                        Some(c) => campo.push(c),
                        None => return Err("expected '}' before end of string".into()),
                    }
                }
                if campo.contains(['{', ':', '!', '.', '[']) {
                    return Err(format!("formato não suportado: {{{campo}}}"));
                }
                if campo.is_empty() || campo.chars().all(|c| c.is_ascii_digit()) {
                    return Err(match campo.parse::<usize>() {
                        Ok(n) if n > 0 => {
                            format!("Replacement index {n} out of range for positional args tuple")
                        }
                        _ => INDICE.into(),
                    });
                }
                match ctx.get(&campo) {
                    Some(v) => t.push_str(&py::texto(v)),
                    None => return Err(format!("'{campo}'")),
                }
            }
            c => t.push(c),
        }
    }
    Ok(t)
}

/// (ação, valor com as variáveis da receita).
pub fn texto_passo(p: &Value, ctx: &Map<String, Value>) -> Result<(String, String), String> {
    let a = p
        .get("acao")
        .map(py::texto)
        .ok_or_else(|| "'acao'".to_string())?;
    let v = formatar(&py::texto_ou_vazio(p.get("valor")), ctx)?;
    Ok((a, v))
}

/// `repr(texto)` do Python (aspas simples, ou duplas se houver ' e não ").
fn repr(t: &str) -> String {
    let aspas = if t.contains('\'') && !t.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut s = String::from(aspas);
    for c in t.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if c == aspas => {
                s.push('\\');
                s.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                s.push_str(&format!("\\x{:02x}", c as u32))
            }
            c => s.push(c),
        }
    }
    s.push(aspas);
    s
}

/// `float(texto)` do Python.
pub fn float_py(t: &str) -> Result<f64, String> {
    let erro = || format!("could not convert string to float: {}", repr(t));
    let s = t.trim();
    // "1_000" vale (sublinhado só entre dígitos)
    let cs: Vec<char> = s.chars().collect();
    for (i, c) in cs.iter().enumerate() {
        if *c == '_'
            && !(i > 0
                && cs[i - 1].is_ascii_digit()
                && cs.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            return Err(erro());
        }
    }
    let s = s.replace('_', "");
    let l = s.to_ascii_lowercase();
    let sem_sinal = l.trim_start_matches(['+', '-']);
    if s.is_empty() || (sem_sinal.starts_with("inf") && !matches!(sem_sinal, "inf" | "infinity")) {
        return Err(erro());
    }
    s.parse::<f64>().map_err(|_| erro())
}

/// Quanto o passo "esperar" espera.
pub fn segundos(p: &Value, v: &str) -> Result<f64, String> {
    let t = float_py(v)?;
    Ok(if t >= 30.0 || py::verdadeiro(p.get("exato")) {
        t
    } else {
        t * FATOR_ESPERA
    })
}

/// "3 min 7 s"
pub fn duracao(total: f64) -> String {
    format!(
        "{} min {} s",
        (total / 60.0).floor() as i64,
        total.rem_euclid(60.0).trunc() as i64
    )
}

/// Como um passo terminou mal.
#[derive(Debug, Clone, PartialEq)]
pub enum Falha {
    /// o relatório não abriu (aviso "não há dados" fechado): pula o relatório
    SemDados,
    /// qualquer outro erro: vai para o registro e o próximo relatório refaz o F8
    Erro(String),
}

/// O laço do Iniciar. `passo(p, acao, valor)` faz um passo de verdade (no Simular, nada).
#[allow(clippy::too_many_arguments)]
pub fn rodar(
    receitas: &Value,
    emps: &[String],
    rels: &[String],
    comp: &str,
    pasta: &str,
    passo: &mut dyn FnMut(&Value, &str, &str) -> Result<(), Falha>,
    log: &mut dyn FnMut(String),
    parado: &dyn Fn() -> bool,
    relogio: &mut dyn FnMut() -> f64,
) {
    let mut um =
        |p: &Value, ctx: &Map<String, Value>, log: &mut dyn FnMut(String)| -> Result<(), Falha> {
            let (a, v) = texto_passo(p, ctx).map_err(Falha::Erro)?;
            log(format!("   {a}: {v}"));
            if a != "comentario" {
                passo(p, &a, &v)?;
            }
            Ok(())
        };
    let inicio_geral = relogio();
    for (i, nome) in emps.iter().enumerate() {
        if i > 0 {
            // trocando de empresa: Esc 2x antes de usar o F8
            log("  Esc 2x para trocar de empresa".into());
            let vazio = Map::new();
            let esc = json!({"acao": "tecla", "valor": "esc", "vezes": 2});
            let espera = json!({"acao": "esperar", "valor": "1.5"});
            for p in [esc, espera] {
                // no .py um erro aqui (fora do try) encerra o laço
                if let Err(f) = um(&p, &vazio, log) {
                    if let Falha::Erro(e) = f {
                        log(format!("  ✖ ERRO: {e}"));
                    }
                    return;
                }
            }
        }
        // F8 só antes do 1º relatório da empresa (ou de novo depois de um erro)
        let mut trocar_empresa = true;
        for r in rels {
            if parado() {
                return log("Interrompido.".into());
            }
            let ctx = contexto(nome, r, comp, pasta);
            log(format!("▶ {nome} | {r}"));
            let inicio = relogio();
            let mut passos = if trocar_empresa { abrir() } else { Vec::new() };
            let mut resultado = match receitas.get(r) {
                Some(Value::Array(ps)) => {
                    passos.extend(ps.iter().cloned());
                    Ok(())
                }
                Some(_) => Err(Falha::Erro(format!("receita inválida: {r}"))),
                None => Err(Falha::Erro(format!("'{r}'"))),
            };
            if resultado.is_ok() {
                for p in &passos {
                    if parado() {
                        return log("Interrompido.".into());
                    }
                    if let Err(f) = um(p, &ctx, log) {
                        resultado = Err(f);
                        break;
                    }
                }
            }
            match resultado {
                Ok(()) => {
                    trocar_empresa = false;
                    log(format!(
                        "  ✔ salvo: {}.pdf ({:.0} s)",
                        py::texto_ou_vazio(ctx.get("arquivo_nome")),
                        relogio() - inicio
                    ));
                }
                Err(Falha::SemDados) => {
                    trocar_empresa = false;
                    log(format!(
                        "  ⚠ sem dados no período: aviso fechado, relatório pulado ({:.0} s)",
                        relogio() - inicio
                    ));
                }
                Err(Falha::Erro(e)) => {
                    // tela em estado incerto: refaz o F8 no próximo
                    trocar_empresa = true;
                    log(format!("  ✖ ERRO: {e} ({:.0} s)", relogio() - inicio));
                }
            }
        }
    }
    log(format!(
        "Concluído em {}.",
        duracao(relogio() - inicio_geral)
    ));
}

/// `json.dumps(v)` do Python (sem indentação, `", "` e `": "`, `ensure_ascii`): o `calibracao.json`.
pub fn json_compacto(v: &Value) -> String {
    match v {
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(json_compacto).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", json_compacto(&json!(k)), json_compacto(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::String(s) => {
            let mut t = String::from('"');
            for c in serde_json::to_string(s)
                .unwrap_or_default()
                .trim_matches('"')
                .chars()
            {
                if c.is_ascii() {
                    t.push(c);
                } else {
                    let mut b = [0u16; 2];
                    for u in c.encode_utf16(&mut b) {
                        t.push_str(&format!("\\u{u:04x}"));
                    }
                }
            }
            t.push('"');
            t
        }
        outro => outro.to_string(),
    }
}

/// As posições gravadas (`calibracao.json`); `{}` se não existe.
pub fn ler_calibracao(base: &Path) -> Result<Map<String, Value>, String> {
    let arq = base.join(CALIBRACAO);
    if !arq.exists() {
        return Ok(Map::new());
    }
    match nucleo::json::ler(&arq) {
        Ok(Value::Object(o)) => Ok(o),
        Ok(_) => Err(format!("{}: não é um objeto JSON", arq.display())),
        Err(e) => Err(format!("{}: {e}", arq.display())),
    }
}

pub fn gravar_calibracao(base: &Path, dados: &Map<String, Value>) -> Result<(), String> {
    let arq = base.join(CALIBRACAO);
    nucleo::arquivo::gravar(&arq, json_compacto(&Value::Object(dados.clone())))
        .map_err(|e| format!("{}: {e}", arq.display()))
}

/// A posição gravada de um alvo (`x, y`), com o KeyError do Python se faltar.
pub fn posicao(cal: &Map<String, Value>, nome: &str) -> Result<(i32, i32), String> {
    let p = cal.get(nome).ok_or_else(|| format!("'{nome}'"))?;
    let n = |i: usize| p.get(i).and_then(Value::as_f64).map(|v| v as i32);
    match (n(0), n(1)) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err(format!("posição inválida em {CALIBRACAO}: {nome}")),
    }
}
