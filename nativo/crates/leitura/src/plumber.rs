//! O texto do PDF como o `extract_text()` do pdfplumber (0.11), que as revisões do `.py` usam pelo
//! `leitura_pdf.py`: os caracteres de cada página viram palavras (vão de mais de 3 pt ou espaço quebra a
//! palavra), as palavras viram linhas (topo a até 3 pt), e as linhas saem com um espaço entre as palavras.
//! O mesmo filtro do cinza quase branco (`visivel`), que tira a cópia que o Domínio escreve nas linhas zebradas.
//!
//! As contas ficam aqui, sobre uma lista de [`Caractere`]: o teste confere com os caracteres que o próprio
//! pdfplumber tira do PDF, e o `pdf::caracteres` tira os mesmos dados do pdfium.

/// Um caractere da página, nas coordenadas do pdfplumber (de cima para baixo: `top` < `bottom`).
#[derive(Debug, Clone, PartialEq)]
pub struct Caractere {
    pub texto: String,
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub bottom: f64,
    /// texto em pé (não girado de 90°)
    pub upright: bool,
    /// cor de preenchimento, de 0 a 1 (cinza: 1 valor; RGB: 3; CMYK: 4); `None` = sem cor
    pub cor: Option<Vec<f64>>,
}

const X_TOL: f64 = 3.0;
const Y_TOL: f64 = 3.0;

/// `visivel()` do `leitura_pdf.py`: o cinza quase branco não conta.
pub fn visivel(c: &Caractere) -> bool {
    match &c.cor {
        None => true,
        Some(cor) if cor.is_empty() => true,
        Some(cor) if cor.len() == 4 => cor.iter().cloned().fold(f64::MIN, f64::max) > 0.1,
        Some(cor) => cor.iter().cloned().fold(f64::MAX, f64::min) < 0.85,
    }
}

