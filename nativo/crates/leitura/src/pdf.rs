//! Texto do PDF linha a linha, como o `extract_text(extraction_mode="layout")` do pypdf: os caracteres de cada
//! página são juntados pela altura (mesma linha de base = mesma linha) e lidos da esquerda para a direita, com um
//! espaço onde há um vão entre eles. As automações procuram rótulos e valores na mesma linha, então o que importa
//! é a linha e a ordem; a quantidade de espaços (o pypdf imita a coluna) não.

use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Um caractere da página: posição da linha de base, onde termina e o tamanho da fonte.
#[derive(Debug, Clone, Copy)]
struct Letra {
    c: char,
    x: f32,
    y: f32,
    direita: f32,
    fonte: f32,
}

/// Onde procurar a biblioteca do pdfium: `PDFIUM_DIR`, a pasta do programa, a pasta atual e o `nativo/pdfium` que
/// o `gerar_nativo.ps1` baixa (para o `cargo test` no Windows).
fn pastas() -> Vec<PathBuf> {
    let mut p = Vec::new();
    if let Some(d) = std::env::var_os("PDFIUM_DIR") {
        p.push(PathBuf::from(d));
    }
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        p.push(d);
    }
    p.push(PathBuf::from("."));
    let nativo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pdfium");
    p.push(nativo.join("bin"));
    p.push(nativo.join("lib"));
    p
}

