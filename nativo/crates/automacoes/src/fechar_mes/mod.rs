//! Fechar o mês em lote (frente 1 do plano, 06/12/2026): roda o "Simular" de todas as automações ligadas de todas
//! as empresas numa competência e junta o que cada uma achou, para a tela mostrar só os erros, as faltas e os
//! avisos. Cada automação usa a mesma regra da tela dela (os mesmos `apurar`, `revisar`, `analisar`...), com os
//! arquivos achados sozinhos na pasta do mês, como a tela faz quando ninguém escolhe arquivo.
//!
//! **Nada é gravado**: nem TXT, nem histórico, nem CSV, nem o `regras.json` da pasta da automação. Por isso o lote
//! não marca tarefa como feita no Mês; ele só diz o que falta e o que está errado antes de abrir cada automação.
//!
//! O que não entra (sai como [`Nivel::Fora`]): Estoque (precisa dos valores digitados) e Relatórios da Folha (robô
//! no Domínio).

pub mod rodada;
pub mod tela;

use crate::comum::{empresas_pedidas, mes_anterior};
use crate::{
    balancete, conciliacao, conciliacao_cartoes, conciliacao_fornecedores, conferencia_folha,
    conferencia_xml, efd_contribuicoes, efd_icms, importacao_extrato, revisao_fiscal, rj,
    servicos_tomados,
};
use nucleo::py::texto_ou_vazio;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Gravidade do que o lote achou, da pior para a melhor (a ordem da tela).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Nivel {
    /// a automação rodou e achou erro, ou não conseguiu ler um arquivo que estava lá
    Erro,
    /// falta arquivo na pasta do mês (recibo, PDF, razão, extrato, OFX...)
    Falta,
    /// rodou e tem o que conferir
    Aviso,
    /// rodou e está tudo certo
    Ok,
    /// não entra no lote (Estoque, Relatórios da Folha) ou não está ligada para a empresa
    Fora,
}

impl Nivel {
    pub fn texto(self) -> &'static str {
        match self {
            Nivel::Erro => "Erro",
            Nivel::Falta => "Falta arquivo",
            Nivel::Aviso => "Aviso",
            Nivel::Ok => "Tudo certo",
            Nivel::Fora => "Fora do lote",
        }
    }

    /// Precisa de alguém olhar (o filtro padrão da tela).
    pub fn atencao(self) -> bool {
        matches!(self, Nivel::Erro | Nivel::Falta | Nivel::Aviso)
    }
}

/// Uma coisa que a automação achou.
#[derive(Debug, Clone, PartialEq)]
pub struct Achado {
    pub nivel: Nivel,
    pub texto: String,
}

fn achado(nivel: Nivel, texto: impl Into<String>) -> Achado {
    Achado {
        nivel,
        texto: texto.into().replace('\n', " "),
    }
}

/// Uma automação de uma empresa para rodar: a Central monta a lista (empresas × automações ligadas).
#[derive(Debug, Clone, PartialEq)]
pub struct Alvo {
    /// nome da empresa na Central (o mesmo que "Abrir" passa para a tela)
    pub empresa: String,
    /// pasta da empresa no cadastro (onde ficam AAAA/MM-AAAA)
    pub pasta_empresa: String,
    /// id no catálogo ("efd_icms")
    pub automacao: String,
    /// nome para mostrar ("EFD ICMS")
    pub nome: String,
    /// pasta da automação (o `base` que a tela recebe)
    pub base: PathBuf,
}

/// O resultado de um alvo.
#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    pub alvo: Alvo,
    /// o pior nível dos achados
    pub nivel: Nivel,
    /// uma linha: o que mais importa (o primeiro achado do pior nível, ou o resumo)
    pub resumo: String,
    pub achados: Vec<Achado>,
}

impl Resultado {
    fn de(alvo: Alvo, mut achados: Vec<Achado>, resumo_ok: String) -> Self {
        if achados.is_empty() {
            achados.push(achado(Nivel::Ok, resumo_ok));
        }
        achados.sort_by_key(|a| a.nivel);
        let nivel = achados[0].nivel;
        let n = achados.iter().filter(|a| a.nivel == nivel).count();
        let resumo = if n > 1 {
            format!("{} (e mais {})", achados[0].texto, n - 1)
        } else {
            achados[0].texto.clone()
        };
        Self {
            alvo,
            nivel,
            resumo,
            achados,
        }
    }
}

/// Os alvos do lote: cada automação do catálogo ligada em cada empresa, na ordem das empresas e, dentro de cada
/// uma, na ordem do fechamento ([`ORDEM`]).
pub fn alvos(
    raiz: &Path,
    empresas: &[nucleo::central::Empresa],
    cat: &serde_json::Map<String, Value>,
) -> Vec<Alvo> {
    let mut saida = Vec::new();
    for e in empresas {
        let mut ids: Vec<&String> = e
            .automacoes
            .iter()
            .filter(|a| cat.contains_key(*a))
            .collect();
        ids.sort_by_key(|a| posicao(a));
        ids.dedup();
        for id in ids {
            let aut = &cat[id];
            saida.push(Alvo {
                empresa: e.nome.clone(),
                pasta_empresa: e.pasta.clone(),
                automacao: id.clone(),
                nome: aut
                    .get("nome")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_string(),
                base: nucleo::central::pasta_da(raiz, aut),
            });
        }
    }
    saida
}

