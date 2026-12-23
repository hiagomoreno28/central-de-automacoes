//! Emitir balancete: tira o balancete no Domínio e salva em PDF, para empresas digitadas na hora (sem cadastro).
//! Só existe em Rust: abre pelo painel lateral da Central nativa, não pelos cartões das empresas. Usa o robô e
//! as ações de receita dos Relatórios da Folha (`folha::robo`), com a receita própria em `receita.json`.

pub mod tela;

use crate::folha::{self, Falha};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Pasta da automação (na raiz das automações): `receita.json`, `calibracao.json` e `alvos/`.
pub const PASTA: &str = "Emitir Balancete";
pub const RECEITA: &str = "receita.json";
pub const NOME: &str = "Emitir balancete";

fn passo(acao: &str, valor: &str) -> Value {
    json!({"acao": acao, "valor": valor})
}

fn exato(acao: &str, valor: &str) -> Value {
    json!({"acao": acao, "valor": valor, "exato": true})
}

/// A receita de fábrica, gravada no `receita.json` quando ele não existe: F8, empresa, Enter, 3 s; Alt+R, B;
/// competência, Alt+O; espera o balancete abrir (até 60 s, segue assim que o ícone PDF aparece); clica no PDF e
/// salva como "balancete Empresa MM-AAAA".
pub fn padrao() -> Value {
    json!([
        passo("tecla", "f8"),
        passo("esperar", "1"),
        passo("digitar", "{empresa}"),
        passo("tecla", "enter"),
        exato("esperar", "3"),
        passo("atalho", "alt+r"),
        passo("esperar", "0.6"),
        passo("tecla", "b"),
        passo("esperar", "2"),
        passo("escrever", "{competencia_digitos}"),
        passo("esperar", "0.5"),
        passo("atalho", "alt+o"),
        passo("verificar_relatorio", "60"),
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
    ])
}

/// A receita do `receita.json` (criado com a de fábrica se não existir).
pub fn carregar(base: &Path) -> Result<Value, String> {
    let arq = base.join(RECEITA);
    if arq.exists() {
        return nucleo::json::ler(&arq).map_err(|e| format!("{}: {e}", arq.display()));
    }
    std::fs::create_dir_all(base).map_err(|e| format!("{}: {e}", base.display()))?;
    let p = padrao();
    folha::gravar_json(&arq, &p)?;
    Ok(p)
}

/// Onde o robô acha a posição do ícone PDF: a calibração desta pasta; sem ela, a dos Relatórios da Folha (a
/// pré-visualização do Domínio é a mesma); sem nenhuma, esta pasta (o robô pede o "Calibrar cliques").
pub fn base_do_robo(base: &Path, pasta_folha: Option<&Path>) -> PathBuf {
    if base.join(folha::CALIBRACAO).exists() {
        return base.to_path_buf();
    }
    match pasta_folha {
        Some(f) if f.join(folha::CALIBRACAO).exists() => f.to_path_buf(),
        _ => base.to_path_buf(),
    }
}

/// As empresas digitadas, uma por linha (sem linhas vazias nem repetidas).
pub fn empresas(texto: &str) -> Vec<String> {
    let mut lista: Vec<String> = Vec::new();
    for l in texto.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !lista.iter().any(|e| e.to_lowercase() == l.to_lowercase()) {
            lista.push(l.to_string());
        }
    }
    lista
}

/// O aviso se faltar algo para o Iniciar.
pub fn validar_inicio(emps: &[String], comp: &str) -> Option<(&'static str, &'static str)> {
    if emps.is_empty() {
        return Some(("Faltam dados", "Digite a empresa como no F8 do Domínio."));
    }
    if !crate::comum::comp_valida(comp) {
        return Some(("Competência", "Use o formato MM/AAAA."));
    }
    None
}

/// Variáveis da receita para uma empresa (`comp` já validada).
pub fn contexto(nome: &str, comp: &str) -> Map<String, Value> {
    let (mm, aaaa) = comp.split_once('/').unwrap_or((comp, ""));
    let ultimo = crate::comum::ultimo_dia(mm.parse().unwrap_or(1), aaaa.parse().unwrap_or(0));
    let mut ctx = Map::new();
    for (k, v) in [
        ("empresa", nome.to_string()),
        ("empresa_nome", folha::limpo(nome)),
        ("competencia", comp.to_string()),
        ("competencia_digitos", format!("{mm}{aaaa}")),
        ("data_inicial", format!("01{mm}{aaaa}")),
        ("data_final", format!("{ultimo:02}{mm}{aaaa}")),
        ("arquivo_nome", nome_arquivo(nome, comp)),
    ] {
        ctx.insert(k.into(), Value::String(v));
    }
    ctx
}

