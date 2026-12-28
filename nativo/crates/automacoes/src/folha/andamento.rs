//! O andamento do robô, montado com as linhas que o [`super::rodar`] já escreve no registro: o que está rodando, o que
//! foi salvo, o que não tinha dados e o que deu erro, por empresa. O robô não muda por causa da tela.

/// Como terminou um relatório de uma empresa.
#[derive(Debug, Clone, PartialEq)]
pub enum Fim {
    /// o nome do arquivo
    Salvo(String),
    SemDados,
    Erro(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Andamento {
    pub emps: Vec<String>,
    pub rels: Vec<String>,
    /// no Simular nada é enviado ao Domínio, e "salvo" quer dizer só que os passos foram escritos
    pub simular: bool,
    /// um por relatório que já terminou ou está rodando, na ordem em que o robô faz
    feitos: Vec<Option<Fim>>,
    /// o passo de agora ("tecla: f8")
    pub passo: String,
    /// "Concluído em 3 min 10 s." ou o motivo de ter parado antes
    pub fim: Option<String>,
    /// chegou ao último relatório
    pub concluido: bool,
}

/// A situação de uma empresa na lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situacao {
    Fila,
    Rodando,
    Pronta,
    ComErro,
}

impl Andamento {
    pub fn novo(emps: Vec<String>, rels: Vec<String>, simular: bool) -> Self {
        Self {
            emps,
            rels,
            simular,
            feitos: Vec::new(),
            passo: String::new(),
            fim: None,
            concluido: false,
        }
    }

    /// Uma linha do registro.
    pub fn linha(&mut self, l: &str) {
        if l.starts_with("▶ ") {
            self.feitos.push(None);
            self.passo.clear();
        } else if let Some(t) = l.strip_prefix("  ✔ salvo: ") {
            self.terminou(Fim::Salvo(sem_tempo(t)));
        } else if l.starts_with("  ⚠ sem dados") {
            self.terminou(Fim::SemDados);
        } else if let Some(t) = l.strip_prefix("  ✖ ERRO: ") {
            if matches!(self.feitos.last(), Some(None)) {
                self.terminou(Fim::Erro(sem_tempo(t)));
            } else {
                // erro entre uma empresa e outra: o robô para
                self.fim = Some(t.to_string());
            }
        } else if l.starts_with("Concluído em ") {
            self.fim = Some(l.to_string());
            self.concluido = true;
        } else if l == "Interrompido." {
            self.fim = Some(l.to_string());
        } else if let Some(t) = l.strip_prefix("   ") {
            self.passo = t.to_string();
        } else if l.starts_with("Deixe o Domínio") {
            self.passo = l.to_string();
        }
    }

    fn terminou(&mut self, f: Fim) {
        if let Some(u) = self.feitos.last_mut() {
            *u = Some(f);
        }
        self.passo.clear();
    }

    /// A tarefa acabou. Sem "Concluído" nem motivo, o robô caiu no meio.
    pub fn encerrar(&mut self) {
        if self.fim.is_none() {
            self.fim = Some("O robô parou antes do fim. Veja o registro.".into());
        }
        self.passo.clear();
    }

    pub fn total(&self) -> usize {
        self.emps.len() * self.rels.len()
    }

    pub fn terminados(&self) -> usize {
        self.feitos.iter().flatten().count()
    }

    /// (empresa, relatório) rodando agora.
    pub fn atual(&self) -> Option<(&str, &str)> {
        if self.fim.is_some() || !matches!(self.feitos.last(), Some(None)) {
            return None;
        }
        self.onde(self.feitos.len() - 1)
    }

    fn onde(&self, n: usize) -> Option<(&str, &str)> {
        let por = self.rels.len().max(1);
        Some((self.emps.get(n / por)?, self.rels.get(n % por)?))
    }

    /// Os que terminaram, na ordem: empresa, relatório e como foi.
    pub fn lista(&self) -> Vec<(&str, &str, &Fim)> {
        self.feitos
            .iter()
            .enumerate()
            .filter_map(|(n, f)| {
                let (e, r) = self.onde(n)?;
                Some((e, r, f.as_ref()?))
            })
            .collect()
    }