/// As automações que o lote sabe rodar, na ordem do fechamento (fiscal, contábil, revisões).
pub const ORDEM: [&str; 14] = [
    "efd_contribuicoes",
    "efd_icms",
    "importacao_extrato",
    "rj",
    "estoque",
    "folha",
    "conciliacao_bancaria",
    "conciliacao_fornecedores",
    "conciliacao_cartoes",
    "conferencia_folha",
    "servicos_tomados",
    "conferencia_xml",
    "revisao_fiscal",
    "revisao_balancete",
];

/// Posição da automação na ordem do lote (desconhecida vai para o fim).
pub fn posicao(automacao: &str) -> usize {
    ORDEM
        .iter()
        .position(|a| *a == automacao)
        .unwrap_or(ORDEM.len())
}

/// Erro de "não achei": vira [`Nivel::Falta`]; o resto é [`Nivel::Erro`].
pub fn falta_ou_erro(texto: &str) -> Nivel {
    let t = crate::comum::sem_acento(texto);
    if [
        "NAO ENCONTRAD",
        "NENHUM RECIBO",
        "NENHUM PDF",
        "NENHUM BALANCETE",
        "NAO ACHEI",
        "NENHUM ARQUIVO",
        "SEM PDF",
        "FALTA",
    ]
    .iter()
    .any(|x| t.contains(x))
    {
        Nivel::Falta
    } else {
        Nivel::Erro
    }
}

/// Roda um alvo. Nunca para no meio: erro de leitura ou de cadastro vira achado.
pub fn simular(alvo: &Alvo, comp: &str) -> Resultado {
    let alvo = alvo.clone();
    if !crate::comum::comp_valida(comp) {
        return Resultado::de(
            alvo,
            vec![achado(Nivel::Erro, "Competência inválida (use MM/AAAA).")],
            String::new(),
        );
    }
    let feito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rodar(&alvo, comp)));
    let (achados, ok) = feito.unwrap_or_else(|e| {
        let msg = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        (
            vec![achado(
                Nivel::Erro,
                format!("A automação parou com um erro inesperado. {msg}"),
            )],
            String::new(),
        )
    });
    let achados = achados
        .into_iter()
        .map(|a| Achado {
            texto: encurtar(&a.texto, &alvo.pasta_empresa),
            ..a
        })
        .collect();
    Resultado::de(alvo, achados, ok)
}

/// O caminho da pasta da empresa (longo, igual em toda linha) vira "(pasta da empresa)".
pub fn encurtar(texto: &str, pasta_empresa: &str) -> String {
    let p = pasta_empresa.trim_end_matches(['\\', '/']);
    if p.len() < 4 {
        return texto.to_string();
    }
    texto.replace(p, "(pasta da empresa)")
}

type Saida = (Vec<Achado>, String);

fn rodar(alvo: &Alvo, comp: &str) -> Saida {
    match alvo.automacao.as_str() {
        "efd_contribuicoes" => efd_contribuicoes(alvo, comp),
        "efd_icms" => efd_icms(alvo, comp),
        "rj" => rj(alvo, comp),
        "importacao_extrato" => importacao(alvo, comp),
        "conciliacao_bancaria" => conciliacao(alvo, comp),
        "conciliacao_fornecedores" => fornecedores(alvo, comp),
        "conciliacao_cartoes" => cartoes(alvo, comp),
        "conferencia_folha" => conferencia_folha(alvo, comp),
        "servicos_tomados" => servicos(alvo, comp),
        "conferencia_xml" => xml_escrituracao(alvo, comp),
        "revisao_fiscal" => revisao_fiscal(alvo, comp),
        "revisao_balancete" => revisao_balancete(alvo, comp),
        "estoque" => (
            vec![achado(
                Nivel::Fora,
                "Precisa dos valores do inventário digitados: rode na tela do Estoque.",
            )],
            String::new(),
        ),
        "folha" => (
            vec![achado(
                Nivel::Fora,
                "Robô no Domínio: não roda no lote (use Simular na tela).",
            )],
            String::new(),
        ),
        _ => (
            vec![achado(
                Nivel::Fora,
                "Esta automação ainda não entra no lote.",
            )],
            String::new(),
        ),
    }
}

/// As opções do cadastro da automação que são desta empresa (Tecmobil tem duas no Estoque, por exemplo).
fn opcoes_da_empresa(
    opcoes: Vec<Value>,
    aviso: Option<String>,
    empresa: &str,
) -> Result<Vec<Value>, String> {
    if let Some(a) = aviso {
        if opcoes.is_empty() {
            return Err(a);
        }
    }
    let nomes: Vec<String> = opcoes
        .iter()
        .map(|e| texto_ou_vazio(e.get("nome")))
        .collect();
    let idx = empresas_pedidas(&nomes, empresa);
    if idx.is_empty() {
        return Err(format!(
            "A empresa \"{empresa}\" não está cadastrada nesta automação."
        ));
    }
    Ok(idx.into_iter().map(|i| opcoes[i].clone()).collect())
}