/// "balancete Empresa MM-AAAA" (sem os caracteres que o Windows não aceita em nome de arquivo).
pub fn nome_arquivo(nome: &str, comp: &str) -> String {
    folha::limpo(&format!("balancete {nome} {}", comp.replace('/', "-")))
}

/// O laço do Iniciar: a receita inteira para cada empresa. `passo(p, acao, valor)` faz um passo de verdade (no
/// Simular, nada). Depois de um erro, Esc 2x antes da próxima empresa (a tela pode ter ficado aberta).
pub fn rodar(
    receita: &Value,
    emps: &[String],
    comp: &str,
    passo: &mut dyn FnMut(&Value, &str, &str) -> Result<(), Falha>,
    log: &mut dyn FnMut(String),
    parado: &dyn Fn() -> bool,
    relogio: &mut dyn FnMut() -> f64,
) {
    let Some(passos) = receita.as_array() else {
        return log(format!(
            "✖ ERRO: o {RECEITA} tem de ser uma lista de passos."
        ));
    };
    let inicio_geral = relogio();
    let (mut salvos, mut erro_antes) = (0, false);
    for nome in emps {
        if erro_antes {
            log("  Esc 2x para sair do que ficou aberto".into());
            let esc = json!({"acao": "tecla", "valor": "esc", "vezes": 2});
            let espera = json!({"acao": "esperar", "valor": "1.5"});
            for (p, a, v) in [(esc, "tecla", "esc"), (espera, "esperar", "1.5")] {
                log(format!("   {a}: {v}"));
                if let Err(Falha::Erro(e)) = passo(&p, a, v) {
                    return log(format!("  ✖ ERRO: {e}"));
                }
            }
        }
        let ctx = contexto(nome, comp);
        log(format!("▶ {nome} | {comp}"));
        let inicio = relogio();
        let mut resultado = Ok(());
        for p in passos {
            if parado() {
                return log("Interrompido.".into());
            }
            let feito = folha::texto_passo(p, &ctx)
                .map_err(Falha::Erro)
                .and_then(|(a, v)| {
                    log(format!("   {a}: {v}"));
                    if a == "comentario" {
                        Ok(())
                    } else {
                        passo(p, &a, &v)
                    }
                });
            if let Err(f) = feito {
                resultado = Err(f);
                break;
            }
        }
        let gasto = relogio() - inicio;
        erro_antes = matches!(resultado, Err(Falha::Erro(_)));
        match resultado {
            Ok(()) => {
                salvos += 1;
                log(format!(
                    "  ✔ salvo: {}.pdf ({gasto:.0} s)",
                    nome_arquivo(nome, comp)
                ));
            }
            Err(Falha::SemDados) => log(format!(
                "  ⚠ o balancete não abriu (sem dados?): aviso fechado, empresa pulada ({gasto:.0} s)"
            )),
            Err(Falha::Erro(e)) => log(format!("  ✖ ERRO: {e} ({gasto:.0} s)")),
        }
    }
    log(format!(
        "Concluído em {}: {salvos} de {} salvo(s).",
        folha::duracao(relogio() - inicio_geral),
        emps.len()
    ));
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Roda com um robô de mentira que guarda os passos e falha nos pedidos.
    fn simular(
        emps: &[&str],
        falhas: &[(usize, Falha)],
        parar_em: Option<usize>,
    ) -> (Vec<String>, Vec<String>) {
        let emps: Vec<String> = emps.iter().map(|e| e.to_string()).collect();
        let (mut feitos, mut registro) = (Vec::new(), Vec::new());
        let n = std::cell::Cell::new(0usize);
        let mut t = 0.0;
        rodar(
            &padrao(),
            &emps,
            "09/2026",
            &mut |_, a, v| {
                feitos.push(format!("{a}: {v}"));
                let i = n.get();
                n.set(i + 1);
                match falhas.iter().find(|(k, _)| *k == i) {
                    Some((_, f)) => Err(f.clone()),
                    None => Ok(()),
                }
            },
            &mut |m| registro.push(m),
            &|| parar_em.is_some_and(|p| n.get() >= p),
            &mut || {
                t += 2.5;
                t
            },
        );
        (feitos, registro)
    }

    #[test]
    fn receita_de_fabrica_faz_o_que_foi_pedido() {
        let (feitos, registro) = simular(&["Cd Produtos"], &[], None);
        assert_eq!(
            feitos,
            [
                "tecla: f8",
                "esperar: 1",
                "digitar: Cd Produtos",
                "tecla: enter",
                "esperar: 3",
                "atalho: alt+r",
                "esperar: 0.6",
                "tecla: b",
                "esperar: 2",
                "escrever: 092026",
                "esperar: 0.5",
                "atalho: alt+o",
                "verificar_relatorio: 60",
                "clicar_alvo: icone_pdf",
                "esperar_janela_salvar: 15",
                "nome_arquivo: balancete Cd Produtos 09-2026",
                "atalho: alt+s",
                "conferir_salvou: 10",
                "esperar: 6",
                "tecla: esc",
                "esperar: 3",
                "tecla: esc",
                "esperar: 3",
            ]
        );
        assert!(
            registro.contains(&"  ✔ salvo: balancete Cd Produtos 09-2026.pdf (2 s)".to_string())
        );
        assert_eq!(
            registro.last().unwrap(),
            "Concluído em 0 min 7 s: 1 de 1 salvo(s)."
        );
    }

    #[test]
    fn esperas_do_pedido_sao_exatas() {
        // 3 s depois do Enter e o fim do salvamento sem o FATOR_ESPERA; os de menu com ele, como na Folha
        let r = padrao();
        let p = &r.as_array().unwrap()[4];
        assert_eq!(folha::segundos(p, "3").unwrap(), 3.0);
        let menu = &r.as_array().unwrap()[6];
        assert!((folha::segundos(menu, "0.6").unwrap() - 0.96).abs() < 1e-9);
    }

    #[test]
    fn sem_dados_pula_e_erro_fecha_antes_da_proxima() {
        // 12 = verificar_relatorio da 1ª empresa; 13 + 15 = nome_arquivo da 2ª
        let (feitos, registro) = simular(
            &["A", "B", "C"],
            &[
                (12, Falha::SemDados),
                (13 + 15, Falha::Erro("janela".into())),
            ],
            None,
        );
        // A pulada logo depois do verificar; B com erro; C começa com Esc 2x
        assert_eq!(feitos[13], "tecla: f8");
        assert!(registro
            .iter()
            .any(|l| l.starts_with("  ⚠ o balancete não abriu")));
        assert!(registro.iter().any(|l| l.starts_with("  ✖ ERRO: janela")));
        let c = feitos.iter().rposition(|f| f == "tecla: f8").unwrap();
        assert_eq!(feitos[c - 2], "tecla: esc");
        assert_eq!(feitos[c - 1], "esperar: 1.5");
        assert_eq!(
            registro.last().unwrap().split(": ").last().unwrap(),
            "1 de 3 salvo(s)."
        );
    }

    #[test]
    fn parar_interrompe() {
        let (feitos, registro) = simular(&["A", "B"], &[], Some(5));
        assert_eq!(feitos.len(), 5);
        assert_eq!(registro.last().unwrap(), "Interrompido.");
    }

    #[test]
    fn empresas_e_nomes() {
        assert_eq!(
            empresas("  Cd Produtos \n\ncd produtos\nTecmobil\n"),
            ["Cd Produtos", "Tecmobil"]
        );
        assert_eq!(
            nome_arquivo("A/B: Ltda", "07/2026"),
            "balancete A_B_ Ltda 07-2026"
        );
        assert!(validar_inicio(&[], "09/2026").is_some());
        assert!(validar_inicio(&["A".into()], "13/2026").is_some());
        assert!(validar_inicio(&["A".into()], "09/2026").is_none());
    }

    #[test]
    fn robo_usa_a_calibracao_da_folha_se_nao_tiver_a_propria() {
        let tmp = std::env::temp_dir().join(format!("emitir_balancete_{}", std::process::id()));
        let (eu, folha) = (tmp.join("eu"), tmp.join("folha"));
        std::fs::create_dir_all(&eu).unwrap();
        std::fs::create_dir_all(&folha).unwrap();
        assert_eq!(base_do_robo(&eu, Some(&folha)), eu);
        std::fs::write(folha.join(folha::CALIBRACAO), "{}").unwrap();
        assert_eq!(base_do_robo(&eu, Some(&folha)), folha);
        std::fs::write(eu.join(folha::CALIBRACAO), "{}").unwrap();
        assert_eq!(base_do_robo(&eu, Some(&folha)), eu);
        assert_eq!(carregar(&eu).unwrap(), padrao());
        assert!(eu.join(RECEITA).exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
