//! `str(Path(texto))` do Python: as automações montam caminhos de saída com `Path` e gravam o texto dele no
//! histórico, então o Rust precisa sair com o mesmo texto. No Windows `/` e `\` separam e viram `\`; nos
//! outros sistemas só `/` separa. Separadores repetidos, o do fim e os `.` do meio somem.

const SEP: char = if cfg!(windows) { '\\' } else { '/' };

fn separa(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// O texto de `Path(texto)` no Python.
pub fn normal(texto: &str) -> String {
    if texto.is_empty() {
        return ".".into();
    }
    // começo: "C:\" (Windows), "\\servidor\pasta\" (UNC) ou "/"; "//x" no Linux fica com as duas barras
    let mut resto = texto;
    let mut raiz = String::new();
    if cfg!(windows) {
        let b = texto.as_bytes();
        if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
            raiz.push_str(&texto[..2]);
            resto = &texto[2..];
        } else if b.len() > 2
            && separa(b[0] as char)
            && separa(b[1] as char)
            && !separa(b[2] as char)
        {
            // \\servidor\compartilhamento é a raiz inteira
            let partes: Vec<&str> = texto[2..].splitn(3, separa).collect();
            if partes.len() >= 2 && !partes[0].is_empty() && !partes[1].is_empty() {
                raiz = format!("\\\\{}\\{}", partes[0], partes[1]);
                resto = partes.get(2).copied().unwrap_or("");
                let itens = pedacos(resto);
                return if itens.is_empty() {
                    raiz + "\\"
                } else {
                    format!("{raiz}\\{}", itens.join("\\"))
                };
            }
        }
        if resto.starts_with(separa) {
            raiz.push('\\');
        }
    } else if resto.starts_with("//") && !resto.starts_with("///") {
        raiz.push_str("//");
    } else if resto.starts_with('/') {
        raiz.push('/');
    }
    let itens = pedacos(resto);
    if itens.is_empty() && raiz.is_empty() {
        return ".".into();
    }
    let mut s = raiz;
    s.push_str(&itens.join(&SEP.to_string()));
    s
}

fn pedacos(texto: &str) -> Vec<&str> {
    texto
        .split(separa)
        .filter(|p| !p.is_empty() && *p != ".")
        .collect()
}

/// `Path(a) / b / c...` do Python.
pub fn juntar(base: &str, partes: &[&str]) -> String {
    let mut s = normal(base);
    for p in partes {
        let b = p.as_bytes();
        let com_drive = cfg!(windows) && b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic();
        if com_drive {
            // outro drive (ou o mesmo, com caminho completo): começa de novo
            s = normal(p);
            continue;
        }
        if p.starts_with(separa) {
            // caminho completo: no Windows fica o drive de antes ("C:" + "\\x")
            let b = s.as_bytes();
            let drive = cfg!(windows)
                && b.len() >= 2
                && b[1] == b':'
                && !p.starts_with("\\\\")
                && !p.starts_with("//");
            s = normal(&if drive {
                format!("{}{p}", &s[..2])
            } else {
                p.to_string()
            });
            continue;
        }
        if s == "." {
            s = String::new();
        } else if !s.ends_with(SEP) && !(cfg!(windows) && s.len() == 2 && s.ends_with(':')) {
            s.push(SEP);
        }
        s.push_str(p);
    }
    normal(&s)
}

/// O último pedaço (`Path(texto).name`).
pub fn nome(texto: &str) -> String {
    normal(texto)
        .rsplit(separa)
        .next()
        .unwrap_or("")
        .to_string()
}