/// `str.isspace()` do Python (não vazio; inclui os separadores 0x1c a 0x1f).
fn espaco(t: &str) -> bool {
    !t.is_empty()
        && t.chars()
            .all(|c| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}

fn ligadura(t: &str) -> &str {
    match t {
        "ﬀ" => "ff",
        "ﬃ" => "ffi",
        "ﬄ" => "ffl",
        "ﬁ" => "fi",
        "ﬂ" => "fl",
        "ﬆ" | "ﬅ" => "st",
        outro => outro,
    }
}

/// O grupo de cada objeto no `cluster_objects` do pdfplumber: valores distintos em ordem, juntos enquanto cada
/// um está a até `tol` do anterior.
fn grupo_de_cada<T>(xs: &[T], chave: impl Fn(&T) -> f64, tol: f64) -> Vec<usize> {
    let mut valores: Vec<f64> = xs.iter().map(&chave).collect();
    valores.sort_by(f64::total_cmp);
    valores.dedup();
    let mut grupo_de: Vec<(f64, usize)> = Vec::with_capacity(valores.len());
    let mut g = 0;
    for (i, v) in valores.iter().enumerate() {
        if i > 0 && *v > valores[i - 1] + tol {
            g += 1;
        }
        grupo_de.push((*v, g));
    }
    xs.iter()
        .map(|x| {
            let v = chave(x);
            grupo_de[grupo_de.partition_point(|(y, _)| y.total_cmp(&v).is_lt())].1
        })
        .collect()
}

/// `cluster_objects`: os objetos por grupo, na ordem em que vieram dentro de cada grupo.
fn agrupar<T: Clone>(xs: &[T], chave: impl Fn(&T) -> f64, tol: f64) -> Vec<Vec<T>> {
    let grupos = grupo_de_cada(xs, chave, tol);
    let mut com: Vec<(usize, &T)> = grupos.into_iter().zip(xs).collect();
    com.sort_by_key(|(g, _)| *g);
    let mut saida: Vec<Vec<T>> = Vec::new();
    let mut atual = None;
    for (g, x) in com {
        if atual != Some(g) {
            saida.push(Vec::new());
            atual = Some(g);
        }
        saida.last_mut().unwrap().push(x.clone());
    }
    saida
}

#[derive(Debug, Clone)]
struct Palavra {
    texto: String,
    top: f64,
}

/// `char_begins_new_word`: `em_pe` = da esquerda para a direita; senão, de cima para baixo.
fn nova_palavra(a: &Caractere, c: &Caractere, em_pe: bool) -> bool {
    let (ay, cy, ax, bx, cx) = if em_pe {
        (a.top, c.top, a.x0, a.x1, c.x0)
    } else {
        (a.x0, c.x0, a.top, a.bottom, c.top)
    };
    // as duas tolerâncias são 3: a troca de x e y no texto girado não muda nada
    cx < ax || cx > bx + X_TOL || (cy - ay).abs() > Y_TOL
}

fn juntar(cs: &[Caractere]) -> Palavra {
    Palavra {
        texto: cs.iter().map(|c| ligadura(&c.texto)).collect(),
        top: cs.iter().map(|c| c.top).fold(f64::MAX, f64::min),
    }
}

fn palavras(linha: &[Caractere], em_pe: bool, saida: &mut Vec<Palavra>) {
    let mut atual: Vec<Caractere> = Vec::new();
    let fecha = |atual: &mut Vec<Caractere>, saida: &mut Vec<Palavra>| {
        if !atual.is_empty() {
            saida.push(juntar(atual));
        }
        atual.clear();
    };
    for c in linha {
        if espaco(&c.texto) {
            fecha(&mut atual, saida);
        } else if c.texto.is_empty() {
            // `"" in ""` do Python: o caractere vazio é uma palavra sozinha
            fecha(&mut atual, saida);
            atual.push(c.clone());
            fecha(&mut atual, saida);
        } else if atual.last().is_some_and(|a| nova_palavra(a, c, em_pe)) {
            fecha(&mut atual, saida);
            atual.push(c.clone());
        } else {
            atual.push(c.clone());
        }
    }
    fecha(&mut atual, saida);
}

/// O texto de uma página. `fluxo` = `use_text_flow=True` (os caracteres na ordem em que o PDF os escreve).
pub fn texto_pagina(cs: &[Caractere], fluxo: bool) -> String {
    let mut ps = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        // groupby("upright"): blocos seguidos com o mesmo valor
        let em_pe = cs[i].upright;
        let mut j = i;
        while j < cs.len() && cs[j].upright == em_pe {
            j += 1;
        }
        let bloco = &cs[i..j];
        if fluxo {
            // na ordem do PDF o pdfplumber lê tudo da esquerda para a direita, até o texto girado
            palavras(bloco, true, &mut ps);
        } else if em_pe {
            for mut l in agrupar(bloco, |c| c.top, Y_TOL) {
                l.sort_by(|a, b| a.x0.total_cmp(&b.x0));
                palavras(&l, true, &mut ps);
            }
        } else {
            for mut l in agrupar(bloco, |c| c.x0, X_TOL) {
                l.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.bottom.total_cmp(&b.bottom)));
                palavras(&l, false, &mut ps);
            }
        }
        i = j;
    }
    // to_textmap(presorted=True): as palavras na ordem em que saíram; linha nova a cada troca de grupo do topo
    let grupos = grupo_de_cada(&ps, |p| p.top, Y_TOL);
    let mut s = String::new();
    let mut tam = 0;
    for (k, p) in ps.iter().enumerate() {
        if k > 0 && grupos[k] != grupos[k - 1] {
            s.push('\n');
            tam = 0;
        }
        if tam > 0 {
            s.push(' ');
        }
        s.push_str(&p.texto);
        tam += p.texto.chars().count() + usize::from(tam > 0);
    }
    s
}

/// O texto do PDF (`leitura_pdf.extrair`): páginas separadas por "\n"; `filtrar` tira o cinza quase branco.
pub fn texto(paginas: &[Vec<Caractere>], filtrar: bool, fluxo: bool) -> String {
    paginas
        .iter()
        .map(|cs| {
            if filtrar {
                let vis: Vec<Caractere> = cs.iter().filter(|c| visivel(c)).cloned().collect();
                texto_pagina(&vis, fluxo)
            } else {
                texto_pagina(cs, fluxo)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
