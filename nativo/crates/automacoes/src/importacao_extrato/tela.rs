//! Tela da Importação de Extrato, numa aba da Central nativa: empresa (a aberta pela Central), competência e o
//! banco (cartões; o banco escolhido trava a conta do débito/crédito). Acha na pasta EXTRATOS do mês o
//! Lançamentos BANCOS do banco e o OFX (ou "Escolher..."), e mostra:
//! - Pendências: histórico + nome sem conta; a conta digitada vai para o cadastro da empresa e vale para todos os
//!   bancos e os meses seguintes;
//! - Conciliação com o OFX: o que bateu, o que só o sistema tem e o que só o OFX tem (vira lançamento);
//!   "Não lançar" tira um lançamento do TXT (guardado no histórico, para o mês não perder a decisão);
//! - Lançamentos (o TXT), Dias (OFX x sistema) e o Registro.
//!
//! "Gerar TXT" grava na pasta IMPORTAÇÃO do mês e o histórico (o "feito" da Home).
//!
//! Em três passos (pedido do escritório, 07/12/2026): 1) Arquivos (competência, banco, Lançamentos BANCOS e OFX)
//! com OK; 2) Contrapartidas (as pendências; o que só o extrato tem e não tem regra ganha a contrapartida pelo
//! texto do extrato, separada para entrada e saída), numa tabela De-Para com Crédito/Débito e um Gravar só;
//! 3) Conciliação e TXT. Sem o Lançamentos BANCOS, o TXT sai
//! só com o OFX (banco com poucos lançamentos).

use super::*;
use crate::comum::tela::{
    abas, aviso, cabecalho, campo, campo_rotulado, cartao, divisor, entrada, linha_arquivo, modal,
    nota, registro, registro_quebrado, rotulo, secao, selo_tom, sombra, tabela, tabela_ordenavel,
    Ordem, Tom,
};
use crate::Automacao;
use eframe::egui::{
    self, vec2, Align, Color32, Frame, Key, Layout, Margin, RichText, Sense, Stroke, Ui,
};
use visual::{fonte, tema, Botao, Estilo};

pub(super) mod bancos;
pub(super) mod dia;

/// Os três passos (pedido do escritório, 07/12/2026): os arquivos com OK, as contrapartidas e a conciliação com o TXT.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Passo {
    Arquivos,
    Contrapartidas,
    Conciliacao,
    /// as contas de contrapartida já cadastradas na empresa, para mudar ou apagar (pedido do escritório, 14/12/2026)
    Cadastro,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aba {
    Pendencias,
    Conciliacao,
    Lancamentos,
    Dias,
    Registro,
}

/// Linha da aba Conciliação: um lançamento do OFX ou um do sistema.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemConc {
    Ofx(usize),
    Sistema(usize),
}

/// Filtro do lado na tela "Contas cadastradas".
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lado {
    Todas,
    Credito,
    Debito,
}

/// Filtro da data de cadastro na tela "Contas cadastradas".
#[derive(Clone, Copy, PartialEq, Eq)]
enum Desde {
    Sempre,
    Semana,
    Hoje,
}

/// "hoje 13:57", "ontem 09:10" ou "02/12/2026"; "sem data" nas de antes da v5.40.
fn quando(r: &Regra, hoje: chrono::NaiveDate) -> String {
    let Some(q) = cadastrada_em(r) else {
        return "sem data".into();
    };
    match (hoje - q.date()).num_days() {
        0 => q.format("hoje %H:%M").to_string(),
        1 => q.format("ontem %H:%M").to_string(),
        _ => q.format("%d/%m/%Y").to_string(),
    }
}

/// Regra escolhida para editar a conta: histórico, nome e a conta de hoje.
#[derive(Clone, PartialEq)]
struct Editando {
    historico: String,
    nome: String,
    conta: String,
    /// lançamento que só o extrato tem, sem regra: a contrapartida vai pelo texto do extrato, só para entradas
    /// (`Some(true)`) ou só para saídas (`Some(false)`); `texto` é o texto do extrato
    ofx: Option<bool>,
    texto: String,
}

/// Uma linha da tela de contrapartidas (as pendências agrupadas).
struct Grupo {
    ed: Editando,
    /// entrada no banco (aba Crédito) ou saída (aba Débito)
    entrada: bool,
    qtd: usize,
    valor: f64,
    situacao: String,
}

/// Do OFX e sem regra (entrou pelo histórico de ajuste de entrada/saída)?
/// Chave da linha na tela de contrapartidas (guarda o que foi digitado até o Gravar).
fn chave_grupo(x: &Grupo) -> String {
    format!(
        "{}|{}|{}|{:?}|{}",
        x.entrada, x.ed.historico, x.ed.nome, x.ed.ofx, x.ed.texto
    )
}

const DICA_FORNECEDOR: &str =
    "Conta de fornecedor: vale para todos os bancos. Desmarcada, vale só para este banco.";

/// Chave da linha na tela "Contas cadastradas".
fn chave_regra(r: &Regra) -> String {
    format!("{}|{}", r.historico, r.nome)
}

/// Complemento do registro quando os bancos têm cadastro à parte: onde a conta ficou valendo.
fn onde_gravou(banco: &Banco, comum: bool) -> String {
    match (&banco.proprio, comum) {
        (None, _) => String::new(),
        (Some(_), true) => " (fornecedor: todos os bancos)".into(),
        (Some(_), false) => format!(" (só no {})", banco.banco),
    }
}

fn sem_regra(cfg: Option<&Config>, l: &Lanc) -> bool {
    l.conc == Conc::DoOfx
        && cfg.is_some_and(|c| l.historico == c.ofx_entrada || l.historico == c.ofx_saida)
}

/// O que editar ao escolher um lançamento: a regra histórico + nome, ou a do texto do extrato.
fn editando_de(cfg: Option<&Config>, l: &Lanc) -> Editando {
    let ofx = sem_regra(cfg, l).then_some(l.credito > 0.0);
    Editando {
        historico: l.historico.clone(),
        nome: l.chave_nome.clone(),
        conta: if ofx.is_some() {
            String::new()
        } else {
            l.conta.clone()
        },
        ofx,
        texto: if ofx.is_some() {
            l.obs.clone()
        } else {
            String::new()
        },
    }
}

pub struct ImportacaoExtrato {
    arq_hist: PathBuf,
    base: PathBuf,
    pedida: String,
    cfg: Option<Config>,
    comp: String,
    banco: usize,
    /// a lista de bancos do passo 1: busca, filtro e a situação de cada um
    lista: bancos::Lista,
    /// arquivos escolhidos à mão (valem até trocar de banco ou de mês)
    escolhido_sistema: Option<String>,
    escolhido_ofx: Option<String>,
    imp: Option<Importado>,
    ofx: Option<Ofx>,
    res: Option<Resultado>,
    nao_lancar: HashSet<String>,
    hist: Value,
    aba: Aba,
    passo: Passo,
    so_problemas: bool,
    /// ordem da aba Dias (coluna, crescente); `None` = por data, como vem
    ordem_dias: Ordem,
    so_diferenca: bool,
    /// o dia aberto na aba Dias (duplo clique)
    dia: Option<dia::Aberto>,
    /// observações do banco no mês, pelo id do lançamento; `obs_mudou` = falta gravar
    obs: BTreeMap<String, String>,
    obs_mudou: bool,
    marcada: Option<usize>,
    editando: Option<Editando>,
    digitada: String,
    /// "Fornecedor" ao lado da conta digitada
    digitada_fornecedor: Option<bool>,
    /// contrapartida pelo texto do extrato: o texto (contém) e o histórico com que entra
    digitado_texto: String,
    digitado_hist: String,
    /// tela de contrapartidas (De-Para): a aba (Crédito = entradas), a busca e o digitado em cada linha
    lado_credito: bool,
    busca: String,
    para: HashMap<String, String>,
    textos: HashMap<String, String>,
    ignorar: HashSet<String>,
    /// "Fornecedor" marcado ou desmarcado no De-Para; sem escolha, vale a lista da empresa
    fornecedor: HashMap<String, bool>,
    /// tela "Contas cadastradas": as regras do arquivo da empresa, a busca, a conta nova e o Apagar de cada uma,
    /// e o passo para onde o Voltar leva
    cad: Vec<Regra>,
    cad_busca: String,
    cad_lado: Lado,
    cad_desde: Desde,
    cad_para: HashMap<String, String>,
    cad_apagar: HashSet<String>,
    cad_volta: Passo,
    registro: String,
    aviso: Option<String>,
    /// "Gerar TXT" esperando o Sim: os TXT, a pasta e a pergunta
    confirmar: Option<(Vec<Txt>, String, String)>,
}