/// Prefixo com o nome da opção quando a empresa tem mais de uma.
fn com_nome(varias: bool, emp: &Value, texto: &str) -> String {
    if varias {
        format!("{}: {texto}", texto_ou_vazio(emp.get("nome")))
    } else {
        texto.to_string()
    }
}

fn erro_cadastro(e: String) -> Saida {
    (
        vec![achado(Nivel::Erro, format!("Cadastro: {e}"))],
        String::new(),
    )
}

// ---------------------------------------------------------------- fiscal

fn efd_contribuicoes(alvo: &Alvo, comp: &str) -> Saida {
    let (opcoes, aviso) = efd_contribuicoes::empresas_do_cadastro(&alvo.base);
    let opcoes = match opcoes_da_empresa(opcoes, aviso, &alvo.empresa) {
        Ok(o) => o,
        Err(e) => return erro_cadastro(e),
    };
    let varias = opcoes.len() > 1;
    let (mut achados, mut oks) = (Vec::new(), Vec::new());
    for emp in &opcoes {
        match efd_contribuicoes::apurar(emp, comp, &efd_contribuicoes::ler_recibo) {
            Ok(r) => {
                for a in &r.avisos {
                    achados.push(achado(Nivel::Aviso, com_nome(varias, emp, a)));
                }
                oks.push(com_nome(
                    varias,
                    emp,
                    &format!(
                        "recibo {} ({} lançamento(s) no TXT)",
                        crate::caminho::nome(&r.arquivo),
                        r.linhas.len()
                    ),
                ));
            }
            Err(e) => achados.push(achado(falta_ou_erro(&e.0), com_nome(varias, emp, &e.0))),
        }
    }
    (achados, oks.join("; "))
}

fn efd_icms(alvo: &Alvo, comp: &str) -> Saida {
    let (opcoes, aviso) = efd_icms::empresas_do_cadastro(&alvo.base);
    let opcoes = match opcoes_da_empresa(opcoes, aviso, &alvo.empresa) {
        Ok(o) => o,
        Err(e) => return erro_cadastro(e),
    };
    let varias = opcoes.len() > 1;
    let (mut achados, mut oks) = (Vec::new(), Vec::new());
    for emp in &opcoes {
        match efd_icms::apurar(emp, comp, &efd_icms::texto_pdf) {
            Ok(r) => {
                for a in &r.avisos {
                    achados.push(achado(Nivel::Aviso, com_nome(varias, emp, a)));
                }
                oks.push(com_nome(
                    varias,
                    emp,
                    &format!(
                        "{} estabelecimento(s), {} lançamento(s) no TXT",
                        r.estabelecimentos.len(),
                        r.linhas.len()
                    ),
                ));
            }
            Err(e) => achados.push(achado(falta_ou_erro(&e.0), com_nome(varias, emp, &e.0))),
        }
    }
    (achados, oks.join("; "))
}

// ---------------------------------------------------------------- contábil

fn rj(alvo: &Alvo, comp: &str) -> Saida {
    let empresas = crate::caminho::juntar(&alvo.base.display().to_string(), &["empresas"]);
    let (opcoes, aviso) = rj::empresas_do_cadastro(&alvo.base, &empresas);
    let opcoes = match opcoes_da_empresa(opcoes, aviso, &alvo.empresa) {
        Ok(o) => o,
        Err(e) => return erro_cadastro(e),
    };
    let varias = opcoes.len() > 1;
    let (mut achados, mut oks) = (Vec::new(), Vec::new());
    for emp in &opcoes {
        match rj::apurar(emp, comp, &empresas) {
            Ok(r) => oks.push(com_nome(
                varias,
                emp,
                &format!(
                    "{} credor(es), pagamentos {}",
                    r.credores,
                    crate::comum::moeda(r.tot_pgto)
                ),
            )),
            Err(e) => achados.push(achado(falta_ou_erro(&e.0), com_nome(varias, emp, &e.0))),
        }
    }
    (achados, oks.join("; "))
}

