//! As fórmulas das revisões (`avaliar` do `.py`): números, nomes de valores, + - * / e parênteses, com a mesma
//! gramática do `ast.parse` e os mesmos erros (o resto, como `**` e `%`, é "fórmula inválida").

use super::round2;

/// Erro de uma fórmula: conta que não existe (o `KeyError` do `.py`) ou fórmula inválida.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroFormula {
    Falta(String),
    Invalida(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Nome(String),
    Op(String),
    Abre,
    Fecha,
}

/// `None` = erro de sintaxe (o `SyntaxError` do `ast.parse`).
fn tokens(f: &str) -> Option<Vec<Tok>> {
    let cs: Vec<char> = f.chars().collect();
    let mut v = Vec::new();
    let mut i = 0;
    // o ast.parse não aceita espaço no começo (IndentationError)
    if cs.first().is_some_and(|c| *c == ' ' || *c == '\t') {
        return None;
    }
    while i < cs.len() {
        let c = cs[i];
        if c == ' ' || c == '\t' {
            i += 1;
        } else if c == '#' {
            break; // comentário até o fim
        } else if c.is_ascii_digit()
            || (c == '.' && cs.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            let ini = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.' || cs[i] == '_') {
                i += 1;
            }
            if i < cs.len() && (cs[i] == 'e' || cs[i] == 'E') {
                let mut j = i + 1;
                if j < cs.len() && (cs[j] == '+' || cs[j] == '-') {
                    j += 1;
                }
                if j < cs.len() && cs[j].is_ascii_digit() {
                    i = j;
                    while i < cs.len() && cs[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            if i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_') {
                return None;
            }
            let t: String = cs[ini..i].iter().filter(|c| **c != '_').collect();
            v.push(Tok::Num(t.parse().ok()?));
        } else if c.is_alphabetic() || c == '_' {
            let ini = i;
            while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_') {
                i += 1;
            }
            v.push(Tok::Nome(cs[ini..i].iter().collect()));
        } else if c == '(' {
            v.push(Tok::Abre);
            i += 1;
        } else if c == ')' {
            v.push(Tok::Fecha);
            i += 1;
        } else if "+-*/%".contains(c) {
            let dobro = (c == '*' || c == '/') && cs.get(i + 1) == Some(&c);
            v.push(Tok::Op(if dobro {
                format!("{c}{c}")
            } else {
                c.to_string()
            }));
            i += if dobro { 2 } else { 1 };
        } else {
            return None;
        }
    }
    Some(v)
}

#[derive(Debug, Clone)]
enum No {
    Num(f64),
    Nome(String),
    Menos(Box<No>),
    /// unário "+": o `.py` não aceita (fórmula inválida sem olhar o resto)
    Mais,
    Bin(String, Box<No>, Box<No>),
}

struct Analise {
    t: Vec<Tok>,
    i: usize,
}

impl Analise {
    fn olha(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn op(&self, ops: &[&str]) -> Option<String> {
        match self.olha() {
            Some(Tok::Op(o)) if ops.contains(&o.as_str()) => Some(o.clone()),
            _ => None,
        }
    }
    // soma: termo (("+"|"-") termo)*
    fn soma(&mut self) -> Option<No> {
        let mut a = self.termo()?;
        while let Some(o) = self.op(&["+", "-"]) {
            self.i += 1;
            let b = self.termo()?;
            a = No::Bin(o, Box::new(a), Box::new(b));
        }
        Some(a)
    }
    // termo: fator (("*"|"/"|"//"|"%") fator)*
    fn termo(&mut self) -> Option<No> {
        let mut a = self.fator()?;
        while let Some(o) = self.op(&["*", "/", "//", "%"]) {
            self.i += 1;
            let b = self.fator()?;
            a = No::Bin(o, Box::new(a), Box::new(b));
        }
        Some(a)
    }
    // fator: ("+"|"-") fator | potencia
    fn fator(&mut self) -> Option<No> {
        if let Some(o) = self.op(&["+", "-"]) {
            self.i += 1;
            let f = self.fator()?;
            return Some(if o == "-" {
                No::Menos(Box::new(f))
            } else {
                No::Mais
            });
        }
        self.potencia()
    }
    // potencia: atomo ("**" fator)?
    fn potencia(&mut self) -> Option<No> {
        let a = self.atomo()?;
        if self.op(&["**"]).is_some() {
            self.i += 1;
            let b = self.fator()?;
            return Some(No::Bin("**".into(), Box::new(a), Box::new(b)));
        }
        Some(a)
    }
    fn atomo(&mut self) -> Option<No> {
        let t = self.olha()?.clone();
        self.i += 1;
        match t {
            Tok::Num(n) => Some(No::Num(n)),
            Tok::Nome(n) => Some(No::Nome(n)),
            Tok::Abre => {
                let d = self.soma()?;
                if self.olha() != Some(&Tok::Fecha) {
                    return None;
                }
                self.i += 1;
                Some(d)
            }
            _ => None,
        }
    }
}

fn invalida() -> ErroFormula {
    ErroFormula::Invalida("fórmula inválida".into())
}

fn ev(n: &No, valores: &dyn Fn(&str) -> Option<f64>) -> Result<f64, ErroFormula> {
    match n {
        No::Num(v) => Ok(*v),
        No::Nome(k) => valores(k).ok_or_else(|| ErroFormula::Falta(k.clone())),
        No::Menos(x) => Ok(-ev(x, valores)?),
        No::Mais => Err(invalida()),
        No::Bin(o, a, b) => {
            let (a, b) = (ev(a, valores)?, ev(b, valores)?);
            match o.as_str() {
                "+" => Ok(a + b),
                "-" => Ok(a - b),
                "*" => Ok(a * b),
                "/" if b == 0.0 => Err(ErroFormula::Invalida("divisão por zero".into())),
                "/" => Ok(a / b),
                _ => Err(invalida()),
            }
        }
    }
}

/// Calcula a fórmula só com + - * / e nomes de valores (o `avaliar` do `.py`, sem eval). `valores` = o valor de
/// cada nome (`None` = o `KeyError` do `.py`); `sintaxe` = a mensagem que o `.py` dá ao `SyntaxError`.
pub fn avaliar(
    formula: &str,
    valores: impl Fn(&str) -> Option<f64>,
    sintaxe: &str,
) -> Result<f64, ErroFormula> {
    let erro = || ErroFormula::Invalida(sintaxe.to_string());
    let t = tokens(formula).ok_or_else(erro)?;
    if t.is_empty() {
        return Err(erro());
    }
    let mut a = Analise { t, i: 0 };
    let no = a.soma();
    let Some(no) = no.filter(|_| a.i == a.t.len()) else {
        return Err(erro());
    };
    Ok(round2(ev(&no, &valores)?))
}