fn pdfium() -> Result<&'static Pdfium, String> {
    static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();
    PDFIUM
        .get_or_init(|| {
            let mut tentativas = Vec::new();
            for pasta in pastas() {
                let arq = Pdfium::pdfium_platform_library_name_at_path(&pasta);
                match Pdfium::bind_to_library(&arq) {
                    Ok(b) => return Ok(Pdfium::new(b)),
                    Err(e) => tentativas.push(format!("{}: {e}", arq.display())),
                }
            }
            Err(format!(
                "Não achei o pdfium (leitor de PDF), que fica ao lado do programa:\n{}",
                tentativas.join("\n")
            ))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// As letras de uma página (sem as que o pdfium inventa entre palavras e no fim das linhas).
fn letras(pagina: &PdfPage) -> Result<Vec<Letra>, PdfiumError> {
    let texto = pagina.text()?;
    let mut v = Vec::new();
    for ch in texto.chars().iter() {
        if ch.is_generated().unwrap_or(false) {
            continue;
        }
        let Some(c) = ch.unicode_char() else {
            continue;
        };
        if c == '\r' || c == '\n' || c == '\0' {
            continue;
        }
        let Ok((x, y)) = ch.origin() else {
            continue;
        };
        let caixa = ch.loose_bounds().or_else(|_| ch.tight_bounds());
        let direita = caixa.map(|r| r.right().value).unwrap_or(x.value);
        v.push(Letra {
            c,
            x: x.value,
            y: y.value,
            direita: direita.max(x.value),
            fonte: ch.scaled_font_size().value.max(1.0),
        });
    }
    Ok(v)
}

/// As linhas de uma página: letras na mesma altura (até meia fonte de diferença), de cima para baixo.
fn linhas(mut letras: Vec<Letra>) -> Vec<String> {
    letras.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
    let mut grupos: Vec<(f32, f32, Vec<Letra>)> = Vec::new();
    for l in letras {
        match grupos.last_mut() {
            Some((y, fonte, g)) if (*y - l.y).abs() <= 0.5 * fonte.max(l.fonte) => {
                g.push(l);
                *fonte = fonte.max(l.fonte);
            }
            _ => grupos.push((l.y, l.fonte, vec![l])),
        }
    }
    grupos
        .into_iter()
        .map(|(_, _, mut g)| {
            g.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut s = String::new();
            let mut antes: Option<Letra> = None;
            for l in g {
                if let Some(a) = antes {
                    let vao = l.x - a.direita;
                    if vao > 0.2 * l.fonte.max(a.fonte) && a.c != ' ' && l.c != ' ' {
                        s.push(' ');
                    }
                }
                s.push(l.c);
                antes = Some(l);
            }
            s.trim_end().to_string()
        })
        .collect()
}

/// O texto do PDF: as linhas de todas as páginas, separadas por "\n".
pub fn texto(arq: &Path) -> Result<String, String> {
    let pdfium = pdfium()?;
    let doc = pdfium
        .load_pdf_from_file(arq, None)
        .map_err(|e| e.to_string())?;
    let mut todas = Vec::new();
    for pagina in doc.pages().iter() {
        todas.extend(linhas(letras(&pagina).map_err(|e| e.to_string())?));
    }
    Ok(todas.join("\n"))
}

/// A posição de cada caractere da página (pelo índice do pdfium) na ordem em que o PDF escreve: o número do objeto de
/// texto na ordem do conteúdo da página (os de dentro de um formulário no lugar dele) e a posição dentro do objeto.
/// O pdfium monta a lista dos caracteres numa ordem dele (junta objetos da mesma linha), o pdfminer não.
fn ordem_do_pdf(pagina: &PdfPage, texto: &PdfPageText) -> Vec<Option<(usize, usize)>> {
    fn visitar(
        obj: &PdfPageObject,
        texto: &PdfPageText,
        k: &mut usize,
        ordem: &mut Vec<Option<(usize, usize)>>,
    ) {
        match obj {
            PdfPageObject::Text(t) => {
                if let Ok(cs) = texto.chars_for_object(t) {
                    for (j, c) in cs.iter().enumerate() {
                        if let Some(o) = ordem.get_mut(c.index()) {
                            *o = Some((*k, j));
                        }
                    }
                }
                *k += 1;
            }
            PdfPageObject::XObjectForm(f) => {
                for o in f.iter() {
                    visitar(&o, texto, k, ordem);
                }
            }
            _ => {}
        }
    }
    let mut ordem = vec![None; texto.len() as usize];
    let mut k = 0;
    for obj in pagina.objects().iter() {
        visitar(&obj, texto, &mut k, &mut ordem);
    }
    ordem
}

/// Os caracteres de cada página, nas coordenadas do pdfplumber (ver [`crate::plumber`]): sem os que o pdfium
/// inventa; a caixa é a do avanço da letra (a "loose" do pdfium), com a altura do tamanho da fonte acima da
/// descida, como o pdfminer. `fluxo`: na ordem em que o PDF escreve (a do pdfminer), não na do pdfium.
pub fn caracteres(arq: &Path, fluxo: bool) -> Result<Vec<Vec<crate::plumber::Caractere>>, String> {
    use crate::plumber::Caractere;
    let pdfium = pdfium()?;
    let doc = pdfium
        .load_pdf_from_file(arq, None)
        .map_err(|e| e.to_string())?;
    let mut paginas = Vec::new();
    for pagina in doc.pages().iter() {
        let altura = pagina.height().value as f64;
        let texto = pagina.text().map_err(|e| e.to_string())?;
        let ordem = if fluxo {
            ordem_do_pdf(&pagina, &texto)
        } else {
            Vec::new()
        };
        let mut v = Vec::new();
        for ch in texto.chars().iter() {
            if ch.is_generated().unwrap_or(false) {
                continue;
            }
            let Some(t) = ch.unicode_string() else {
                continue;
            };
            if t == "\r" || t == "\n" || t == "\0" || t == "\r\n" {
                continue;
            }
            let Ok(caixa) = ch.loose_bounds().or_else(|_| ch.tight_bounds()) else {
                continue;
            };
            let angulo = ch.angle_radians().unwrap_or(0.0) as f64;
            let upright = angulo.cos().abs() > 1e-6;
            let (x0, x1) = (caixa.left().value as f64, caixa.right().value as f64);
            let (top, bottom) = if upright && angulo.cos() > 0.0 {
                let fonte = ch.scaled_font_size().value as f64;
                let base = caixa.bottom().value as f64;
                (altura - (base + fonte), altura - base)
            } else {
                (
                    altura - caixa.top().value as f64,
                    altura - caixa.bottom().value as f64,
                )
            };
            let cor = ch.fill_color().ok().map(|c| {
                vec![
                    c.red() as f64 / 255.0,
                    c.green() as f64 / 255.0,
                    c.blue() as f64 / 255.0,
                ]
            });
            let chave = ordem.get(ch.index()).copied().flatten();
            v.push((
                chave,
                Caractere {
                    texto: t,
                    x0,
                    x1,
                    top,
                    bottom,
                    upright,
                    cor,
                },
            ));
        }
        if fluxo {
            // sem objeto (não deveria acontecer) vai para o fim, na ordem do pdfium
            v.sort_by_key(|(chave, _)| chave.unwrap_or((usize::MAX, 0)));
        }
        paginas.push(v.into_iter().map(|(_, c)| c).collect());
    }
    Ok(paginas)
}

/// O texto do PDF como o `leitura_pdf.texto_pdf(caminho, filtrar=..., fluxo=...)` do Python (pdfplumber):
/// por linhas ou, com `fluxo`, na ordem em que o PDF escreve.
pub fn texto_como_pdfplumber(arq: &Path, filtrar: bool, fluxo: bool) -> Result<String, String> {
    Ok(crate::plumber::texto(
        &caracteres(arq, fluxo)?,
        filtrar,
        fluxo,
    ))
}

/// Se o pdfium foi achado (os testes que leem PDF de verdade pulam sem ele).
pub fn disponivel() -> bool {
    pdfium().is_ok()
}