fn importacao(alvo: &Alvo, comp: &str) -> Saida {
    use importacao_extrato as ie;
    let cfg = match ie::empresa_do_cadastro(&alvo.base, &alvo.empresa) {
        Ok(c) => c,
        Err(e) => return erro_cadastro(e),
    };
    if cfg.bancos.is_empty() {
        return (
            vec![achado(
                Nivel::Erro,
                "A empresa não tem bancos no cadastro (bancos.json).",
            )],
            String::new(),
        );
    }
    let hist = crate::comum::carregar_historico(&alvo.base.join(ie::HISTORICO))
        .unwrap_or_else(|_| serde_json::json!({}));
    let (mut achados, mut oks) = (Vec::new(), Vec::new());
    for banco in &cfg.bancos {
        let nome = &banco.banco;
        let achou = ie::achar_arquivos(&cfg, banco, comp);
        for a in &achou.avisos {
            achados.push(achado(falta_ou_erro(a), format!("{nome}: {a}")));
        }
        let imp = if ie::so_extrato(banco) {
            ie::Importado::default()
        } else {
            let Some(sistema) = &achou.sistema else {
                achados.push(achado(
                    Nivel::Falta,
                    if banco.vendas.is_some() {
                        format!(
                            "{nome}: planilha de vendas da operadora não encontrada em {}",
                            ie::pasta_extratos(&cfg, comp)
                        )
                    } else if banco.profrotas {
                        format!(
                            "{nome}: planilhas do ProFrotas não encontradas em {}",
                            ie::pasta_planilhas(&cfg, banco, comp)
                        )
                    } else {
                        format!(
                            "{nome}: Lançamentos BANCOS não encontrado em {}",
                            ie::pasta_sistema(&cfg, comp)
                        )
                    },
                ));
                continue;
            };
            let imp = match ie::importar_arquivo(&cfg, sistema, Some(banco)) {
                Ok(i) => i,
                Err(e) => {
                    achados.push(achado(Nivel::Erro, format!("{nome}: {}", e.0)));
                    continue;
                }
            };
            imp
        };
        if banco.profrotas {
            // o ciclo que falta deixa o mês incompleto
            for a in imp.avisos.iter().filter(|a| a.starts_with("Falta ")) {
                achados.push(achado(Nivel::Falta, format!("{nome}: {a}")));
            }
        }
        if imp.repetidos > 0 {
            achados.push(achado(
                Nivel::Aviso,
                format!(
                    "{nome}: {} número(s) de lançamento interno repetido(s)",
                    imp.repetidos
                ),
            ));
        }
        let ofx = match &achou.ofx {
            None if banco.sem_extrato => None,
            None => {
                achados.push(achado(
                    Nivel::Falta,
                    format!(
                        "{nome}: {} não encontrado",
                        if banco.stone {
                            "extrato da Stone"
                        } else {
                            "OFX"
                        }
                    ),
                ));
                None
            }
            Some(p) => match ie::ler_extrato_arquivo(p) {
                Ok(o)
                    if !banco.conta_ofx.is_empty()
                        && !ie::mesma_conta(&o.conta, &banco.conta_ofx) =>
                {
                    achados.push(achado(
                        Nivel::Erro,
                        format!(
                            "{nome}: a conta do OFX é {} e a do cadastro é {} (OFX não usado)",
                            o.conta, banco.conta_ofx
                        ),
                    ));
                    None
                }
                Ok(o) => Some(o),
                Err(e) => {
                    achados.push(achado(Nivel::Erro, format!("{nome}: {}", e.0)));
                    None
                }
            },
        };
        let nao_lancar = ie::decisoes(&hist, &cfg.empresa, comp, &banco.id);
        let r = ie::processar(&cfg, banco, &imp, ofx.as_ref(), &nao_lancar, comp);
        let (ok, _, pend, vpend) = r.contagem();
        if pend > 0 {
            achados.push(achado(
                Nivel::Aviso,
                format!(
                    "{nome}: {pend} lançamento(s) pendente(s) ({})",
                    ie::dinheiro(vpend)
                ),
            ));
        }
        if ofx.is_some() && r.dias_com_diferenca() > 0 {
            achados.push(achado(
                Nivel::Aviso,
                format!(
                    "{nome}: {} dia(s) com diferença entre o sistema e o OFX",
                    r.dias_com_diferenca()
                ),
            ));
        }
        oks.push(format!("{nome}: {ok} prontos"));
    }
    (achados, oks.join("; "))
}

// ---------------------------------------------------------------- revisões

fn conciliacao(alvo: &Alvo, comp: &str) -> Saida {
    use conciliacao::lote::{conciliar_mes, ConciliadoMes};
    let cfg = match conciliacao::config_da_empresa(&alvo.base, &alvo.empresa) {
        Ok(Some(c)) => c,
        Ok(None) => {
            return erro_cadastro("a empresa não tem a Conciliação Bancária no cadastro".into())
        }
        Err(e) => return erro_cadastro(e),
    };
    if cfg["bancos"].as_array().is_none_or(|b| b.is_empty()) {
        return (
            vec![achado(
                Nivel::Erro,
                "A empresa não tem bancos no cadastro (bancos.json).",
            )],
            String::new(),
        );
    }
    let ConciliadoMes { bancos, notas, .. } = conciliar_mes(&cfg, comp, "");
    let mut achados = Vec::new();
    for n in notas.iter().filter(|n| !n.starts_with("Razão: ")) {
        let nivel = if n.contains("Nenhum razão") || falta_ou_erro(n) == Nivel::Falta {
            Nivel::Falta
        } else {
            Nivel::Aviso
        };
        achados.push(achado(nivel, n.clone()));
    }
    let mut batendo = 0;
    for b in &bancos {
        let nome = if b.nome.is_empty() { &b.conta } else { &b.nome };
        match b.cor() {
            conciliacao::Cor::Ok => batendo += 1,
            conciliacao::Cor::Erro => {
                achados.push(achado(Nivel::Erro, format!("{nome}: {}", b.situacao())))
            }
            _ => {
                let nivel = if b.falta.is_some() {
                    falta_ou_erro(&b.situacao()).max(Nivel::Falta)
                } else {
                    Nivel::Aviso
                };
                achados.push(achado(nivel, format!("{nome}: {}", b.situacao())));
            }
        }
    }
    (
        achados,
        format!("{batendo} de {} conta(s) batendo", bancos.len()),
    )
}