impl ImportacaoExtrato {
    /// `base` = pasta da automação (onde fica o histórico); `pedida` = empresa aberta pela Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let arq_hist = base.join(HISTORICO);
        let mut aviso = None;
        let hist = crate::comum::carregar_historico(&arq_hist).unwrap_or_else(|e| {
            aviso = Some(e);
            json!({})
        });
        let hoje = chrono::Local::now().date_naive();
        let mut t = Self {
            arq_hist,
            base: base.to_path_buf(),
            pedida: pedida.unwrap_or("").to_string(),
            cfg: None,
            comp: crate::conciliacao::competencia_padrao(hoje),
            banco: 0,
            lista: bancos::Lista::default(),
            escolhido_sistema: None,
            escolhido_ofx: None,
            imp: None,
            ofx: None,
            res: None,
            nao_lancar: HashSet::new(),
            hist,
            aba: Aba::Pendencias,
            passo: Passo::Arquivos,
            so_problemas: true,
            ordem_dias: None,
            so_diferenca: false,
            dia: None,
            obs: BTreeMap::new(),
            obs_mudou: false,
            marcada: None,
            editando: None,
            digitada: String::new(),
            digitada_fornecedor: None,
            digitado_texto: String::new(),
            digitado_hist: String::new(),
            lado_credito: true,
            busca: String::new(),
            para: HashMap::new(),
            textos: HashMap::new(),
            ignorar: HashSet::new(),
            fornecedor: HashMap::new(),
            cad: Vec::new(),
            cad_lado: Lado::Todas,
            cad_desde: Desde::Sempre,
            cad_busca: String::new(),
            cad_para: HashMap::new(),
            cad_apagar: HashSet::new(),
            cad_volta: Passo::Arquivos,
            registro: String::new(),
            aviso,
            confirmar: None,
        };
        t.ler_cadastro();
        t.carregar();
        t
    }

    fn escrever(&mut self, texto: &str) {
        self.registro.push_str(texto);
        self.registro.push('\n');
    }

    fn ler_cadastro(&mut self) {
        if self.pedida.is_empty() {
            self.cfg = None;
            self.escrever("Abra pela Central, na empresa (a automação lê o cadastro dela).");
            return;
        }
        match empresa_do_cadastro(&self.base, &self.pedida) {
            Ok(c) => {
                if self.banco >= c.bancos.len() {
                    self.banco = 0;
                }
                self.cfg = Some(c);
            }
            Err(e) => {
                self.cfg = None;
                self.escrever(&format!("ERRO: {e}"));
            }
        }
    }

    /// Outro banco: nada do anterior fica na tela (arquivos escolhidos, o digitado no De-Para, a linha marcada, a
    /// rolagem das tabelas) e os arquivos são procurados de novo para este banco.
    fn trocou_banco(&mut self) {
        self.escolhido_sistema = None;
        self.escolhido_ofx = None;
        self.para.clear();
        self.textos.clear();
        self.ignorar.clear();
        self.fornecedor.clear();
        self.busca.clear();
        self.confirmar = None;
        self.ordem_dias = None;
        self.passo = Passo::Arquivos;
        self.carregar();
    }

    /// Id das tabelas por banco e mês: a rolagem de um banco não passa para o outro.
    fn id_tabela(&self, nome: &str) -> String {
        let b = self.banco_atual().map(|b| b.id).unwrap_or_default();
        format!("{nome} {b} {}", self.comp.trim())
    }

    fn banco_atual(&self) -> Option<Banco> {
        self.cfg.as_ref()?.bancos.get(self.banco).cloned()
    }

    fn comp_ok(&self) -> bool {
        crate::comum::comp_valida(self.comp.trim())
    }

    /// Acha (ou usa os escolhidos) e lê o Lançamentos BANCOS e o OFX do banco e do mês, e processa.
    fn carregar(&mut self) {
        self.imp = None;
        self.ofx = None;
        self.res = None;
        self.marcada = None;
        self.editando = None;
        self.dia = None;
        self.obs.clear();
        self.obs_mudou = false;
        let (Some(cfg), Some(banco)) = (self.cfg.clone(), self.banco_atual()) else {
            if self.cfg.as_ref().is_some_and(|c| c.bancos.is_empty()) {
                self.escrever("ERRO: a empresa não tem bancos no cadastro (bancos.json).");
            }
            return;
        };
        let comp = self.comp.trim().to_string();
        if !self.comp_ok() {
            self.escrever(&format!(
                "ERRO: competência inválida: {comp} (use MM/AAAA)."
            ));
            return;
        }
        self.escrever(&format!("\n== {} · {} · {comp}", cfg.empresa, banco.banco));
        let achados = if self.escolhido_sistema.is_some() && self.escolhido_ofx.is_some() {
            Achados::default()
        } else {
            achar_arquivos(&cfg, &banco, &comp)
        };
        for a in &achados.avisos {
            self.escrever(&format!("Aviso: {a}"));
        }
        let sistema = self.escolhido_sistema.clone().or(achados.sistema);
        let ofx = self.escolhido_ofx.clone().or(achados.ofx);
        match &sistema {
            None if so_extrato(&banco) => {}
            None if banco.vendas.is_some() => self.escrever(&format!(
                "Planilha de vendas da operadora do {} não encontrada em {} (use Escolher...).",
                banco.banco,
                pasta_extratos(&cfg, &comp)
            )),
            None if banco.profrotas => self.escrever(&format!(
                "Planilhas do ProFrotas não encontradas em {} (use Escolher...).",
                pasta_planilhas(&cfg, &banco, &comp)
            )),
            None => self.escrever(&format!(
                "Relatório do sistema (Lançamentos BANCOS ou contas pagas) do {} não encontrado em {} (use Escolher...; sem ele, o TXT sai só com o OFX).",
                banco.banco,
                pasta_sistema(&cfg, &comp)
            )),
            Some(p) => match importar_arquivo(&cfg, p, Some(&banco)) {
                Ok(i) => {
                    if i.vendas {
                        self.escrever(&format!(
                            "{}: {} lançamentos, vendas {}, taxa {}.",
                            caminho::nome(p),
                            i.linhas.len(),
                            dinheiro(i.creditos),
                            dinheiro(i.debitos)
                        ));
                    } else if i.so_pagamentos {
                        self.escrever(&format!(
                            "{}: {} pagamentos, total {}.",
                            caminho::nome(p),
                            i.linhas.len(),
                            dinheiro(i.debitos)
                        ));
                    } else {
                        self.escrever(&format!(
                            "{}: {} lançamentos. Saldo confere: {} (inicial {}).",
                            caminho::nome(p),
                            i.linhas.len(),
                            dinheiro(i.saldo_final),
                            dinheiro(i.saldo_inicial)
                        ));
                    }
                    for a in &i.avisos {
                        self.escrever(&format!("Aviso: {a}"));
                    }
                    if i.repetidos > 0 {
                        self.escrever(&format!(
                            "ATENÇÃO: {} número(s) de lançamento interno repetido(s).",
                            i.repetidos
                        ));
                    }
                    self.imp = Some(i);
                }
                Err(e) => self.escrever(&e.0),
            },
        }
        match &ofx {
            None if banco.sem_extrato => {}
            None => self.escrever(&format!(
                "{} do {} não encontrado (use Escolher...).",
                if banco.stone {
                    "Extrato da Stone (planilha)"
                } else {
                    "OFX"
                },
                banco.banco
            )),
            Some(p) => match ler_extrato_arquivo(p) {
                Ok(o) => {
                    if !banco.conta_ofx.is_empty() && !mesma_conta(&o.conta, &banco.conta_ofx) {
                        self.escrever(&format!(
                            "OFX NÃO USADO: a conta do OFX é {} e a do {} no cadastro é {}.",
                            o.conta, banco.banco, banco.conta_ofx
                        ));
                    } else {
                        self.escrever(&format!(
                            "{}: {} lançamentos no OFX da conta {}.",
                            caminho::nome(p),
                            o.linhas.len(),
                            o.conta
                        ));
                        if o.repetidos > 0 {
                            self.escrever(&format!(
                                "ATENÇÃO: {} identificador(es) repetido(s) no OFX.",
                                o.repetidos
                            ));
                        }
                        self.ofx = Some(o);
                    }
                }
                Err(e) => self.escrever(&e.0),
            },
        }
        self.nao_lancar = decisoes(&self.hist, &cfg.empresa, &comp, &banco.id);
        self.obs = observacoes(&self.hist, &cfg.empresa, &comp, &banco.id);
        self.processar();
        self.guardar_lido();
        self.aba = match &self.res {
            Some(r) if r.contagem().2 > 0 => Aba::Pendencias,
            Some(_) => Aba::Conciliacao,
            None => Aba::Registro,
        };
    }

    fn processar(&mut self) {
        let (Some(cfg), Some(banco)) = (self.cfg.as_ref(), self.banco_atual()) else {
            self.res = None;
            return;
        };
        // sem o Lançamentos BANCOS, só o OFX (banco com poucos lançamentos): tudo vem do OFX
        if self.imp.is_none() && self.ofx.is_none() {
            self.res = None;
            return;
        }
        let vazio = Importado::default();
        let imp = self.imp.as_ref().unwrap_or(&vazio);
        let r = processar(
            cfg,
            &banco,
            imp,
            self.ofx.as_ref(),
            &self.nao_lancar,
            self.comp.trim(),
        );
        let (ok, ign, pend, vpend) = r.contagem();
        let mut t = format!("Prontos: {ok}   Fora do TXT: {ign}   Pendentes: {pend}");
        if pend > 0 {
            t += &format!(" ({})", dinheiro(vpend));
        }
        if cfg.plano.is_none() {
            t += "\nSem plano_contas.csv no cadastro: as contas não estão sendo validadas.";
        }
        if self.ofx.is_some() {
            let gerados = r.lancs.iter().filter(|l| l.conc == Conc::DoOfx).count();
            let sem_par = r.lancs.iter().filter(|l| l.conc == Conc::SemPar).count();
            t += &format!(
                "\nOFX: {} dias, {} com diferença; {gerados} lançamento(s) só no OFX (gerados), {sem_par} só no sistema.",
                r.dias.len(),
                r.dias_com_diferenca()
            );
        }
        self.escrever(&t);
        self.res = Some(r);
    }

    fn salvar_conta(&mut self) {
        let (Some(cfg), Some(banco), Some(ed)) =
            (self.cfg.clone(), self.banco_atual(), self.editando.clone())
        else {
            return;
        };
        if let Some(entrada) = ed.ofx {
            let gravada = cfg.arquivo_para_gravar(&banco).and_then(|arq| {
                gravar_regra_ofx(
                    arq,
                    &self.digitado_texto,
                    entrada,
                    &self.digitado_hist,
                    &self.digitada,
                )
            });
            match gravada {
                Ok(h) => {
                    self.escrever(&format!(
                        "Contrapartida {} gravada no cadastro: {} com \"{}\" no extrato entra como {h}.",
                        norm(&self.digitada),
                        if entrada { "entrada" } else { "saída" },
                        norm(&self.digitado_texto)
                    ));
                    self.ler_cadastro();
                    self.processar();
                    self.editando = None;
                    self.marcada = None;
                }
                Err(e) => self.aviso = Some(format!("Não consegui gravar no cadastro:\n{e}")),
            }
            return;
        }
        let conta = norm(&self.digitada);
        let marcado = self.digitada_fornecedor;
        let lado = self
            .marcada
            .and_then(|k| self.res.as_ref()?.lancs.get(k))
            .map(|l| l.credito > 0.0);
        match cfg.gravar(&banco, &ed.historico, &ed.nome, &conta, marcado, lado) {
            Ok(comum) => {
                let quem = if ed.nome.is_empty() {
                    ed.historico.clone()
                } else {
                    format!("{} | {}", ed.historico, ed.nome)
                };
                self.escrever(&format!(
                    "Conta {} gravada no cadastro para {quem}{}.",
                    if conta.is_empty() {
                        "(apagada)"
                    } else {
                        &conta
                    },
                    onde_gravou(&banco, comum)
                ));
                self.ler_cadastro();
                self.processar();
                self.editando = None;
                self.marcada = None;
            }
            Err(e) => self.aviso = Some(format!("Não consegui gravar no cadastro:\n{e}")),
        }
    }

    /// Muda o histórico deste banco no mês e grava. Lê o arquivo de novo antes: outra empresa aberta em outra aba
    /// grava no mesmo arquivo, e a cópia desta tela apagaria o que ela gravou. `mudar(hist, empresa, comp, banco)`.
    fn mudar_historico(&mut self, mudar: impl FnOnce(&mut Value, &str, &str, &str)) {
        let (Some(cfg), Some(banco)) = (self.cfg.as_ref(), self.banco_atual()) else {
            return;
        };
        let gravou = crate::comum::historico_para_gravar(&self.arq_hist).and_then(|mut h| {
            mudar(&mut h, &cfg.empresa, self.comp.trim(), &banco.id);
            let r = gravar_historico(&self.arq_hist, &h).map_err(|e| e.to_string());
            self.hist = h;
            r
        });
        if let Err(e) = gravou {
            self.aviso = Some(format!("Não consegui gravar o histórico:\n{e}"));
        }
    }

    fn alternar_nao_lancar(&mut self, id: &str) {
        if !self.nao_lancar.remove(id) {
            self.nao_lancar.insert(id.to_string());
        }
        let ids = self.nao_lancar.clone();
        self.mudar_historico(|h, e, c, b| guardar_decisoes(h, e, c, b, &ids));
        self.processar();
    }

    fn gerar(&mut self) {
        let (Some(cfg), Some(banco), Some(r)) =
            (self.cfg.clone(), self.banco_atual(), self.res.clone())
        else {
            self.aviso = Some("Carregue o Lançamentos BANCOS ou o OFX do banco primeiro.".into());
            return;
        };
        let imp = self.imp.clone().unwrap_or_default();
        let (trava, avisos) = conferir_para_gerar(&cfg, &imp, self.ofx.as_ref(), &r);
        if !trava.is_empty() {
            self.escrever(&format!("TXT NÃO GERADO: {}", trava.join(" ")));
            self.aviso = Some(format!("TXT não gerado:\n{}", trava.join("\n")));
            return;
        }
        let txts = montar_txt(&cfg, &banco, &r);
        if txts.is_empty() {
            self.aviso = Some("Nenhum lançamento para o TXT.".into());
            return;
        }
        let pasta = pasta_txt(&cfg, self.comp.trim());
        let mut p = format!("Gerar em {pasta}:\n");
        for t in &txts {
            let existe = Path::new(&caminho::juntar(&pasta, &[&t.nome])).exists();
            p += &format!(
                "\n{} ({} linhas, {}){}",
                t.nome,
                t.linhas.len(),
                dinheiro(t.total),
                if existe {
                    " - JÁ EXISTE, será substituído"
                } else {
                    ""
                }
            );
        }
        if !avisos.is_empty() {
            p += &format!("\n\n{}", avisos.join("\n"));
        }
        self.confirmar = Some((txts, pasta, p));
    }

    fn gravar(&mut self, txts: &[Txt], pasta: &str) {
        let Some(r) = self.res.clone() else { return };
        match gravar_txt(pasta, txts) {
            Ok(feitos) => {
                let agora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
                self.mudar_historico(|h, e, c, b| registrar(h, e, c, b, &feitos, &r, &agora));
                for (f, t) in feitos.iter().zip(txts) {
                    self.escrever(&format!(
                        "TXT GERADO: {f} ({} linhas, {})",
                        t.linhas.len(),
                        dinheiro(t.total)
                    ));
                }
                self.aba = Aba::Registro;
            }
            Err(e) => self.aviso = Some(format!("Não consegui gravar o TXT:\n{e}")),
        }
    }

    // ------------------------------------------------------------ desenho

    fn topo(&mut self, ui: &mut Ui) {
        let nome = self
            .cfg
            .as_ref()
            .map_or_else(|| self.pedida.clone(), |c| c.empresa.clone());
        let mut sub = if nome.is_empty() {
            "-".to_string()
        } else {
            nome
        };
        if let Some(c) = &self.cfg {
            sub.push_str(&format!(
                " · Domínio {} · sistema {}",
                c.codigo_dominio, c.codigo_sistema
            ));
            if self.passo != Passo::Arquivos {
                if let Some(b) = self.banco_atual() {
                    sub.push_str(&format!(" · {} · {}", b.banco, self.comp.trim()));
                }
            }
        }
        let pronto = if self.passo == Passo::Cadastro {
            self.cad_mudancas() > 0
        } else {
            self.res.is_some()
        };
        // no passo 1 o botão diz o que falta: as contrapartidas ou, com todas, a conferência
        let sem_conta = !self.grupos_pendentes().is_empty();
        let pend = self.res.as_ref().map_or(0, |r| r.contagem().2);
        let resolver = format!(
            "Resolver {pend} pendente{}",
            if pend == 1 { "" } else { "s" }
        );
        let (mut principal, mut outro) = (false, false);
        cabecalho(ui, "Importação de Extrato", &sub, |ui| {
            let (t, o) = match self.passo {
                Passo::Arquivos if pend > 0 => (resolver.as_str(), "Recarregar"),
                Passo::Arquivos if sem_conta => ("Ver contrapartidas", "Recarregar"),
                Passo::Arquivos => ("Conferir e gerar", "Recarregar"),
                Passo::Contrapartidas => ("Avançar", "Voltar"),
                Passo::Conciliacao => ("Gerar TXT", "Voltar"),
                Passo::Cadastro => ("Gravar", "Voltar"),
            };
            principal = ui
                .add(Botao::new(t).estilo(Estilo::Primario).ativo(pronto))
                .clicked();
            outro = ui.add(Botao::new(o)).clicked();
        });
        match self.passo {
            Passo::Arquivos => {
                if principal {
                    self.ir(if sem_conta {
                        Passo::Contrapartidas
                    } else {
                        Passo::Conciliacao
                    });
                }
                if outro {
                    self.ler_cadastro();
                    self.lista.esquecer();
                    self.carregar();
                }
            }
            Passo::Contrapartidas => {
                if principal {
                    self.ir(Passo::Conciliacao);
                } else if outro {
                    self.ir(Passo::Arquivos);
                }
            }
            Passo::Conciliacao => {
                if principal {
                    self.gerar();
                } else if outro {
                    self.ir(Passo::Contrapartidas);
                }
            }
            Passo::Cadastro => {
                if principal {
                    self.gravar_cadastro();
                } else if outro {
                    self.ir(self.cad_volta);
                }
            }
        }
    }

    fn ir(&mut self, p: Passo) {
        if p != Passo::Arquivos && p != Passo::Cadastro && self.res.is_none() {
            return;
        }
        if p == Passo::Cadastro {
            if self.passo != Passo::Cadastro {
                self.cad_volta = self.passo;
            }
            self.ler_contas_cadastradas();
        }
        if p == Passo::Arquivos {
            self.contar_todos();
        }
        if p == Passo::Contrapartidas {
            // abre no lado que tem o que cadastrar
            let g = self.grupos_pendentes();
            if !g.is_empty() && g.iter().all(|x| x.entrada != self.lado_credito) {
                self.lado_credito = !self.lado_credito;
            }
        }
        self.gravar_obs_ja();
        self.passo = p;
        self.dia = None;
        self.marcada = None;
        self.editando = None;
        self.aba = match p {
            Passo::Contrapartidas => Aba::Pendencias,
            _ if self.aba == Aba::Pendencias => Aba::Conciliacao,
            _ => self.aba,
        };
    }

    /// Os três passos em cápsulas (clicar volta ou avança, com os arquivos lidos).
    fn passos(&mut self, ui: &mut Ui) {
        let pend: usize = self.grupos_pendentes().iter().map(|g| g.qtd).sum();
        let itens = [
            (Passo::Arquivos, "1  Arquivos".to_string()),
            (
                Passo::Contrapartidas,
                if pend > 0 {
                    format!("2  Contrapartidas ({pend})")
                } else {
                    "2  Contrapartidas".to_string()
                },
            ),
            (Passo::Conciliacao, "3  Conciliação e TXT".to_string()),
            (Passo::Cadastro, "Contas cadastradas".to_string()),
        ];
        let mut p = self.passo;
        if abas(ui, &itens, &mut p) {
            self.ir(p);
        }
    }

    fn arquivos(&mut self, ui: &mut Ui) {
        let Some(cfg) = self.cfg.clone() else { return };
        let banco = self.banco_atual();
        let pasta = match &banco {
            Some(b) if self.comp_ok() => pasta_planilhas(&cfg, b, self.comp.trim()),
            _ => String::new(),
        };
        let mut trocou = false;
        let s = self.imp.as_ref().map(|i| caminho::nome(&i.arquivo));
        // rótulo da linha, o que dizer quando falta e o título da janela de escolher
        let (rotulo, falta, titulo) = match &banco {
            Some(b) if b.profrotas => (
                "Planilhas do ProFrotas",
                "não encontradas",
                "Uma das planilhas do ProFrotas do mês (as outras da mesma pasta entram junto)",
            ),
            Some(b) if b.vendas.is_some() => (
                "Vendas da operadora",
                "não encontrada",
                "Planilha de vendas da operadora (Cielo ou Stone)",
            ),
            _ => (
                "Lançamentos BANCOS",
                "não encontrado (o TXT sai só com o OFX)",
                "Relatório do sistema (Lançamentos BANCOS, contas pagas, ou PDF ou CSV do Sisplan)",
            ),
        };
        linha_arquivo(
            ui,
            rotulo,
            150.0,
            s.as_deref(),
            "encontrado",
            falta,
            Tom::Atencao,
            |ui| {
                if ui.add(Botao::new("Escolher...")).clicked() {
                    if let Some(p) = escolher(&pasta, titulo, &["xls", "xlsx", "csv", "pdf"]) {
                        self.escolhido_sistema = Some(p);
                        trocou = true;
                    }
                }
            },
        );
        let o = self.ofx.as_ref().map(|o| caminho::nome(&o.arquivo));
        let sem_extrato = self.banco_atual().is_some_and(|b| b.sem_extrato);
        linha_arquivo(
            ui,
            "OFX do banco",
            150.0,
            o.as_deref(),
            "encontrado",
            if sem_extrato {
                "esta conta não tem extrato"
            } else {
                "não encontrado"
            },
            if sem_extrato {
                Tom::Neutro
            } else {
                Tom::Atencao
            },
            |ui| {
                if ui.add(Botao::new("Escolher...")).clicked() {
                    if let Some(p) = escolher(
                        &pasta,
                        "Extrato do banco no mesmo período (OFX ou planilha da Stone)",
                        &["ofx", "ofc", "xlsx"],
                    ) {
                        self.escolhido_ofx = Some(p);
                        trocou = true;
                    }
                }
            },
        );
        if trocou {
            self.carregar();
        }
    }

    /// Selos do resultado: prontos, fora do TXT, pendentes e a conferência com o OFX.
    fn resumo(&self) -> Vec<(String, Tom)> {
        let Some(r) = &self.res else {
            return Vec::new();
        };
        let (ok, ign, pend, vpend) = r.contagem();
        let mut v = vec![
            (format!("{ok} prontos"), Tom::Ok),
            (format!("{ign} fora do TXT"), Tom::Neutro),
        ];
        v.push(if pend > 0 {
            (format!("{pend} pendentes ({})", dinheiro(vpend)), Tom::Erro)
        } else {
            ("nenhum pendente".into(), Tom::Ok)
        });
        v.push(if self.ofx.is_some() {
            let n = r.dias_com_diferenca();
            (
                format!("OFX: {} dias, {n} com diferença", r.dias.len()),
                if n > 0 { Tom::Atencao } else { Tom::Ok },
            )
        } else if self.banco_atual().is_some_and(|b| b.sem_extrato) {
            ("conta sem extrato para conferir".into(), Tom::Neutro)
        } else {
            ("sem OFX: sem conferência".into(), Tom::Atencao)
        });
        v
    }

    fn abas_ui(&mut self, ui: &mut Ui) {
        let probl = self.res.as_ref().map_or(0, |r| {
            r.lancs
                .iter()
                .filter(|l| matches!(l.conc, Conc::SemPar | Conc::DoOfx))
                .count()
        });
        let itens = [
            (Aba::Conciliacao, format!("Conciliação com o OFX ({probl})")),
            (Aba::Lancamentos, "Lançamentos".to_string()),
            (Aba::Dias, "Dias".to_string()),
            (Aba::Registro, "Registro".to_string()),
        ];
        let resumo = self.resumo();
        // na janela estreita o resumo vai para baixo: ao lado, cobria as abas
        let largo = ui.available_width() >= 960.0;
        ui.horizontal(|ui| {
            if abas(ui, &itens, &mut self.aba) {
                self.marcada = None;
                self.editando = None;
            }
            if largo {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (t, tom) in resumo.iter().rev() {
                        selo_tom(ui, t, *tom);
                    }
                });
            }
        });
        if !largo {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (t, tom) in &resumo {
                    selo_tom(ui, t, *tom);
                }
            });
        }
    }

    /// Pendências agrupadas por histórico + nome; o que só o extrato tem e não tem regra, pelo texto do extrato
    /// e pelo tipo (entrada ou saída), para cada um ganhar a sua contrapartida.
    fn grupos_pendentes(&self) -> Vec<Grupo> {
        let mut g: Vec<Grupo> = Vec::new();
        for l in self
            .res
            .iter()
            .flat_map(|r| r.lancs.iter())
            .filter(|l| l.pendente() || (!l.nao_lancar && sem_regra(self.cfg.as_ref(), l)))
        {
            let ed = editando_de(self.cfg.as_ref(), l);
            let entrada = l.credito > 0.0;
            let situacao = if l.situacao == OK {
                format!("no ajuste (conta {})", l.conta)
            } else {
                l.situacao.clone()
            };
            match g.iter_mut().find(|x| {
                x.entrada == entrada
                    && x.ed.historico == ed.historico
                    && x.ed.nome == ed.nome
                    && x.ed.ofx == ed.ofx
                    && x.ed.texto == ed.texto
            }) {
                Some(x) => {
                    x.qtd += 1;
                    x.valor += l.credito + l.debito;
                }
                None => g.push(Grupo {
                    ed,
                    entrada,
                    qtd: 1,
                    valor: l.credito + l.debito,
                    situacao,
                }),
            }
        }
        // os que mais se repetem primeiro (como no De-Para)
        g.sort_by_key(|x| std::cmp::Reverse(x.qtd));
        g
    }

    /// Passo 2 no formato De-Para (pedido do escritório, 07/12/2026): Crédito (entradas) ou Débito (saídas) em
    /// cima, uma linha por histórico com a conta ("Para") e o Ignorar; "Gravar" grava tudo o que foi digitado de
    /// uma vez e a lista volta só com o que ainda falta.
    fn contrapartidas(&mut self, ui: &mut Ui, altura: f32) {
        let todos = self.grupos_pendentes();
        if todos.is_empty() {
            aviso(
                ui,
                "Nenhuma contrapartida a cadastrar: todos os lançamentos têm conta. Clique em Avançar.",
                Tom::Ok,
            );
            return;
        }
        let n_cred = todos.iter().filter(|x| x.entrada).count();
        let n_deb = todos.len() - n_cred;
        let prontas = todos
            .iter()
            .filter(|x| {
                let k = chave_grupo(x);
                self.ignorar.contains(&k) || self.para.get(&k).is_some_and(|c| !c.trim().is_empty())
            })
            .count();
        let mut gravar = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            abas(
                ui,
                &[
                    (true, format!("Crédito · entradas ({n_cred})")),
                    (false, format!("Débito · saídas ({n_deb})")),
                ],
                &mut self.lado_credito,
            );
            rotulo(ui, "Buscar");
            campo(ui, &mut self.busca, 280.0, false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let t = if prontas > 0 {
                    format!("Gravar ({prontas})")
                } else {
                    "Gravar".to_string()
                };
                if ui
                    .add(Botao::new(&t).estilo(Estilo::Primario).ativo(prontas > 0))
                    .clicked()
                {
                    gravar = true;
                }
            });
        });
        ui.add_space(6.0);
        let vale = self.onde_vale();
        nota(ui, &format!("Digite a conta do Domínio em \"Para\" e clique em Gravar: fica no cadastro. {vale} No que só o extrato tem dá para encurtar o texto para a parte que se repete (ex.: TARIFA). \"No ajuste\" já tem conta e pode ficar assim."));
        ui.add_space(8.0);
        let busca = norm(&self.busca);
        let linhas: Vec<&Grupo> = todos
            .iter()
            .filter(|x| x.entrada == self.lado_credito)
            .filter(|x| {
                busca.is_empty()
                    || norm(&format!("{} {} {}", x.ed.historico, x.ed.nome, x.ed.texto))
                        .contains(&busca)
            })
            .collect();
        const ALTO: f32 = 46.0;
        let (w_qtd, w_valor, w_sit, w_para, w_ign) = (50.0, 110.0, 190.0, 150.0, 70.0);
        // só quando cada banco tem o seu cadastro: a conta de fornecedor é a que vale para todos
        let separado = self.banco_atual().filter(|b| b.proprio.is_some());
        let w_forn = if separado.is_some() { 80.0 } else { 0.0 };
        Frame::NONE
            .fill(tema().elevado)
            .corner_radius(14)
            .inner_margin(Margin::symmetric(14, 10))
            .shadow(sombra())
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.x = 12.0;
                let w_de = (ui.available_width()
                    - (w_qtd + w_valor + w_sit + w_para + w_ign + w_forn)
                    - if separado.is_some() { 6.0 } else { 5.0 } * 12.0)
                    .max(260.0);
                let mut colunas = vec![
                    ("De", w_de, false),
                    ("Qtd", w_qtd, true),
                    ("Valor", w_valor, true),
                    ("Situação", w_sit, false),
                    ("Para (conta)", w_para, false),
                    ("Ignorar", w_ign, false),
                ];
                if separado.is_some() {
                    colunas.push(("Fornecedor", w_forn, false));
                }
                let faixa = egui::Rect::from_min_size(
                    ui.cursor().min - vec2(6.0, 2.0),
                    vec2(ui.available_width() + 12.0, 28.0),
                );
                ui.painter().rect_filled(faixa, 8.0, tema().painel);
                ui.horizontal(|ui| {
                    for (t, w, direita) in colunas {
                        let lay = if direita {
                            Layout::right_to_left(Align::Center)
                        } else {
                            Layout::left_to_right(Align::Center)
                        };
                        ui.allocate_ui_with_layout(vec2(w, 24.0), lay, |ui| {
                            ui.set_min_width(w);
                            ui.label(RichText::new(t).font(fonte("legenda_m")).color(tema().apagado));
                        });
                    }
                });
                ui.add_space(4.0);
                if linhas.is_empty() {
                    ui.add_space(8.0);
                    nota(
                        ui,
                        if busca.is_empty() {
                            "Nada a cadastrar deste lado."
                        } else {
                            "Nenhuma linha com esse texto."
                        },
                    );
                    ui.add_space(8.0);
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt("contrapartidas de-para")
                    .max_height(altura)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for x in &linhas {
                            let k = chave_grupo(x);
                            let topo = ui.cursor().min.y;
                            ui.horizontal(|ui| {
                                ui.set_min_height(ALTO);
                                let esq = Layout::left_to_right(Align::Center);
                                let dir = Layout::right_to_left(Align::Center);
                                ui.allocate_ui_with_layout(vec2(w_de, ALTO), esq, |ui| {
                                    ui.set_min_width(w_de);
                                    match x.ed.ofx {
                                        Some(_) => {
                                            let t = self
                                                .textos
                                                .entry(k.clone())
                                                .or_insert_with(|| x.ed.texto.clone());
                                            campo(ui, t, w_de - 8.0, false)
                                                .on_hover_text("Texto do extrato (contém): encurte para a parte que se repete");
                                        }
                                        None => {
                                            let quem = if x.ed.nome.is_empty() {
                                                x.ed.historico.clone()
                                            } else {
                                                format!("{} | {}", x.ed.historico, x.ed.nome)
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(quem)
                                                        .font(fonte("corpo_m"))
                                                        .color(tema().tinta),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    }
                                });
                                ui.allocate_ui_with_layout(vec2(w_qtd, ALTO), dir, |ui| {
                                    ui.set_min_width(w_qtd);
                                    ui.label(
                                        RichText::new(format!("({})", x.qtd))
                                            .font(fonte("corpo"))
                                            .color(tema().apagado),
                                    );
                                });
                                ui.allocate_ui_with_layout(vec2(w_valor, ALTO), dir, |ui| {
                                    ui.set_min_width(w_valor);
                                    ui.label(
                                        RichText::new(dinheiro(x.valor))
                                            .font(fonte("corpo"))
                                            .color(tema().tinta),
                                    );
                                });
                                ui.allocate_ui_with_layout(vec2(w_sit, ALTO), esq, |ui| {
                                    ui.set_min_width(w_sit);
                                    let cor = if x.situacao.starts_with("no ajuste") {
                                        tema().ambar_tinta
                                    } else {
                                        tema().vermelho_tinta
                                    };
                                    let t = x.situacao.clone();
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(t).font(fonte("legenda")).color(cor),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.allocate_ui_with_layout(vec2(w_para, ALTO), esq, |ui| {
                                    ui.set_min_width(w_para);
                                    let ign = self.ignorar.contains(&k);
                                    let c = self.para.entry(k.clone()).or_default();
                                    let r = ui.add_enabled_ui(!ign, |ui| {
                                        campo(ui, c, w_para - 8.0, false)
                                    });
                                    if r.inner.lost_focus()
                                        && ui.input(|i| i.key_pressed(Key::Enter))
                                    {
                                        gravar = true;
                                    }
                                });
                                ui.allocate_ui_with_layout(vec2(w_ign, ALTO), esq, |ui| {
                                    ui.set_min_width(w_ign);
                                    let mut ign = self.ignorar.contains(&k);
                                    if ui
                                        .checkbox(&mut ign, "")
                                        .on_hover_text("Tira do TXT e da conferência (conta IGNORAR)")
                                        .changed()
                                    {
                                        if ign {
                                            self.ignorar.insert(k.clone());
                                        } else {
                                            self.ignorar.remove(&k);
                                        }
                                    }
                                });
                                let (Some(cfg), Some(b)) = (&self.cfg, &separado) else {
                                    return;
                                };
                                let conta = self.para.get(&k).map_or("", |c| c.as_str());
                                let marcado = self.fornecedor.get(&k).copied();
                                if let (None, Some(mut f)) =
                                    (x.ed.ofx, cfg.de_fornecedor(b, &x.ed.nome, conta, marcado))
                                {
                                    ui.allocate_ui_with_layout(vec2(w_forn, ALTO), esq, |ui| {
                                        ui.set_min_width(w_forn);
                                        if ui.checkbox(&mut f, "").on_hover_text(DICA_FORNECEDOR).changed() {
                                            self.fornecedor.insert(k.clone(), f);
                                        }
                                    });
                                }
                            });
                            let y = ui.cursor().min.y.max(topo + ALTO);
                            let r = ui.max_rect();
                            ui.painter().hline(
                                r.left()..=r.right(),
                                y - 1.0,
                                Stroke::new(1.0, visual::tema().linha),
                            );
                        }
                    });
            });
        if gravar {
            self.gravar_contrapartidas();
        }
    }

    /// Grava no cadastro todas as linhas com conta (ou Ignorar) e relê: a tela volta só com o que falta.
    fn gravar_contrapartidas(&mut self) {
        let (Some(cfg), Some(banco)) = (self.cfg.clone(), self.banco_atual()) else {
            return;
        };
        let (mut feitas, mut erros) = (Vec::new(), Vec::new());
        for x in self.grupos_pendentes() {
            let k = chave_grupo(&x);
            let conta = if self.ignorar.contains(&k) {
                IGNORAR.to_string()
            } else {
                norm(self.para.get(&k).map_or("", |c| c.as_str()))
            };
            if conta.is_empty() {
                continue;
            }
            let (quem, r) = match x.ed.ofx {
                Some(entrada) => {
                    let t = self
                        .textos
                        .get(&k)
                        .cloned()
                        .unwrap_or_else(|| x.ed.texto.clone());
                    (
                        format!(
                            "{} com \"{}\" no extrato",
                            if entrada { "entrada" } else { "saída" },
                            norm(&t)
                        ),
                        cfg.arquivo_para_gravar(&banco)
                            .and_then(|a| gravar_regra_ofx(a, &t, entrada, &x.ed.texto, &conta))
                            .map(|_| onde_gravou(&banco, banco.proprio.is_none())),
                    )
                }
                None => (
                    if x.ed.nome.is_empty() {
                        x.ed.historico.clone()
                    } else {
                        format!("{} | {}", x.ed.historico, x.ed.nome)
                    },
                    cfg.gravar(
                        &banco,
                        &x.ed.historico,
                        &x.ed.nome,
                        &conta,
                        self.fornecedor.get(&k).copied(),
                        Some(x.entrada),
                    )
                    .map(|comum| onde_gravou(&banco, comum)),
                ),
            };
            match r {
                Ok(onde) => {
                    feitas.push(format!("  {quem} -> {conta}{onde}"));
                    self.para.remove(&k);
                    self.textos.remove(&k);
                    self.ignorar.remove(&k);
                    self.fornecedor.remove(&k);
                }
                Err(e) => erros.push(format!("{quem}: {e}")),
            }
        }
        if !feitas.is_empty() {
            self.escrever(&format!(
                "{} contrapartida(s) gravada(s) no cadastro:\n{}",
                feitas.len(),
                feitas.join("\n")
            ));
            self.ler_cadastro();
            self.processar();
        }
        if !erros.is_empty() {
            self.aviso = Some(format!(
                "Não consegui gravar no cadastro:\n{}",
                erros.join("\n")
            ));
        }
    }

    // ------------------------------------------------------------ contas cadastradas

    /// Relê as contas do arquivo da empresa e limpa o que foi digitado.
    fn ler_contas_cadastradas(&mut self) {
        self.cad_para.clear();
        self.cad_apagar.clear();
        let (Some(cfg), Some(banco)) = (&self.cfg, self.banco_atual()) else {
            self.cad.clear();
            return;
        };
        match cfg.contas_cadastradas(&banco) {
            Ok(mut v) => {
                mais_novas_primeiro(&mut v);
                self.cad = v;
            }
            Err(e) => {
                self.cad.clear();
                self.aviso = Some(format!("Não consegui ler o cadastro:\n{e}"));
            }
        }
    }

    /// Para quem vale a conta gravada com o banco escolhido, para dizer na tela.
    fn onde_vale(&self) -> String {
        match self.banco_atual() {
            Some(b) if b.desconto => {
                "Contas do desconto de duplicatas: valem só para os fundos, não para os bancos."
                    .into()
            }
            Some(b) if b.proprio.is_some() => {
                format!(
                    "Vale só para o {} e os próximos meses dele; conta de fornecedor vale para todos os bancos.",
                    b.banco
                )
            }
            _ => "Vale para todos os bancos e os próximos meses.".into(),
        }
    }

    /// Linhas com conta nova (diferente da de hoje) ou marcadas para apagar.
    fn cad_mudancas(&self) -> usize {
        self.cad
            .iter()
            .filter(|r| {
                let k = chave_regra(r);
                self.cad_apagar.contains(&k)
                    || self
                        .cad_para
                        .get(&k)
                        .is_some_and(|c| !norm(c).is_empty() && norm(c) != r.conta)
            })
            .count()
    }

    /// Os textos do extrato que entram com esse histórico (regras do OFX do banco), para mostrar na linha.
    fn textos_do_extrato(&self, historico: &str) -> String {
        self.cfg
            .as_ref()
            .zip(self.banco_atual())
            .map(|(c, b)| {
                c.regras_ofx(&b)
                    .iter()
                    .filter(|o| o.chave == historico)
                    .flat_map(|o| o.textos.iter().cloned())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    }

    /// Tela "Contas cadastradas" (pedido do escritório, 14/12/2026): todas as contrapartidas gravadas no cadastro
    /// da empresa, com busca; a conta nova em "Nova conta" ou "Apagar", e Gravar grava tudo de uma vez.
    fn contas_cadastradas(&mut self, ui: &mut Ui, altura: f32) {
        if self.cfg.is_none() {
            aviso(ui, "Abra pela Central, na empresa.", Tom::Erro);
            return;
        }
        if self.cad.is_empty() {
            aviso(
                ui,
                "Nenhuma contrapartida cadastrada ainda. Elas entram pelo passo 2 (Contrapartidas).",
                Tom::Info,
            );
            return;
        }
        let mut gravar = false;
        let hoje = chrono::Local::now().date_naive();
        let dias = |r: &Regra| cadastrada_em(r).map(|q| (hoje - q.date()).num_days());
        let ofx = match (&self.cfg, self.banco_atual()) {
            (Some(c), Some(b)) => c.regras_ofx(&b).to_vec(),
            _ => Vec::new(),
        };
        let lancs = self.res.as_ref().map_or(&[][..], |r| &r.lancs);
        let busca = norm(&self.cad_busca);
        // a data e a busca valem para as contagens das abas; o lado escolhe a aba
        let achadas: Vec<(Regra, (bool, bool))> = self
            .cad
            .iter()
            .filter(|r| match self.cad_desde {
                Desde::Sempre => true,
                Desde::Semana => dias(r).is_some_and(|d| d < 7),
                Desde::Hoje => dias(r).is_some_and(|d| d < 1),
            })
            .filter(|r| {
                busca.is_empty()
                    || norm(&format!(
                        "{} {} {} {}",
                        r.historico,
                        r.nome,
                        r.conta,
                        self.textos_do_extrato(&r.historico)
                    ))
                    .contains(&busca)
            })
            .map(|r| (r.clone(), lados(r, &ofx, lancs)))
            .collect();
        let n_cred = achadas.iter().filter(|(_, l)| l.0).count();
        let n_deb = achadas.iter().filter(|(_, l)| l.1).count();
        let sem_lado = achadas.iter().filter(|(_, l)| !l.0 && !l.1).count();
        let mudancas = self.cad_mudancas();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.set_min_height(36.0);
            abas(
                ui,
                &[
                    (Lado::Todas, format!("Todas ({})", achadas.len())),
                    (Lado::Credito, format!("Crédito · entradas ({n_cred})")),
                    (Lado::Debito, format!("Débito · saídas ({n_deb})")),
                ],
                &mut self.cad_lado,
            );
            rotulo(ui, "Buscar");
            campo(ui, &mut self.cad_busca, 260.0, false);
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.set_min_height(36.0);
            rotulo(ui, "Cadastradas");
            abas(
                ui,
                &[
                    (Desde::Sempre, "Em qualquer data".to_string()),
                    (Desde::Semana, "Nos últimos 7 dias".to_string()),
                    (Desde::Hoje, "Só hoje".to_string()),
                ],
                &mut self.cad_desde,
            );
            if mudancas > 0 {
                selo_tom(ui, &format!("{mudancas} por gravar"), Tom::Atencao);
            }
        });
        ui.add_space(6.0);
        let vale = self.onde_vale();
        nota(ui, &format!("As últimas cadastradas aparecem primeiro. Digite a conta certa em \"Nova conta\" (ou marque Apagar) e clique em Gravar. {vale} IGNORAR tira do TXT; apagar faz o lançamento voltar para o passo 2 sem conta."));
        if self.cad_lado != Lado::Todas && sem_lado > 0 {
            nota(
                ui,
                &format!("{sem_lado} conta(s) antiga(s) sem lado conhecido aparecem só em Todas."),
            );
        }
        ui.add_space(8.0);
        let linhas: Vec<(Regra, (bool, bool))> = achadas
            .into_iter()
            .filter(|(_, l)| match self.cad_lado {
                Lado::Todas => true,
                Lado::Credito => l.0,
                Lado::Debito => l.1,
            })
            .collect();
        const ALTO: f32 = 40.0;
        let (w_quando, w_lado, w_atual, w_nova, w_sit, w_apagar) =
            (92.0, 100.0, 84.0, 110.0, 160.0, 56.0);
        let plano = self.cfg.as_ref().and_then(|c| c.plano.clone());
        let banco = self.banco_atual();
        Frame::NONE
            .fill(tema().elevado)
            .corner_radius(14)
            .inner_margin(Margin::symmetric(14, 10))
            .shadow(sombra())
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.x = 12.0;
                let w_de = (ui.available_width() - (w_quando + w_lado + w_atual + w_nova + w_sit + w_apagar) - 6.0 * 12.0)
                    .max(220.0);
                let colunas = [
                    ("Cadastrada", w_quando),
                    ("De", w_de),
                    ("Lado", w_lado),
                    ("Conta atual", w_atual),
                    ("Nova conta", w_nova),
                    ("", w_sit),
                    ("Apagar", w_apagar),
                ];
                let faixa = egui::Rect::from_min_size(
                    ui.cursor().min - vec2(6.0, 2.0),
                    vec2(ui.available_width() + 12.0, 28.0),
                );
                ui.painter().rect_filled(faixa, 8.0, tema().painel);
                ui.horizontal(|ui| {
                    for (t, w) in colunas {
                        ui.allocate_ui_with_layout(
                            vec2(w, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_min_width(w);
                                ui.label(RichText::new(t).font(fonte("legenda_m")).color(tema().apagado));
                            },
                        );
                    }
                });
                ui.add_space(4.0);
                if linhas.is_empty() {
                    ui.add_space(8.0);
                    nota(ui, "Nenhuma conta com esses filtros.");
                    ui.add_space(8.0);
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt("contas cadastradas")
                    .max_height(altura)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (r, (cred, deb)) in &linhas {
                            let k = chave_regra(r);
                            let topo = ui.cursor().min.y;
                            let extrato = self.textos_do_extrato(&r.historico);
                            ui.horizontal(|ui| {
                                ui.set_min_height(ALTO);
                                let esq = Layout::left_to_right(Align::Center);
                                ui.allocate_ui_with_layout(vec2(w_quando, ALTO), esq, |ui| {
                                    ui.set_min_width(w_quando);
                                    ui.label(
                                        RichText::new(quando(r, hoje))
                                            .font(fonte("legenda"))
                                            .color(tema().apagado),
                                    );
                                });
                                ui.allocate_ui_with_layout(vec2(w_de, ALTO), esq, |ui| {
                                    ui.set_min_width(w_de);
                                    let mut quem = if r.nome.is_empty() {
                                        r.historico.clone()
                                    } else {
                                        format!("{} | {}", r.historico, r.nome)
                                    };
                                    if !extrato.is_empty() {
                                        quem.push_str(&format!("  (extrato: {extrato})"));
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(quem).font(fonte("corpo_m")).color(tema().tinta),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.allocate_ui_with_layout(vec2(w_lado, ALTO), esq, |ui| {
                                    ui.set_min_width(w_lado);
                                    let t = match (cred, deb) {
                                        (true, true) => "Crédito e débito",
                                        (true, false) => "Crédito",
                                        (false, true) => "Débito",
                                        (false, false) => "",
                                    };
                                    ui.label(
                                        RichText::new(t).font(fonte("legenda")).color(tema().apagado),
                                    );
                                });
                                ui.allocate_ui_with_layout(vec2(w_atual, ALTO), esq, |ui| {
                                    ui.set_min_width(w_atual);
                                    ui.label(
                                        RichText::new(&r.conta).font(fonte("corpo")).color(tema().tinta),
                                    );
                                });
                                let apagar = self.cad_apagar.contains(&k);
                                ui.allocate_ui_with_layout(vec2(w_nova, ALTO), esq, |ui| {
                                    ui.set_min_width(w_nova);
                                    let c = self.cad_para.entry(k.clone()).or_default();
                                    let resp =
                                        ui.add_enabled_ui(!apagar, |ui| campo(ui, c, w_nova - 8.0, false));
                                    if resp.inner.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                        gravar = true;
                                    }
                                });
                                ui.allocate_ui_with_layout(vec2(w_sit, ALTO), esq, |ui| {
                                    ui.set_min_width(w_sit);
                                    let nova = norm(self.cad_para.get(&k).map_or("", |c| c.as_str()));
                                    let (t, cor) = if apagar {
                                        let comum = banco.as_ref().is_some_and(|b| Config::e_comum(b, r));
                                        let t = if comum { "vai apagar em todos os bancos" } else { "vai apagar" };
                                        (t.to_string(), tema().ambar_tinta)
                                    } else if nova.is_empty() || nova == r.conta {
                                        let comum = banco.as_ref().is_some_and(|b| Config::e_comum(b, r));
                                        let t = if comum { "todos os bancos" } else { "" };
                                        (t.to_string(), tema().apagado)
                                    } else if let Some(m) = conta_recusada(&nova, plano.as_ref()) {
                                        (m, tema().vermelho_tinta)
                                    } else {
                                        (format!("{} -> {nova}", r.conta), tema().info_tinta)
                                    };
                                    ui.add(
                                        egui::Label::new(RichText::new(t).font(fonte("legenda")).color(cor))
                                            .truncate(),
                                    );
                                });
                                ui.allocate_ui_with_layout(vec2(w_apagar, ALTO), esq, |ui| {
                                    ui.set_min_width(w_apagar);
                                    let mut a = apagar;
                                    if ui
                                        .checkbox(&mut a, "")
                                        .on_hover_text("Tira a regra do cadastro: o lançamento volta para o passo 2 sem conta")
                                        .changed()
                                    {
                                        if a {
                                            self.cad_apagar.insert(k.clone());
                                        } else {
                                            self.cad_apagar.remove(&k);
                                        }
                                    }
                                });
                            });
                            let y = ui.cursor().min.y.max(topo + ALTO);
                            let rr = ui.max_rect();
                            ui.painter().hline(
                                rr.left()..=rr.right(),
                                y - 1.0,
                                Stroke::new(1.0, visual::tema().linha),
                            );
                        }
                    });
            });
        if gravar {
            self.gravar_cadastro();
        }
    }

    /// Grava as contas novas e apaga as marcadas; conta fora do plano não vai (fica na tela com o motivo).
    fn gravar_cadastro(&mut self) {
        let (Some(cfg), Some(banco)) = (self.cfg.clone(), self.banco_atual()) else {
            return;
        };
        let (mut feitas, mut erros) = (Vec::new(), Vec::new());
        let mut falhas: HashSet<String> = HashSet::new();
        for r in self.cad.clone() {
            let k = chave_regra(&r);
            let quem = if r.nome.is_empty() {
                r.historico.clone()
            } else {
                format!("{} | {}", r.historico, r.nome)
            };
            let conta = if self.cad_apagar.contains(&k) {
                String::new()
            } else {
                let c = norm(self.cad_para.get(&k).map_or("", |c| c.as_str()));
                if c.is_empty() || c == r.conta {
                    continue;
                }
                if let Some(m) = conta_recusada(&c, cfg.plano.as_ref()) {
                    erros.push(format!("{quem}: {c} ({m})"));
                    falhas.insert(k);
                    continue;
                }
                c
            };
            let onde = |comum| onde_gravou(&banco, comum);
            match cfg.gravar(&banco, &r.historico, &r.nome, &conta, None, None) {
                Ok(comum) if conta.is_empty() => {
                    feitas.push(format!("  {quem}: {} apagada{}", r.conta, onde(comum)))
                }
                Ok(comum) => {
                    feitas.push(format!("  {quem}: {} -> {conta}{}", r.conta, onde(comum)))
                }
                Err(e) => {
                    erros.push(format!("{quem}: {e}"));
                    falhas.insert(k);
                }
            }
        }
        if !feitas.is_empty() {
            self.escrever(&format!(
                "{} conta(s) alterada(s) no cadastro:\n{}",
                feitas.len(),
                feitas.join("\n")
            ));
            self.ler_cadastro();
            if self.res.is_some() {
                self.processar();
            }
            // o que não foi gravado continua digitado na tela
            let pendentes: HashMap<String, String> = self
                .cad_para
                .drain()
                .filter(|(k, _)| falhas.contains(k))
                .collect();
            self.ler_contas_cadastradas();
            self.cad_para = pendentes;
        }
        if !erros.is_empty() {
            self.aviso = Some(format!(
                "Estas contas não foram gravadas:\n{}",
                erros.join("\n")
            ));
        }
    }

    fn marcar(&mut self, k: usize, ed: Editando) {
        self.marcada = Some(k);
        if self.editando.as_ref() != Some(&ed) {
            self.digitada = ed.conta.clone();
            self.digitada_fornecedor = None;
            self.digitado_texto = ed.texto.clone();
            self.digitado_hist = ed.texto.clone();
            self.editando = Some(ed);
        }
    }

    /// Itens da aba Conciliação (todos, ou só o que não bateu).
    fn itens_conc(&self) -> Vec<ItemConc> {
        let (Some(r), Some(o)) = (&self.res, &self.ofx) else {
            return Vec::new();
        };
        let mut v: Vec<(NaiveDate, ItemConc)> = Vec::new();
        for (j, c) in r.ofx.iter().enumerate() {
            let problema = matches!(c, ConcOfx::Gerado(_) | ConcOfx::ForaDoMes);
            if !self.so_problemas || problema {
                v.push((o.linhas[j].data, ItemConc::Ofx(j)));
            }
        }
        for (i, l) in r.lancs.iter().enumerate() {
            if matches!(l.origem, Origem::Ofx(_)) {
                continue;
            }
            let problema = l.conc == Conc::SemPar || l.nao_lancar;
            let mostrar = if self.so_problemas {
                problema
            } else {
                !matches!(l.conc, Conc::Igual(_))
            };
            if mostrar {
                v.push((l.data.unwrap_or(NaiveDate::MIN), ItemConc::Sistema(i)));
            }
        }
        v.sort_by_key(|(d, _)| *d);
        v.into_iter().map(|(_, i)| i).collect()
    }

    fn conciliacao(&mut self, ui: &mut Ui, altura: f32) {
        let (Some(r), Some(o)) = (self.res.clone(), self.ofx.clone()) else {
            aviso(
                ui,
                "Sem OFX: escolha o OFX do banco para conferir.",
                Tom::Atencao,
            );
            return;
        };
        ui.horizontal(|ui| {
            nota(ui, "Bate no mesmo dia e valor (ou soma do dia): conciliado. Só o OFX tem: vira lançamento. Só o sistema tem: vai assim mesmo, a não ser que marque Não lançar.");
        });
        ui.horizontal(|ui| {
            let mut so = self.so_problemas;
            if ui
                .checkbox(
                    &mut so,
                    RichText::new("Só o que não bateu").font(fonte("corpo")),
                )
                .changed()
            {
                self.so_problemas = so;
                self.marcada = None;
                self.editando = None;
            }
        });
        ui.add_space(4.0);
        let itens = self.itens_conc();
        let mut linhas: Vec<(Color32, [String; 6])> = Vec::new();
        for it in &itens {
            match *it {
                ItemConc::Ofx(j) => {
                    let x = &o.linhas[j];
                    let c = &r.ofx[j];
                    let (cor, conta) = match c {
                        ConcOfx::Gerado(i) if r.lancs[*i].nao_lancar => {
                            (tema().inativo, String::new())
                        }
                        ConcOfx::Gerado(i) => (
                            if r.lancs[*i].pendente() {
                                tema().vermelho_tinta
                            } else {
                                tema().info_tinta
                            },
                            r.lancs[*i].conta.clone(),
                        ),
                        ConcOfx::ForaDoMes => (tema().inativo, String::new()),
                        _ => (tema().positivo, String::new()),
                    };
                    linhas.push((
                        cor,
                        [
                            x.data.format("%d/%m/%Y").to_string(),
                            "OFX".into(),
                            dinheiro(x.valor),
                            x.memo.clone(),
                            conta,
                            texto_conc_ofx(c, &r.lancs),
                        ],
                    ));
                }
                ItemConc::Sistema(i) => {
                    let l = &r.lancs[i];
                    let cor = match l.conc {
                        Conc::SemPar => tema().ambar_tinta,
                        Conc::Fora => tema().inativo,
                        _ => tema().positivo,
                    };
                    let desc = if l.nome.is_empty() {
                        l.texto.clone()
                    } else {
                        format!("{} · {}", l.nome, l.historico)
                    };
                    linhas.push((
                        cor,
                        [
                            l.data.map(data_br).unwrap_or_default(),
                            "Sistema".into(),
                            dinheiro(l.valor()),
                            desc,
                            l.conta.clone(),
                            texto_conc(l, Some(&o)),
                        ],
                    ));
                }
            }
        }
        let vis: Vec<(Color32, bool, &[String])> = linhas
            .iter()
            .map(|(c, l)| (*c, false, l.as_slice()))
            .collect();
        let alto = (altura - 50.0).max(80.0);
        if let Some((k, _)) = tabela(
            ui,
            &self.id_tabela("conciliação da importação"),
            &[
                ("Data", 90.0, false),
                ("Origem", 70.0, false),
                ("Valor", 110.0, true),
                ("Descrição", 430.0, false),
                ("Conta", 80.0, false),
                ("Situação", 230.0, false),
            ],
            &vis,
            self.marcada,
            alto,
        ) {
            let ed = match itens[k] {
                ItemConc::Ofx(j) => match r.ofx[j] {
                    ConcOfx::Gerado(i) => Some(&r.lancs[i]),
                    _ => None,
                },
                ItemConc::Sistema(i) => Some(&r.lancs[i]),
            }
            .map(|l| editando_de(self.cfg.as_ref(), l));
            self.marcada = Some(k);
            match ed {
                Some(e) => self.marcar(k, e),
                None => self.editando = None,
            }
        }
        // "Não lançar" / "Lançar" do marcado
        let id = self
            .marcada
            .and_then(|k| itens.get(k))
            .and_then(|it| match *it {
                ItemConc::Ofx(j) => match r.ofx[j] {
                    ConcOfx::Gerado(i) => Some(r.lancs[i].id.clone()),
                    _ => None,
                },
                ItemConc::Sistema(i) => Some(r.lancs[i].id.clone()),
            });
        if let Some(id) = id {
            ui.add_space(6.0);
            let fora = self.nao_lancar.contains(&id);
            if ui
                .add(Botao::new(if fora {
                    "Lançar de novo"
                } else {
                    "Não lançar"
                }))
                .clicked()
            {
                self.alternar_nao_lancar(&id);
            }
        }
    }

    fn lancamentos(&mut self, ui: &mut Ui, altura: f32) {
        let Some(r) = self.res.clone() else { return };
        let linhas: Vec<(Color32, [String; 7])> = r
            .lancs
            .iter()
            .map(|l| {
                let cor = if l.pendente() {
                    tema().vermelho_tinta
                } else if !l.no_txt() {
                    tema().inativo
                } else if l.conc == Conc::DoOfx {
                    tema().info_tinta
                } else if l.conc == Conc::SemPar {
                    tema().ambar_tinta
                } else {
                    tema().tinta
                };
                (
                    cor,
                    [
                        l.data.map(data_br).unwrap_or_default(),
                        l.debito_conta.clone(),
                        l.credito_conta.clone(),
                        dinheiro(l.credito + l.debito),
                        l.texto.clone(),
                        if l.nao_lancar {
                            "NÃO LANÇAR".into()
                        } else {
                            l.situacao.clone()
                        },
                        texto_conc(l, self.ofx.as_ref()),
                    ],
                )
            })
            .collect();
        let vis: Vec<(Color32, bool, &[String])> = linhas
            .iter()
            .map(|(c, l)| (*c, false, l.as_slice()))
            .collect();
        if let Some((k, _)) = tabela(
            ui,
            &self.id_tabela("lançamentos da importação"),
            &[
                ("Data", 90.0, false),
                ("Débito", 70.0, false),
                ("Crédito", 70.0, false),
                ("Valor", 110.0, true),
                ("Histórico", 480.0, false),
                ("Situação", 130.0, false),
                ("Conferência", 180.0, false),
            ],
            &vis,
            self.marcada,
            altura,
        ) {
            let ed = editando_de(self.cfg.as_ref(), &r.lancs[k]);
            self.marcar(k, ed);
        }
    }

    /// Painel para trocar a conta da linha marcada (grava no cadastro).
    fn editor(&mut self, ui: &mut Ui) {
        let Some(ed) = self.editando.clone() else {
            return;
        };
        ui.add_space(12.0);
        let mut salvar = false;
        if let Some(entrada) = ed.ofx {
            cartao(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "Contrapartida do que só o extrato tem ({})",
                        if entrada {
                            "entrada: o banco a débito, a contrapartida a crédito"
                        } else {
                            "saída: a contrapartida a débito, o banco a crédito"
                        }
                    ))
                    .font(fonte("corpo_m"))
                    .color(tema().tinta),
                );
                ui.add_space(6.0);
                // 330 = a conta, o botão e os vãos: numa coluna estreita os textos encolhem
                let textos = (ui.available_width() - 330.0).max(220.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    campo_rotulado(ui, "Texto do extrato (contém)", |ui| {
                        campo(
                            ui,
                            &mut self.digitado_texto,
                            (textos * 0.54).min(300.0),
                            false,
                        );
                    });
                    campo_rotulado(ui, "Histórico no TXT", |ui| {
                        campo(
                            ui,
                            &mut self.digitado_hist,
                            (textos * 0.46).min(260.0),
                            false,
                        );
                    });
                    campo_rotulado(ui, "Conta", |ui| {
                        let r = campo(ui, &mut self.digitada, 100.0, false);
                        if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            salvar = true;
                        }
                    });
                    campo_rotulado(ui, " ", |ui| {
                        if ui
                            .add(Botao::new("Salvar contrapartida").estilo(Estilo::Primario))
                            .clicked()
                        {
                            salvar = true;
                        }
                    });
                });
                ui.add_space(4.0);
                let vale = self.onde_vale();
                nota(ui, &format!("Fica no cadastro. {vale} Todo lançamento do extrato com esse texto (só entradas ou só saídas) entra com esse histórico e essa conta. Encurte o texto para a parte que se repete (ex.: TARIFA)."));
            });
        } else {
            cartao(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let quem = if ed.nome.is_empty() {
                    ed.historico.clone()
                } else {
                    format!("{} | {}", ed.historico, ed.nome)
                };
                let quem = RichText::new(quem)
                    .font(fonte("corpo_m"))
                    .color(tema().tinta);
                // na coluna estreita (o dia aberto), o nome fica em cima da conta
                let largo = ui.available_width() >= 900.0;
                if !largo {
                    ui.add(egui::Label::new(quem.clone()).truncate());
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if largo {
                        ui.label(quem);
                    }
                    rotulo(ui, "Conta");
                    let r = campo(ui, &mut self.digitada, 110.0, false);
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        salvar = true;
                    }
                    if ui.add(Botao::new("Salvar conta")).clicked() {
                        salvar = true;
                    }
                    for atalho in [IGNORAR, JA_LANCADO] {
                        if ui
                            .add(Botao::new(atalho).estilo(Estilo::Fantasma))
                            .clicked()
                        {
                            self.digitada = atalho.into();
                            salvar = true;
                        }
                    }
                    let fornecedor =
                        self.cfg
                            .as_ref()
                            .zip(self.banco_atual())
                            .and_then(|(c, b)| {
                                c.de_fornecedor(
                                    &b,
                                    &ed.nome,
                                    &self.digitada,
                                    self.digitada_fornecedor,
                                )
                            });
                    if let Some(mut f) = fornecedor {
                        if ui
                            .checkbox(&mut f, "Fornecedor")
                            .on_hover_text(DICA_FORNECEDOR)
                            .changed()
                        {
                            self.digitada_fornecedor = Some(f);
                        }
                    }
                });
                ui.add_space(4.0);
                let vale = self.onde_vale();
                nota(ui, &format!("{vale} IGNORAR tira do TXT e da conferência; JA LANCADO fica fora do TXT mas conta na conferência (ex.: transferência que já saiu pelo outro banco). Para tirar um lançamento só, use \"Tirar do TXT\" no dia."));
            });
        }
        if salvar {
            self.salvar_conta();
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        if let Some(texto) = self.aviso.clone() {
            if modal(
                ctx,
                "aviso da importação",
                "Importação de Extrato",
                &texto,
                &["OK"],
            )
            .is_some()
            {
                self.aviso = None;
            }
        }
        if let Some((txts, pasta, pergunta)) = self.confirmar.take() {
            match modal(
                ctx,
                "gerar o TXT da importação",
                "Gerar TXT",
                &pergunta,
                &["Gerar", "Cancelar"],
            ) {
                Some(0) => self.gravar(&txts, &pasta),
                Some(_) => {}
                None => self.confirmar = Some((txts, pasta, pergunta)),
            }
        }
    }
}

