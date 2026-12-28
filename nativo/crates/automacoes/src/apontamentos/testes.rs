use super::*;
use crate::fechar_mes::{Achado, Alvo};

fn resultado(empresa: &str, achados: &[(Nivel, &str)]) -> Resultado {
    Resultado {
        alvo: Alvo {
            empresa: empresa.into(),
            pasta_empresa: String::new(),
            automacao: "conferencia_folha".into(),
            nome: "Conferência da Folha".into(),
            base: PathBuf::new(),
        },
        nivel: achados[0].0,
        resumo: String::new(),
        achados: achados
            .iter()
            .map(|(nivel, t)| Achado {
                nivel: *nivel,
                texto: t.to_string(),
            })
            .collect(),
    }
}

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("apontamentos_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn erros_primeiro_e_so_o_que_e_apontamento() {
    let rs = [
        resultado(
            "Tecmobil",
            &[
                (Nivel::Falta, "sem PDF"),
                (Nivel::Aviso, "confira"),
                (Nivel::Aviso, "confira"),
            ],
        ),
        resultado("Gabardine", &[(Nivel::Erro, "divergente")]),
        resultado("Cd Produtos", &[(Nivel::Ok, "tudo certo")]),
    ];
    let l = juntar(&rs);
    let v: Vec<_> = l.iter().map(|a| (a.empresa.as_str(), a.nivel)).collect();
    assert_eq!(v, [("Gabardine", Nivel::Erro), ("Tecmobil", Nivel::Aviso)]);
    assert_eq!(com_falta(&rs), 1);
}

#[test]
fn a_decisao_fica_gravada_por_competencia() {
    let p = pasta("grava");
    let k: Chave = ("Tecmobil".into(), "efd_icms".into(), "saldo".into());
    let m = Marca {
        situacao: Situacao::Descartado("estorno".into()),
        data: "08/12/2026".into(),
    };
    let mut nov = Marcas::ler(&p, "11/2026").unwrap();
    let mut out = Marcas::ler(&p, "10/2026").unwrap();
    assert_eq!(nov.marcar(&k, Some(m.clone())), Ok(None));
    // a outra competência não apaga a primeira
    out.marcar(&k, Some(m.clone())).unwrap();
    assert_eq!(Marcas::ler(&p, "11/2026").unwrap().todas.get(&k), Some(&m));
    // desfazer tira do arquivo
    assert_eq!(nov.marcar(&k, None), Ok(Some(m)));
    assert!(Marcas::ler(&p, "11/2026").unwrap().todas.is_empty());
    assert_eq!(Marcas::ler(&p, "10/2026").unwrap().todas.len(), 1);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn arquivo_estragado_nao_e_gravado_por_cima() {
    let p = pasta("estragado");
    let k: Chave = ("Tecmobil".into(), "efd_icms".into(), "saldo".into());
    let mut m = Marcas::ler(&p, "11/2026").unwrap();
    std::fs::write(p.join(ARQUIVO), "{ pela metade").unwrap();
    assert!(Marcas::ler(&p, "11/2026").is_err());
    let nova = Marca {
        situacao: Situacao::Corrigido,
        data: String::new(),
    };
    assert!(m.marcar(&k, Some(nova)).is_err());
    assert!(m.todas.is_empty());
    assert_eq!(
        std::fs::read_to_string(p.join(ARQUIVO)).unwrap(),
        "{ pela metade"
    );
    std::fs::remove_dir_all(p).unwrap();
}
