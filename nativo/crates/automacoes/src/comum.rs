//! O que as automações em Rust têm igual (as funções que no Python cada `.py` repete): formato de moeda e do
//! TXT, competência, a lista de empresas do cadastro com a automação ligada e a empresa pedida pela Central; e, das
//! que leem PDF (as EFDs), o texto sem acento, as linhas, os valores "1.234,56", o `format` dos históricos e os
//! arquivos da pasta do mês.

pub mod formula;
pub mod simulacao;
pub mod tela;

use crate::caminho;
use nucleo::cadastro::{self, Cadastro};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// `f"{v:,.2f}"` do Python.
fn milhares(v: f64) -> String {
    let t = format!("{v:.2}");
    let (sinal, t) = t.strip_prefix('-').map_or(("", t.as_str()), |r| ("-", r));
    let (int, dec) = t.split_once('.').unwrap_or((t, "00"));
    let mut grupos = Vec::new();
    let cs: Vec<char> = int.chars().collect();
    for (i, c) in cs.iter().enumerate() {
        if i > 0 && (cs.len() - i).is_multiple_of(3) {
            grupos.push(',');
        }
        grupos.push(*c);
    }
    format!("{sinal}{}.{dec}", grupos.into_iter().collect::<String>())
}

/// "R$ 1.187.412,36"
pub fn moeda(v: f64) -> String {
    let s = milhares(v);
    let br: String = s
        .chars()
        .map(|c| match c {
            ',' => '.',
            '.' => ',',
            c => c,
        })
        .collect();
    format!("R$ {br}")
}