impl Automacao for ImportacaoExtrato {
    fn ui(&mut self, ui: &mut Ui) {
        self.conferir_bancos(ui.ctx());
        self.topo(ui);
        ui.add_space(12.0);
        self.passos(ui);
        ui.add_space(12.0);
        match self.passo {
            Passo::Arquivos => self.passo_arquivos(ui),
            Passo::Contrapartidas => {
                let resumo = self.resumo();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (t, tom) in &resumo {
                        selo_tom(ui, t, *tom);
                    }
                });
                ui.add_space(8.0);
                let alto = (ui.available_height() - 150.0).max(120.0);
                self.contrapartidas(ui, alto);
            }
            Passo::Cadastro => {
                let alto = (ui.available_height() - 150.0).max(120.0);
                self.contas_cadastradas(ui, alto);
            }
            Passo::Conciliacao => {
                self.abas_ui(ui);
                ui.add_space(10.0);
                let livre = ui.available_height();
                let alto = (livre
                    - if self.editando.is_some() {
                        if self.editando.as_ref().is_some_and(|e| e.ofx.is_some()) {
                            190.0
                        } else {
                            140.0
                        }
                    } else {
                        30.0
                    })
                .max(120.0);
                match self.aba {
                    Aba::Pendencias | Aba::Conciliacao => self.conciliacao(ui, alto),
                    Aba::Lancamentos => self.lancamentos(ui, alto),
                    Aba::Dias => self.dias(ui),
                    Aba::Registro => secao(
                        ui,
                        "Registro",
                        "",
                        |_| {},
                        |ui| registro(ui, "registro da importação", &self.registro, alto - 70.0),
                    ),
                }
                if self.aba != Aba::Registro && self.aba != Aba::Dias {
                    self.editor(ui);
                }
            }
        }
        self.gravar_obs(ui.ctx());
        self.janelas(ui.ctx());
    }
}