fn fornecedores(alvo: &Alvo, comp: &str) -> Saida {
    use conciliacao_fornecedores as cf;
    let cfg = match cf::empresa_do_cadastro(&alvo.base, &alvo.empresa) {
        Ok(c) => c,
        Err(e) => return erro_cadastro(e),
    };
    let Some(arq) = cf::achar_razao(&cfg, comp) else {
        return (
            vec![achado(
                Nivel::Falta,
                format!(
                    "Razão de fornecedores não encontrado em {} ({})",
                    cf::pasta_do_mes(&cfg, comp),
                    cfg.arquivo.join(", ")
                ),
            )],
            String::new(),
        );
    };
    let razao = match conciliacao::ler_razao(&arq) {
        Ok(r) => r,
        Err(e) => {
            return (
                vec![achado(
                    Nivel::Erro,
                    format!("{}: {e}", crate::caminho::nome(&arq)),
                )],
                String::new(),
            )
        }
    };
    match cf::analisar(&razao, &cfg, comp) {
        Ok(res) => {
            let mut achados: Vec<Achado> = res
                .avisos
                .iter()
                .map(|a| achado(Nivel::Aviso, a.clone()))
                .collect();
            for a in &res.apontamentos {
                let nivel = match a.nivel {
                    cf::Nivel::Erro => Nivel::Erro,
                    cf::Nivel::Atencao => Nivel::Aviso,
                    cf::Nivel::Info => continue,
                };
                achados.push(achado(nivel, format!("{}: {}", a.fornecedor, a.texto)));
            }
            (achados, cf::resumo(&res))
        }
        Err(e) => (vec![achado(Nivel::Erro, e)], String::new()),
    }
}

/// A pasta da folha dentro da pasta do mês: a primeira subpasta com "folha" no nome (até 3 níveis).
pub fn pasta_da_folha(pasta_empresa: &str, comp: &str) -> Option<PathBuf> {
    let mes = PathBuf::from(revisao_fiscal::pasta_mes(pasta_empresa, comp));
    fn procurar(p: &Path, nivel: usize) -> Option<PathBuf> {
        let mut filhas: Vec<PathBuf> = std::fs::read_dir(p)
            .ok()?
            .flatten()
            .map(|d| d.path())
            .filter(|d| d.is_dir())
            .collect();
        filhas.sort();
        for f in &filhas {
            let nome = f
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if conferencia_folha::norm(&nome).contains("folha") {
                return Some(f.clone());
            }
        }
        if nivel < 3 {
            for f in &filhas {
                if let Some(a) = procurar(f, nivel + 1) {
                    return Some(a);
                }
            }
        }
        None
    }
    procurar(&mes, 1)
}

fn conferencia_folha(alvo: &Alvo, comp: &str) -> Saida {
    use conferencia_folha as cf;
    let regras = match cf::regras_da_empresa(&alvo.base, &alvo.empresa) {
        Ok(Some((r, _))) => r,
        Ok(None) => cf::padrao(),
        Err(e) => return erro_cadastro(e),
    };
    let Some(pasta) = pasta_da_folha(&alvo.pasta_empresa, comp) else {
        return (
            vec![achado(
                Nivel::Falta,
                format!(
                    "Pasta da folha (com \"folha\" no nome) não encontrada em {}",
                    revisao_fiscal::pasta_mes(&alvo.pasta_empresa, comp)
                ),
            )],
            String::new(),
        );
    };
    let mut todos = Vec::new();
    crate::comum::arquivos(&pasta, "", &mut todos);
    let mut ps: Vec<String> = todos
        .into_iter()
        .map(|(c, _)| c)
        .filter(|c| c.to_lowercase().ends_with(".pdf"))
        .collect();
    ps.sort();
    let (bal, rels, _) = cf::classificar(&ps, &regras, false);
    let Some(arq_bal) = bal else {
        return (
            vec![achado(
                Nivel::Falta,
                format!(
                    "Balancete da folha (PDF com \"balancete\" no nome) não encontrado em {}",
                    pasta.display()
                ),
            )],
            String::new(),
        );
    };
    let bal = match cf::ler_balancete(&arq_bal) {
        Ok(b) if !b.contas.is_empty() => b,
        Ok(_) => {
            return (
                vec![achado(
                    Nivel::Erro,
                    "Nenhuma conta reconhecida no balancete da folha.",
                )],
                String::new(),
            )
        }
        Err(e) => return (vec![achado(Nivel::Erro, e)], String::new()),
    };
    let mut achados = Vec::new();
    if rels.is_empty() {
        achados.push(achado(
            Nivel::Falta,
            format!(
                "Nenhum relatório da folha reconhecido em {}",
                pasta.display()
            ),
        ));
    }
    let mut textos: Vec<(String, Vec<String>)> = Vec::new();
    for (tipo, p) in rels {
        match cf::ler_pdf(&p) {
            Ok(t) => match textos.iter_mut().find(|(x, _)| *x == tipo) {
                Some((_, v)) => v.push(t),
                None => textos.push((tipo, vec![t])),
            },
            Err(e) => achados.push(achado(
                Nivel::Erro,
                format!("{}: {e}", crate::caminho::nome(&p)),
            )),
        }
    }
    if let Some(a) = cf::aviso_competencias(&bal.texto, &textos) {
        achados.push(achado(Nivel::Aviso, a));
    }
    let comp_bal = cf::competencia(&bal.texto);
    let vals = cf::valores(&regras, &textos, comp_bal.as_deref());
    let res = cf::conferir(&bal.contas, &regras, &vals);
    let mut sem_dados = Vec::new();
    for l in &res {
        match cf::tag_status(&l.status) {
            "erro" => achados.push(achado(
                Nivel::Erro,
                format!("{}: divergente em {}", l.conta, balancete::brl(l.diferenca)),
            )),
            "aviso" => sem_dados.push(l.conta.clone()),
            _ => {}
        }
    }
    if !sem_dados.is_empty() {
        achados.push(achado(
            Nivel::Aviso,
            format!(
                "{} conta(s) sem dados: {}",
                sem_dados.len(),
                sem_dados.join(", ")
            ),
        ));
    }
    (achados, cf::resumo(&res).1)
}