/// Pasta de um arquivo ("" se não tiver).
pub fn caminho_da_pasta(arq: &str) -> String {
    Path::new(arq)
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

/// Abre um arquivo ou uma pasta no programa do sistema (no Windows, o Explorer).
pub fn abrir_no_sistema(caminho: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    let programa = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(programa)
        .arg(caminho)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Valor no TXT: "1187412,36".
pub fn num_txt(v: f64) -> String {
    format!("{v:.2}").replace('.', ",")
}

/// "01/2027" -> "12/2026"
pub fn mes_anterior(comp: &str) -> String {
    let m: i32 = comp.get(..2).and_then(|x| x.parse().ok()).unwrap_or(1);
    let a: i32 = comp.get(3..).and_then(|x| x.parse().ok()).unwrap_or(0);
    if m == 1 {
        format!("12/{}", a - 1)
    } else {
        format!("{:02}/{a}", m - 1)
    }
}

/// MM/AAAA com mês de 01 a 12.
pub fn comp_valida(comp: &str) -> bool {
    let b = comp.as_bytes();
    b.len() == 7
        && b[2] == b'/'
        && b[3..].iter().all(u8::is_ascii_digit)
        && matches!(
            comp.get(..2),
            Some("01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12")
        )
}

/// `round(v, 2)` do Python: arredonda o valor binário exato, como o format do Rust.
pub fn round2(v: f64) -> f64 {
    if v.is_finite() {
        format!("{v:.2}").parse().unwrap_or(v)
    } else {
        v
    }
}

/// `sum()` do Python (3.12 em diante) sobre floats: soma compensada de Neumaier, que pode diferir da soma
/// simples na última casa e mudar o arredondamento.
pub fn soma_py(xs: impl IntoIterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for x in xs {
        let t = s + x;
        if s.abs() >= x.abs() {
            c += (s - t) + x;
        } else {
            c += (x - t) + s;
        }
        s = t;
    }
    if c != 0.0 && c.is_finite() {
        s += c;
    }
    s
}

/// O histórico (`{}` se o arquivo não existe).
pub fn carregar_historico(arq: &Path) -> Result<Value, String> {
    if !arq.exists() {
        return Ok(json!({}));
    }
    let texto = std::fs::read_to_string(arq).map_err(|e| format!("{}: {e}", arq.display()))?;
    serde_json::from_str(texto.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{}: JSON inválido: {e}", arq.display()))
}

/// O histórico para gravar em cima: lido de novo do arquivo, porque outra aba (outra empresa) grava no mesmo e a
/// cópia da tela apagaria o que ela gravou. Arquivo ilegível é erro: gravar por cima perderia o que há nele.
pub fn historico_para_gravar(arq: &Path) -> Result<Value, String> {
    let erro = |e: String| {
        format!(
            "O histórico está danificado, e gravar agora apagaria o que há nele:\n{e}\n\n\
             Volte uma cópia boa desse arquivo ou mude o nome dele para começar um histórico novo."
        )
    };
    match carregar_historico(arq) {
        Ok(h) if h.is_object() => Ok(h),
        Ok(_) => Err(erro(format!("{}: não é um histórico", arq.display()))),
        Err(e) => Err(erro(e)),
    }
}

/// Roda `gravar` sobre o histórico recém-lido ([`historico_para_gravar`]) e, se deu certo, atualiza a cópia da
/// tela. Com o arquivo ilegível, `gravar` nem começa (nenhum TXT sai sem o registro dele).
pub fn com_historico<T>(
    arq: &Path,
    tela: &mut Value,
    gravar: impl FnOnce(&mut Value) -> Result<T, String>,
) -> Result<T, String> {
    let mut hist = historico_para_gravar(arq)?;
    let r = gravar(&mut hist)?;
    *tela = hist;
    Ok(r)
}

/// Guarda o registro de uma empresa e competência (`{empresa: {"MM/AAAA": {...}}}`) sem mexer nos outros.
pub fn guardar_registro(arq: &Path, empresa: &str, comp: &str, reg: Value) -> Result<(), String> {
    let mut hist = historico_para_gravar(arq)?;
    let e = &mut hist[empresa];
    if !e.is_object() {
        *e = json!({});
    }
    e[comp] = reg;
    nucleo::json::gravar(arq, &hist).map_err(|e| format!("{}: {e}", arq.display()))
}

/// As empresas do cadastro com a automação ligada, no formato que ela usa (o adaptador do `nucleo::cadastro`).
/// Sem a raiz das automações acima de `base`: lista vazia. Erro no cadastro: o texto para mostrar.
pub fn empresas_ligadas(base: &Path, automacao: &str) -> Result<Vec<Value>, String> {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return Ok(Vec::new());
    };
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    if let Some((arq, e)) = erros.first() {
        return Err(format!("Erro no cadastro/:\n{}: {e}", arq.display()));
    }
    let mut lista = Vec::new();
    for e in todas
        .iter()
        .filter(|e| e.automacoes.iter().any(|a| a == automacao))
    {
        match cad.adaptar(e, automacao, &mut Vec::new()) {
            Some(Ok(v)) => lista.push(v),
            Some(Err(err)) => return Err(format!("Erro no cadastro/:\n{err}")),
            None => {}
        }
    }
    Ok(lista)
}

/// Índices das opções da empresa pedida pela Central: as de nome igual; sem nenhuma igual, as que começam uma
/// pela outra.
pub fn empresas_pedidas(nomes: &[String], pedida: &str) -> Vec<usize> {
    let p = cadastro::chave(pedida);
    let ks: Vec<String> = nomes.iter().map(|n| cadastro::chave(n)).collect();
    let iguais: Vec<usize> = (0..ks.len()).filter(|i| ks[*i] == p).collect();
    if !iguais.is_empty() {
        return iguais;
    }
    (0..ks.len())
        .filter(|i| {
            format!("{} ", ks[*i]).starts_with(&format!("{p} "))
                || format!("{p} ").starts_with(&format!("{} ", ks[*i]))
        })
        .collect()
}

/// `sem_acento` das automações: sem acento (NFD sem as marcas) e em maiúsculas.
pub fn sem_acento(t: &str) -> String {
    use unicode_normalization::char::is_combining_mark;
    use unicode_normalization::UnicodeNormalization;
    t.nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_uppercase()
}

/// "1.234,56" -> 1234.56
pub fn valor_br(t: &str) -> Option<f64> {
    t.replace('.', "").replace(',', ".").parse().ok()
}

/// `modelo.format(...)` do Python com os nomes dados (`{{` e `}}` viram chaves); outro nome: `None`.
pub fn formatar(modelo: &str, valores: &[(&str, &str)]) -> Option<String> {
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
            '{' => {
                let nome: String = cs.by_ref().take_while(|&c| c != '}').collect();
                t.push_str(valores.iter().find(|(k, _)| *k == nome)?.1);
            }
            c => t.push(c),
        }
    }
    Some(t)
}