/// Fechar a aba com o cursor ainda na observação não pode perder o texto.
impl Drop for ImportacaoExtrato {
    fn drop(&mut self) {
        self.gravar_obs_ja();
    }
}

#[cfg(windows)]
fn escolher(pasta: &str, titulo: &str, ext: &[&str]) -> Option<String> {
    let mut d = rfd::FileDialog::new()
        .set_title(titulo)
        .add_filter("Arquivo", ext)
        .add_filter("Todos", &["*"]);
    if Path::new(pasta).is_dir() {
        d = d.set_directory(pasta);
    }
    d.pick_file().map(|p| p.display().to_string())
}

#[cfg(not(windows))]
fn escolher(_pasta: &str, _titulo: &str, _ext: &[&str]) -> Option<String> {
    None
}

/// Ordena os dias da aba Dias pela coluna clicada (0 data, 1 OFX, 2 sistema + OFX, 3 diferença); empate pela data.
fn ordenar_dias(dias: &mut [&Dia], ordem: Ordem) {
    let Some((c, crescente)) = ordem else { return };
    dias.sort_by(|a, b| {
        let chave = |d: &Dia| match c {
            1 => d.ofx,
            2 => d.sistema,
            3 => d.diferenca(),
            _ => 0.0,
        };
        let o = chave(a)
            .partial_cmp(&chave(b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.data.cmp(&b.data));
        if crescente {
            o
        } else {
            o.reverse()
        }
    });
}