fn servicos(alvo: &Alvo, comp: &str) -> Saida {
    use servicos_tomados as st;
    let cfg = match st::config_da_empresa(&alvo.base, &alvo.empresa) {
        Ok(Some(c)) => c,
        Ok(None) => {
            return erro_cadastro("a empresa não tem os Serviços Tomados no cadastro".into())
        }
        Err(e) => return erro_cadastro(e),
    };
    let pasta_empresa = cfg
        .get("pasta")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .unwrap_or(&alvo.pasta_empresa)
        .to_string();
    let (notas, rel) = st::pastas_do_mes(&pasta_empresa, &cfg, comp).unwrap_or((None, None));
    let Some(notas) = notas.filter(|p| p.is_dir()) else {
        return (
            vec![achado(
                Nivel::Falta,
                format!(
                    "Pasta das notas de serviço do mês não encontrada (pasta da empresa: {pasta_empresa})"
                ),
            )],
            String::new(),
        );
    };
    let regras = match st::modelos::carregar(&alvo.base) {
        Ok(r) => r,
        Err(e) => return erro_cadastro(e),
    };
    let tomador = cfg
        .pointer("/cnpjs/0")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut itens = st::ler_pasta(&notas, &tomador, &|_| {}, &regras, &st::ler_pdf);
    let mut achados = Vec::new();
    let sobras = match rel.filter(|r| r.is_file()) {
        Some(r) => match st::ler_relacao_pdf(&r, &regras, &st::ler_pdf_relacao) {
            Ok(mut relacao) => {
                if relacao.is_empty() {
                    achados.push(achado(
                        Nivel::Erro,
                        "Nenhuma nota reconhecida na relação do Domínio.",
                    ));
                }
                let tol = cfg
                    .get("tolerancia")
                    .and_then(Value::as_f64)
                    .unwrap_or(st::TOL);
                st::conferir(&mut itens, &mut relacao, tol, cfg.get("apelidos"))
            }
            Err(e) => {
                achados.push(achado(Nivel::Erro, format!("Relação do Domínio: {e}")));
                st::sem_relacao(&mut itens)
            }
        },
        None => {
            achados.push(achado(
                Nivel::Falta,
                "Relação do Domínio (Acompanhamento de Entradas) do mês não encontrada: só li as notas.",
            ));
            st::sem_relacao(&mut itens)
        }
    };
    let mut por: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for it in &itens {
        if let Some(s) = it.situacao {
            por.entry(s).or_default().push(it.nome());
        }
    }
    for (sit, nivel) in [
        (st::DIVERGENTE, Nivel::Erro),
        (st::NAO_LANCADA, Nivel::Erro),
        (st::DUPLICADA, Nivel::Aviso),
    ] {
        if let Some(ns) = por.get(sit) {
            achados.push(achado(
                nivel,
                format!(
                    "{} nota(s) {}: {}",
                    ns.len(),
                    sit.to_lowercase(),
                    ns.join(", ")
                ),
            ));
        }
    }
    if !sobras.is_empty() {
        achados.push(achado(
            Nivel::Aviso,
            format!(
                "{} nota(s) na relação do Domínio sem arquivo na pasta",
                sobras.len()
            ),
        ));
    }
    (achados, st::texto_resumo(&itens, &sobras))
}

fn sev(s: &str) -> Option<Nivel> {
    match s {
        "ERRO" => Some(Nivel::Erro),
        "ATENÇÃO" => Some(Nivel::Aviso),
        _ => None,
    }
}

fn apontamentos(aps: &[balancete::Apontamento]) -> Vec<Achado> {
    aps.iter()
        .filter_map(|a| {
            sev(a.sev).map(|n| {
                let conta = if a.conta.is_empty() {
                    a.grupo.clone()
                } else {
                    a.conta.clone()
                };
                achado(n, format!("{conta}: {}", a.problema))
            })
        })
        .collect()
}