    /// A situação da empresa `i` e quantos relatórios dela terminaram.
    pub fn empresa(&self, i: usize) -> (Situacao, usize) {
        let por = self.rels.len();
        let dela = self.feitos.iter().skip(i * por).take(por);
        let feitos = dela.clone().flatten().count();
        let erro = dela.flatten().any(|f| matches!(f, Fim::Erro(_)));
        let sit = if erro {
            Situacao::ComErro
        } else if feitos == por {
            Situacao::Pronta
        } else if self.fim.is_none() && self.feitos.len() > i * por {
            Situacao::Rodando
        } else {
            Situacao::Fila
        };
        (sit, feitos)
    }
}

/// Tira o tempo do fim da linha: "resumo.pdf (12 s)".
fn sem_tempo(t: &str) -> String {
    match t.rfind(" (") {
        Some(i) if t.ends_with(" s)") => t[..i].to_string(),
        _ => t.to_string(),
    }
}

#[cfg(test)]
mod testes {
    use super::super::{rodar, Falha};
    use super::*;
    use serde_json::json;

    /// Roda o laço de verdade, com um passo que falha onde `falha` mandar.
    fn rodada(falha: impl Fn(usize) -> Option<Falha>, parar_em: usize) -> Andamento {
        let nomes = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (emps, rels) = (
            nomes(&["Tecmobil", "Gabardine"]),
            nomes(&["Resumo", "Férias"]),
        );
        let receita = json!([{"acao": "tecla", "valor": "enter"}]);
        let receitas = json!({"Resumo": receita, "Férias": receita});
        let a = std::cell::RefCell::new(Andamento::novo(emps.clone(), rels.clone(), true));
        rodar(
            &receitas,
            &emps,
            &rels,
            "11/2026",
            "C:\\x",
            &mut |_, _, v| match falha(a.borrow().terminados()) {
                Some(f) if v == "enter" => Err(f),
                _ => Ok(()),
            },
            &mut |l| a.borrow_mut().linha(&l),
            &|| a.borrow().terminados() >= parar_em,
            &mut || 0.0,
        );
        let mut a = a.into_inner();
        a.encerrar();
        a
    }

    #[test]
    fn tudo_salvo() {
        let a = rodada(|_| None, 99);
        assert_eq!((a.terminados(), a.total(), a.concluido), (4, 4, true));
        assert_eq!(a.empresa(1), (Situacao::Pronta, 2));
        assert_eq!(a.atual(), None);
        let l = a.lista();
        assert_eq!((l[3].0, l[3].1), ("Gabardine", "Férias"));
        assert!(matches!(l[0].2, Fim::Salvo(n) if n.ends_with(".pdf")));
    }

    #[test]
    fn erro_e_sem_dados_ficam_na_empresa_certa() {
        let a = rodada(
            |n| match n {
                0 => Some(Falha::SemDados),
                2 => Some(Falha::Erro("a janela não abriu".into())),
                _ => None,
            },
            99,
        );
        assert_eq!(a.empresa(0), (Situacao::Pronta, 2));
        assert_eq!(a.empresa(1), (Situacao::ComErro, 2));
        let l = a.lista();
        assert_eq!(l[0].2, &Fim::SemDados);
        assert_eq!(l[2].2, &Fim::Erro("a janela não abriu".into()));
        assert!(a.concluido);
    }

    #[test]
    fn interrompido_nao_e_concluido() {
        let a = rodada(|_| None, 2);
        assert_eq!(a.fim.as_deref(), Some("Interrompido."));
        assert!(!a.concluido);
        assert_eq!(a.empresa(1), (Situacao::Fila, 0));
    }

    #[test]
    fn mostra_o_que_esta_rodando() {
        let mut a = Andamento::novo(vec!["Tecmobil".into()], vec!["Resumo".into()], false);
        assert_eq!(a.atual(), None);
        a.linha("▶ Tecmobil | Resumo");
        a.linha("   tecla: f8");
        assert_eq!(a.atual(), Some(("Tecmobil", "Resumo")));
        assert_eq!(a.passo, "tecla: f8");
        assert_eq!(a.empresa(0), (Situacao::Rodando, 0));
        a.encerrar();
        assert_eq!(a.atual(), None);
        assert!(!a.concluido);
    }
}