/// `str.splitlines()` do Python.
pub fn linhas_py(t: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let mut ini = 0;
    let mut cs = t.char_indices().peekable();
    while let Some((i, c)) = cs.next() {
        let quebra = matches!(
            c,
            '\n' | '\r'
                | '\x0b'
                | '\x0c'
                | '\x1c'
                | '\x1d'
                | '\x1e'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if quebra {
            v.push(&t[ini..i]);
            let mut fim = i + c.len_utf8();
            if c == '\r' {
                if let Some(&(j, '\n')) = cs.peek() {
                    cs.next();
                    fim = j + 1;
                }
            }
            ini = fim;
        }
    }
    if ini < t.len() {
        v.push(&t[ini..]);
    }
    v
}

/// `st_mtime` do Python (0 se não der para ler).
pub fn mtime(arq: &Path) -> f64 {
    std::fs::metadata(arq)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Os arquivos da pasta e das subpastas (caminho completo, caminho relativo), em ordem de nome: em cada pasta
/// primeiro os arquivos, depois as subpastas.
pub fn arquivos(pasta: &Path, rel: &str, saida: &mut Vec<(String, String)>) {
    let Ok(itens) = std::fs::read_dir(pasta) else {
        return;
    };
    let mut itens: Vec<_> = itens.flatten().collect();
    itens.sort_by_key(|d| d.file_name());
    let mut subpastas = Vec::new();
    for d in itens {
        let nome = d.file_name().to_string_lossy().into_owned();
        let r = if rel.is_empty() {
            nome.clone()
        } else {
            caminho::juntar(rel, &[&nome])
        };
        if d.path().is_dir() {
            subpastas.push((d.path(), r));
        } else if d.path().is_file() {
            saida.push((d.path().display().to_string(), r));
        }
    }
    for (p, r) in subpastas {
        arquivos(&p, &r, saida);
    }
}

/// Deixa o resultado de uma revisão sem histórico próprio na tarefa do Mês (`nucleo::fechamento::
/// registrar_resultado`), para o Mês mostrar Erro ou Feita sozinho. `base` = pasta da automação (o
/// `fechamento/` fica na raiz, acima dela); sem empresa da Central, sem competência ou sem raiz, não faz
/// nada. Devolve o erro de gravação, para o registro da tela.
pub fn registrar_no_mes(
    base: &Path,
    empresa: Option<&str>,
    aut_id: &str,
    comp: Option<String>,
    erros: usize,
    atencao: usize,
    arquivo: &str,
) -> Option<String> {
    let (empresa, comp) = (empresa.filter(|e| !e.is_empty())?, comp?);
    let raiz = base.ancestors().find(|p| nucleo::raiz::e_raiz(p))?;
    let agora = chrono::Local::now().naive_local();
    nucleo::fechamento::registrar_resultado(
        raiz, &comp, empresa, aut_id, erros, atencao, arquivo, agora,
    )
    .err()
    .map(|e| format!("Não consegui marcar a tarefa no Mês: {e}"))
}

/// Último dia do mês (a data dos lançamentos do TXT).
pub fn ultimo_dia(m: u32, a: i32) -> u32 {
    let (am, mm) = if m == 12 { (a + 1, 1) } else { (a, m + 1) };
    chrono::NaiveDate::from_ymd_opt(am, mm, 1)
        .and_then(|d| d.pred_opt())
        .map_or(31, |d| chrono::Datelike::day(&d))
}

/// As regras de uma revisão para a empresa pedida pela Central (`cadastro.Regras.da_empresa`): (regras do cadastro, arquivo
/// das particularidades); `None` se ela não estiver no cadastro com a revisão ligada.
pub fn regras_da_revisao(
    base: &Path,
    pedida: &str,
    automacao: &str,
) -> Result<Option<(Value, PathBuf)>, String> {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return Ok(None);
    };
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    if let Some((arq, e)) = erros.first() {
        return Err(format!("{}: {e}", arq.display()));
    }
    let Some(emp) = cadastro::achar(&todas, pedida) else {
        return Ok(None);
    };
    if !emp.automacoes.iter().any(|a| a == automacao) {
        return Ok(None);
    }
    let arq = emp.pasta_cadastro.join(format!("{automacao}.json"));
    match cad.adaptar(emp, automacao, &mut Vec::new()) {
        Some(Ok(v)) => Ok(Some((v, arq))),
        Some(Err(e)) => Err(e.to_string()),
        None => Ok(None),
    }
}