fn cartoes(alvo: &Alvo, comp: &str) -> Saida {
    let cfg = match conciliacao_cartoes::empresa_do_cadastro(&alvo.base, &alvo.empresa) {
        Ok(c) => c,
        Err(e) => return erro_cadastro(e),
    };
    // a mesma leitura da tela (relatórios achados na pasta do mês, extratos dos bancos, razão); não grava nada
    let l = conciliacao_cartoes::ler_mes(&cfg, comp, &[]);
    if l.relatorios.is_empty() {
        return (
            vec![achado(
                Nivel::Falta,
                format!(
                    "Relatório de vendas em cartão não encontrado em {} ({})",
                    conciliacao_cartoes::pasta_do_mes(&cfg, comp),
                    cfg.arquivo.join(", ")
                ),
            )],
            String::new(),
        );
    }
    let res = match l.resultado {
        Ok(r) => r,
        Err(e) => return (vec![achado(falta_ou_erro(&e), e)], String::new()),
    };
    let mut achados = Vec::new();
    for av in &res.avisos {
        let t = crate::comum::sem_acento(av);
        let nivel =
            if t.contains("EXTRATO") && (t.contains("NENHUM") || t.contains("NAO ENCONTRAD")) {
                Nivel::Falta
            } else {
                Nivel::Aviso
            };
        achados.push(achado(nivel, av.clone()));
    }
    for a in &res.apontamentos {
        let nivel = match a.nivel {
            conciliacao_cartoes::Nivel::Erro => Nivel::Erro,
            conciliacao_cartoes::Nivel::Atencao => Nivel::Aviso,
            conciliacao_cartoes::Nivel::Info => continue,
        };
        let quando = a
            .data
            .map_or(String::new(), |d| format!(" {}", d.format("%d/%m")));
        achados.push(achado(
            nivel,
            format!("{}{quando} ({}): {}", a.onde, a.tipo, a.texto),
        ));
    }
    if res.dias.is_empty() && res.contas.is_empty() {
        achados.push(achado(
            Nivel::Aviso,
            "Nenhuma venda de cartão conferida (bandeiras fora dos grupos ou banco sem extrato).",
        ));
    }
    (achados, conciliacao_cartoes::resumo(&res))
}

fn xml_escrituracao(alvo: &Alvo, comp: &str) -> Saida {
    let cfg = match conferencia_xml::empresa_do_cadastro(&alvo.base, &alvo.empresa) {
        Ok(c) => c,
        Err(e) => return erro_cadastro(e),
    };
    let relatorios = conferencia_xml::achar_relatorios(&cfg, comp);
    let mut achados = Vec::new();
    if relatorios.is_empty() {
        achados.push(achado(
            Nivel::Falta,
            format!(
                "Relatório de notas do Domínio não encontrado em {} ({})",
                conferencia_xml::pasta_do_mes(&cfg, comp),
                cfg.relatorio.join(", ")
            ),
        ));
    }
    let pedido = conferencia_xml::Pedido {
        pasta_xml: conferencia_xml::pasta_do_mes(&cfg, comp),
        cfg,
        comp: comp.to_string(),
        relatorios,
    };
    let lido = conferencia_xml::rodar(&pedido);
    for (arq, como, _) in &lido.leitura_relatorios {
        if let Some(e) = como.strip_prefix("ERRO: ") {
            achados.push(achado(
                Nivel::Erro,
                format!("{}: {e}", crate::caminho::nome(arq)),
            ));
        }
    }
    let res = match lido.res {
        Ok(r) => r,
        Err(e) => {
            achados.push(achado(falta_ou_erro(&e), e));
            return (achados, String::new());
        }
    };
    if lido.arquivos_xml == 0 {
        achados.push(achado(
            Nivel::Falta,
            format!("Nenhum XML de NF-e ou NFC-e em {}", lido.pasta_xml),
        ));
    }
    for a in &res.apontamentos {
        let nivel = match a.nivel {
            conferencia_xml::Nivel::Erro => Nivel::Erro,
            conferencia_xml::Nivel::Atencao => Nivel::Aviso,
        };
        achados.push(achado(nivel, format!("{}: {}", a.tipo.texto(), a.texto)));
    }
    for av in &res.avisos {
        achados.push(achado(Nivel::Aviso, av.clone()));
    }
    if achados.is_empty() && !conferencia_xml::conferiu(&res) {
        // sem um dos lados nunca é "tudo certo"
        achados.push(achado(Nivel::Falta, conferencia_xml::resumo(&res)));
    }
    (achados, conferencia_xml::resumo(&res))
}

fn revisao_fiscal(alvo: &Alvo, comp: &str) -> Saida {
    let (cad, emp) = match revisao_fiscal::empresa_do_cadastro(&alvo.base, &alvo.empresa) {
        Ok(x) => x,
        Err(e) => return erro_cadastro(e),
    };
    match revisao_fiscal::revisar(
        &cad,
        &emp,
        comp,
        None,
        &revisao_fiscal::Leitores::de_verdade(),
    ) {
        Ok(r) => (
            apontamentos(&r.apontamentos),
            balancete::resumo(&r.apontamentos),
        ),
        Err(e) => (vec![achado(falta_ou_erro(&e.0), e.0)], String::new()),
    }
}

