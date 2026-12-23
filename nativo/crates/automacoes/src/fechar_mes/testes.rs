use super::*;

fn alvo(automacao: &str, base: PathBuf, pasta_empresa: &str) -> Alvo {
    Alvo {
        empresa: "Tecmobil".into(),
        pasta_empresa: pasta_empresa.into(),
        automacao: automacao.into(),
        nome: automacao.into(),
        base,
    }
}

#[test]
fn nao_achei_vira_falta() {
    assert_eq!(
        falta_ou_erro("Pasta do mês não encontrada:\nC:\\x"),
        Nivel::Falta
    );
    assert_eq!(
        falta_ou_erro("Nenhum recibo da EFD-Contribuições em\nC:\\x"),
        Nivel::Falta
    );
    assert_eq!(
        falta_ou_erro("Nenhum balancete (PDF ou Excel) em C:\\x"),
        Nivel::Falta
    );
    assert_eq!(
        falta_ou_erro("Todos os valores do recibo estão zerados"),
        Nivel::Erro
    );
    assert_eq!(falta_ou_erro("Não consegui ler o PDF x.pdf"), Nivel::Erro);
}

#[test]
fn resultado_fica_com_o_pior_e_conta_os_outros() {
    let a = alvo("efd_icms", PathBuf::new(), "");
    let r = Resultado::de(
        a.clone(),
        vec![
            achado(Nivel::Aviso, "aviso 1"),
            achado(Nivel::Erro, "erro 1"),
            achado(Nivel::Erro, "erro\n2"),
        ],
        "ok".into(),
    );
    assert_eq!(r.nivel, Nivel::Erro);
    assert_eq!(r.resumo, "erro 1 (e mais 1)");
    assert_eq!(r.achados[1].texto, "erro 2");
    let ok = Resultado::de(a, Vec::new(), "3 lançamentos".into());
    assert_eq!(ok.nivel, Nivel::Ok);
    assert_eq!(ok.resumo, "3 lançamentos");
}

#[test]
fn competencia_invalida_e_erro() {
    let r = simular(&alvo("efd_icms", PathBuf::new(), ""), "13/2026x");
    assert_eq!(r.nivel, Nivel::Erro);
}

/// Todas as empresas do cadastro congelado (`gravado::repo()`) × todas as automações ligadas, e depois
/// com todas as automações do lote ligadas à força (as que o cadastro não liga dão erro de cadastro), com as
/// pastas das empresas (do Windows) inexistentes aqui: nenhuma pode parar, nenhuma pode dizer "tudo certo",
/// Estoque e Folha ficam fora.
#[test]
fn lote_inteiro_sem_arquivos_nao_para_nem_diz_tudo_certo() {
    if cfg!(windows) {
        // no PC do escritório as pastas das empresas existem: o teste é do container e do Actions no Linux
        return;
    }
    rodar_lote(&gravado::repo(), false);
    rodar_lote(&gravado::repo(), true);
}

fn rodar_lote(raiz: &std::path::Path, todas: bool) {
    let cfg = serde_json::json!({"automacoes": {}, "empresas": []});
    let cat = nucleo::central::catalogo(&cfg);
    let (mut empresas, erros) = nucleo::central::empresas_do_cadastro(raiz, &cat);
    assert!(erros.is_empty(), "{erros:?}");
    if todas {
        for e in &mut empresas {
            e.automacoes = ORDEM.iter().map(|x| x.to_string()).collect();
        }
    }
    let alvos = alvos(raiz, &empresas, &cat);
    assert!(alvos.len() >= 10, "{}", alvos.len());
    if todas {
        assert_eq!(alvos.len(), empresas.len() * ORDEM.len());
    }
    // ordem do fechamento dentro de cada empresa
    for par in alvos.windows(2) {
        if par[0].empresa == par[1].empresa {
            assert!(posicao(&par[0].automacao) <= posicao(&par[1].automacao));
        }
    }
    for a in &alvos {
        let r = simular(a, "11/2026");
        match a.automacao.as_str() {
            "estoque" | "folha" => assert_eq!(r.nivel, Nivel::Fora, "{a:?}"),
            _ => assert!(
                matches!(r.nivel, Nivel::Falta | Nivel::Erro),
                "{a:?} -> {:?} {}",
                r.nivel,
                r.resumo
            ),
        }
        assert!(!r.resumo.is_empty());
    }
    let t = texto_relatorio(
        "11/2026",
        &alvos
            .iter()
            .map(|a| simular(a, "11/2026"))
            .collect::<Vec<_>>(),
        true,
    );
    assert!(t.starts_with("Fechamento em lote · 11/2026\n"));
    assert!(!t.contains("[Fora do lote]"));
}