fn revisao_balancete(alvo: &Alvo, comp: &str) -> Saida {
    let regras = match balancete::regras_da_empresa(&alvo.base, &alvo.empresa) {
        Ok(Some((r, _))) => balancete::regras_com_padrao(&r),
        // sem cadastro a tela usa o regras.json (e cria se faltar); o lote não grava: usa o padrão
        Ok(None) => balancete::padrao(),
        Err(e) => return erro_cadastro(e),
    };
    let nomes = vec!["BALANCETE".to_string()];
    let (arq, aviso_varios) =
        match revisao_fiscal::localizar_balancete(&alvo.pasta_empresa, comp, &nomes) {
            Ok(x) => x,
            Err(e) => return (vec![achado(Nivel::Falta, e.0)], String::new()),
        };
    let bal = match balancete::ler_balancete(&arq) {
        Ok(b) if !b.contas.is_empty() => b,
        Ok(_) => {
            return (
                vec![achado(
                    Nivel::Erro,
                    format!(
                        "Nenhuma conta reconhecida no balancete {}",
                        crate::caminho::nome(&arq)
                    ),
                )],
                String::new(),
            )
        }
        Err(e) => return (vec![achado(Nivel::Erro, e)], String::new()),
    };
    let mut achados = Vec::new();
    if let Some(a) = aviso_varios {
        achados.push(achado(Nivel::Aviso, a));
    }
    if let Some(a) = balancete::aviso_competencia(&arq, &bal) {
        achados.push(achado(Nivel::Aviso, a));
    }
    let anterior =
        revisao_fiscal::localizar_balancete(&alvo.pasta_empresa, &mes_anterior(comp), &nomes)
            .ok()
            .and_then(|(p, _)| balancete::ler_balancete(&p).ok())
            .filter(|b| !b.contas.is_empty());
    let extratos = extratos_guardados(alvo, comp, &bal, &regras);
    let aps = balancete::revisar(&bal, &regras, anterior.as_ref(), &extratos);
    achados.extend(apontamentos(&aps));
    (achados, balancete::resumo(&aps))
}

/// Os saldos do extrato que a Conciliação em lote guardou para a empresa no mês (a aba Bancos da tela).
fn extratos_guardados(
    alvo: &Alvo,
    comp: &str,
    bal: &balancete::Balancete,
    regras: &Value,
) -> BTreeMap<String, f64> {
    use conciliacao::lote;
    let Some(arq) = lote::historico_da_raiz(&alvo.base) else {
        return BTreeMap::new();
    };
    let Ok(hist) = crate::comum::carregar_historico(&arq) else {
        return BTreeMap::new();
    };
    let (saldos, _) = lote::saldos_guardados(&hist, &alvo.empresa, comp);
    if saldos.is_empty() {
        return BTreeMap::new();
    }
    let contas = balancete::contas_banco(bal, regras);
    lote::extratos_no_balancete(&contas, &saldos).0
}

// ---------------------------------------------------------------- juntando

/// Contagem por nível: (erros, faltas, avisos, ok, fora).
pub fn contagem(rs: &[Resultado]) -> [usize; 5] {
    let mut c = [0; 5];
    for r in rs {
        c[r.nivel as usize] += 1;
    }
    c
}

/// Linha do resumo de uma empresa: "2 erros · 1 falta · 5 certas".
pub fn resumo_empresa(rs: &[&Resultado]) -> String {
    let n = |nv: Nivel| rs.iter().filter(|r| r.nivel == nv).count();
    let mut partes = Vec::new();
    for (nv, um, varios) in [
        (Nivel::Erro, "erro", "erros"),
        (Nivel::Falta, "falta arquivo", "faltam arquivos"),
        (Nivel::Aviso, "aviso", "avisos"),
        (Nivel::Ok, "certa", "certas"),
    ] {
        match n(nv) {
            0 => {}
            1 => partes.push(format!("1 {um}")),
            k => partes.push(format!("{k} {varios}")),
        }
    }
    if partes.is_empty() {
        "nada para rodar".into()
    } else {
        partes.join(" · ")
    }
}

/// Texto para copiar (ou mandar para alguém): só o que precisa de atenção, por empresa.
pub fn texto_relatorio(comp: &str, rs: &[Resultado], so_atencao: bool) -> String {
    let mut t = format!("Fechamento em lote · {comp}\n");
    let mut empresas: Vec<&str> = Vec::new();
    for r in rs {
        if !empresas.contains(&r.alvo.empresa.as_str()) {
            empresas.push(&r.alvo.empresa);
        }
    }
    for e in empresas {
        let da: Vec<&Resultado> = rs.iter().filter(|r| r.alvo.empresa == e).collect();
        let mostrar: Vec<&&Resultado> = da
            .iter()
            .filter(|r| !so_atencao || r.nivel.atencao())
            .collect();
        t.push_str(&format!("\n{e} ({})\n", resumo_empresa(&da)));
        if mostrar.is_empty() {
            t.push_str("  tudo certo\n");
        }
        for r in mostrar {
            t.push_str(&format!("  [{}] {}\n", r.nivel.texto(), r.alvo.nome));
            for a in r
                .achados
                .iter()
                .filter(|a| !so_atencao || a.nivel.atencao())
            {
                t.push_str(&format!("    - {}\n", a.texto));
            }
        }
    }
    t
}

#[cfg(test)]
mod testes;