#[test]
fn pasta_da_folha_dentro_do_mes() {
    let tmp = std::env::temp_dir().join(format!("fechar_mes_folha_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let mes = tmp.join("2026").join("11-2026");
    std::fs::create_dir_all(mes.join("Fiscal")).unwrap();
    assert_eq!(pasta_da_folha(&tmp.display().to_string(), "11/2026"), None);
    std::fs::create_dir_all(mes.join("Pessoal").join("Folha de Pagamento")).unwrap();
    assert_eq!(
        pasta_da_folha(&tmp.display().to_string(), "11/2026"),
        Some(mes.join("Pessoal").join("Folha de Pagamento"))
    );
    std::fs::create_dir_all(mes.join("FOLHA")).unwrap();
    assert_eq!(
        pasta_da_folha(&tmp.display().to_string(), "11/2026"),
        Some(mes.join("FOLHA"))
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn contagem_e_resumo_da_empresa() {
    let a = alvo("efd_icms", PathBuf::new(), "");
    let rs = vec![
        Resultado::de(a.clone(), vec![achado(Nivel::Erro, "x")], String::new()),
        Resultado::de(a.clone(), vec![achado(Nivel::Falta, "y")], String::new()),
        Resultado::de(a.clone(), vec![], "ok".into()),
        Resultado::de(a.clone(), vec![], "ok".into()),
        Resultado::de(a, vec![achado(Nivel::Fora, "z")], String::new()),
    ];
    assert_eq!(contagem(&rs), [1, 1, 0, 2, 1]);
    let refs: Vec<&Resultado> = rs.iter().collect();
    assert_eq!(resumo_empresa(&refs), "1 erro · 1 falta arquivo · 2 certas");
}

#[test]
fn caminho_da_empresa_encurtado() {
    assert_eq!(
        encurtar(
            "Pasta do mês não encontrada: C:\\Clientes\\0335 - Tecmobil\\Contabil\\2026\\11-2026",
            "C:\\Clientes\\0335 - Tecmobil\\Contabil\\"
        ),
        "Pasta do mês não encontrada: (pasta da empresa)\\2026\\11-2026"
    );
    assert_eq!(encurtar("nada", ""), "nada");
}

/// Cartões no lote: a mesma leitura da tela, com a diferença do dia virando erro e nada gravado.
#[test]
fn cartoes_no_lote_apontam_a_diferenca_sem_gravar() {
    let raiz = std::env::temp_dir().join(format!("lote-cartoes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let geral = raiz.join("cadastro").join("geral");
    let emp = raiz.join("cadastro").join("empresas").join("mercado");
    let pasta = raiz.join("empresa");
    let mes = pasta.join("2026").join("08-2026");
    let base = raiz.join("Revisão").join("Cartões");
    for d in [&geral, &emp, &mes, &base] {
        std::fs::create_dir_all(d).unwrap();
    }
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../cadastro/geral");
    std::fs::copy(
        repo.join("conciliacao_cartoes.json"),
        geral.join("conciliacao_cartoes.json"),
    )
    .unwrap();
    std::fs::write(
        emp.join("empresa.json"),
        serde_json::json!({"id": "mercado", "nome": "Mercado Teste", "pasta": pasta.display().to_string(),
            "automacoes": ["conciliacao_cartoes"]})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        emp.join("bancos.json"),
        r#"[{"id": "b", "banco": "SICOOB", "conta": "11.111-1", "arquivo": "*.ofx"}]"#,
    )
    .unwrap();
    std::fs::write(
        mes.join("Recebido cartoes.csv"),
        "Data de pagamento;Bandeira;Valor bruto;Valor da taxa;Valor líquido\n\
         03/08/2026;Visa Crédito;100,00;2,00;98,00\n",
    )
    .unwrap();
    std::fs::write(
        mes.join("sicoob.ofx"),
        "<OFX><STMTTRN>\n<TRNTYPE>CREDIT\n<DTPOSTED>20260803\n<TRNAMT>90.00\n<FITID>1\n<MEMO>CR COMPRAS VISA\n</STMTTRN>\n\
         <LEDGERBAL><BALAMT>90.00<DTASOF>20260831</LEDGERBAL></OFX>\n",
    )
    .unwrap();
    let mut a = alvo(
        "conciliacao_cartoes",
        base.clone(),
        &pasta.display().to_string(),
    );
    a.empresa = "Mercado Teste".into();
    let r = simular(&a, "08/2026");
    assert_eq!(r.nivel, Nivel::Erro, "{:?}", r.achados);
    assert!(r.resumo.contains("Visa crédito 03/08"), "{}", r.resumo);
    assert!(
        !base.join(crate::conciliacao_cartoes::HISTORICO).exists(),
        "o lote não grava"
    );
    std::fs::remove_dir_all(raiz).unwrap();
}
