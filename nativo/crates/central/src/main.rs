//! Central de Automações nativa: o Mês (tela inicial, tarefas e prazos do fechamento), Empresas, a tela da
//! empresa e o cadastro
//! (`central_automacoes.py`, ESTILO.md); "Abrir" mostra a automação como mais uma tela da mesma janela, com o
//! menu lateral do lado e a automação no grupo "Abertas" dele enquanto estiver aberta (abas.rs). O painel
//! lateral fecha e abre deslizando (nativo/LEIAME.md).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // sem console no .exe

mod abas;
mod abrir;
mod brinde;
mod lateral;
mod telas;

use eframe::egui::{self, Frame, Key, Margin, Modifiers};
use nucleo::central::{self, Empresa};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use telas::analise::Qual;
use visual::tema;

const VERSAO: &str = env!("CARGO_PKG_VERSION");
/// Chave da aba do "Emitir balancete" (fora do catálogo: não é de uma empresa).
const ID_BALANCETE: &str = "emitir_balancete";
/// Chave da aba do "Fechar o mês em lote" (fora do catálogo: é de todas as empresas).
const ID_LOTE: &str = "fechar_mes";
const ID_APONTAMENTOS: &str = "apontamentos";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tela {
    /// o fechamento do mês (tela inicial)
    Mes,
    Empresas,
    /// índice em `empresas`
    Empresa(usize),
    /// Gargalos, Prazos ou Comparar
    Analise(telas::analise::Qual),
    Config,
}

/// O que fazer se a pessoa disser "Sim" num aviso.
#[derive(Clone)]
enum Acao {
    AbrirCfg,
}

/// Caixa de mensagem (o `messagebox` do Python): com `acao`, pergunta Sim/Não.
struct Aviso {
    titulo: String,
    texto: String,
    erro: bool,
    acao: Option<Acao>,
}

/// Automação aberta: um item do grupo "Abertas" do menu lateral.
struct Aberta {
    /// (id da automação, empresa)
    chave: (String, String),
    /// a tela da automação, uma página dentro da Central
    pagina: Box<dyn automacoes::Automacao>,
}

/// Deslize do painel lateral, como no Python: abre em 0,20 s e fecha em 0,15 s, desacelerando no fim.
const ABRIR_LATERAL: Duration = Duration::from_millis(200);
const FECHAR_LATERAL: Duration = Duration::from_millis(150);

/// Janela do "Validar cadastro".
struct Validacao {
    titulo: String,
    texto: String,
    erro: bool,
}

struct Central {
    base: Option<PathBuf>,
    cfg: Value,
    cat: Map<String, Value>,
    empresas: Vec<Empresa>,
    tela: Tela,
    /// competência do Mês (‹ › troca)
    competencia: String,
    /// as tarefas da competência, lidas ao entrar no Mês e de tempos em tempos
    mes: Option<telas::mes::Dados>,
    /// filtros e tarefa aberta no Mês
    mes_estado: telas::mes::Estado,
    /// a empresa aberta nas últimas competências (tela da empresa)
    historia: Option<telas::empresa::Historia>,
    /// a aba e o checklist abertos na tela de Empresas
    empresa_estado: telas::empresa::Estado,
    /// as últimas competências de todas as empresas (Gargalos, Prazos, Comparar)
    analise: Option<telas::analise::Meses>,
    /// a busca do Ctrl+K, quando aberta
    paleta: Option<telas::busca::Paleta>,
    busca: String,
    focar_busca: bool,
    /// automações abertas, na ordem em que foram abertas (o grupo "Abertas" do menu)
    abertas: Vec<Aberta>,
    /// a automação na frente; `None` = a tela da Central (`tela`)
    aba: Option<(String, String)>,
    avisos: Vec<Aviso>,
    /// o aviso curto embaixo da tela, com Desfazer
    brinde: Option<brinde::Brinde>,
    validacao: Option<Validacao>,
    /// a tela de cadastro aberta (Nova empresa ou Cadastro)
    ficha: Option<telas::cadastro::Ficha>,
    /// a cópia de segurança: a rodando, as que existem e a janela de restaurar
    copia: telas::copia::Estado,
    /// painel lateral com os nomes (o botão do topo fecha: só os ícones)
    lateral_aberta: bool,
    /// deslizando: quando começou e de que largura
    deslize: Option<(Instant, f32)>,
}

/// `central.log` ao lado do programa (o .exe não tem console).
fn log() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
        .join("central.log")
}

impl Central {
    fn new() -> Self {
        let mut c = Self {
            base: nucleo::raiz::achar(),
            cfg: serde_json::json!({"automacoes": {}, "empresas": []}),
            cat: central::padrao().clone(),
            empresas: Vec::new(),
            tela: Tela::Mes,
            competencia: central::competencia_do_dia(chrono::Local::now().date_naive()),
            mes: None,
            mes_estado: Default::default(),
            historia: None,
            empresa_estado: Default::default(),
            analise: None,
            paleta: None,
            busca: String::new(),
            focar_busca: true,
            abertas: Vec::new(),
            aba: None,
            avisos: Vec::new(),
            brinde: None,
            validacao: None,
            ficha: None,
            copia: Default::default(),
            lateral_aberta: true,
            deslize: None,
        };
        c.carregar();
        c
    }

    fn avisar(&mut self, titulo: &str, texto: impl Into<String>, erro: bool) {
        self.avisos.push(Aviso {
            titulo: titulo.into(),
            texto: texto.into(),
            erro,
            acao: None,
        });
    }

    fn perguntar(&mut self, titulo: &str, texto: impl Into<String>, acao: Acao) {
        self.avisos.push(Aviso {
            titulo: titulo.into(),
            texto: texto.into(),
            erro: false,
            acao: Some(acao),
        });
    }

    /// Texto do problema se a pasta das automações (raiz.txt) não está certa; None se está.
    fn problema_base(&self) -> Option<String> {
        let Some(base) = &self.base else {
            return Some("Não achei a pasta dos dados: falta o raiz.txt ao lado do programa ou ele aponta para uma pasta sem cadastro/geral.".into());
        };
        let tem = central::padrao()
            .values()
            .any(|a| central::pasta_da(base, a).is_dir());
        (!tem).then(|| {
            format!(
                "A pasta não tem as pastas das automações:\n{}",
                base.display()
            )
        })
    }

    fn cfg_arquivo(&self) -> Option<PathBuf> {
        self.base.as_ref().map(|b| b.join("central.json"))
    }

    /// Lê o central.json e o cadastro e refaz a lista; avisa em vez de fechar se algo estiver errado.
    fn carregar(&mut self) {
        if let Some(p) = self.problema_base() {
            self.avisar(
                "Central",
                format!("{p}\n\nRode o gerar_nativo.ps1 de novo ou corrija o raiz.txt."),
                true,
            );
            return;
        }
        let base = self.base.clone().expect("conferido em problema_base");
        match central::carregar_cfg(&base.join("central.json")) {
            Ok(cfg) => {
                self.cat = central::catalogo(&cfg);
                self.cfg = cfg;
            }
            Err(e) => {
                self.perguntar(
                    "Central",
                    format!("Erro no central.json:\n{e}\n\nAbrir o arquivo para corrigir? Depois clique em Recarregar."),
                    Acao::AbrirCfg,
                );
                return;
            }
        }
        let (do_cadastro, erros) = central::empresas_do_cadastro(&base, &self.cat);
        if !erros.is_empty() {
            let lista: Vec<String> = erros
                .iter()
                .map(|(p, e)| format!("{}: {e}", p.display()))
                .collect();
            self.avisar(
                "Central",
                format!(
                    "Erro no cadastro/ (estas empresas ficaram de fora):\n{}",
                    lista.join("\n")
                ),
                true,
            );
        }
        let nome_atual = match self.tela {
            Tela::Empresa(i) => self.empresas.get(i).map(|e| e.nome.clone()),
            Tela::Empresas | Tela::Mes | Tela::Analise(_) | Tela::Config => None,
        };
        self.mes = None;
        self.empresas =
            central::juntar_empresas(do_cadastro, central::empresas_do_central(&self.cfg));
        // recarregou com uma empresa aberta: continua nela (se ainda existir)
        if let Some(nome) = nome_atual {
            self.tela = match self.empresas.iter().position(|e| e.nome == nome) {
                Some(i) => Tela::Empresa(i),
                None => Tela::Empresas,
            };
        }
    }

    /// Vai para uma tela da Central; a automação que estava na frente continua aberta no menu.
    fn ir(&mut self, tela: Tela) {
        self.aba = None;
        if tela == Tela::Empresas {
            self.focar_busca = true;
        }
        if tela == Tela::Mes {
            self.mes = None; // relê ao entrar
        }
        self.tela = tela;
    }

    fn abrir_cfg(&mut self) {
        let Some(arq) = self.cfg_arquivo() else {
            return;
        };
        if let Err(e) = abrir::no_sistema(&arq) {
            self.avisar(
                "Central",
                format!(
                    "Não consegui abrir o central.json:\n{e}\n\n{}",
                    arq.display()
                ),
                true,
            );
        }
    }

    fn abrir_pasta(&mut self, pasta: &str) {
        if abrir::no_sistema(Path::new(pasta)).is_err() {
            self.avisar("Central", format!("Pasta não encontrada:\n{pasta}"), true);
        }
    }

    /// O que falta no cadastro: da empresa `emp` ou, sem ela, de todas.
    fn validar(&mut self, emp: Option<usize>) {
        let Some(base) = self.base.clone() else {
            return;
        };
        let cad = nucleo::cadastro::Cadastro::da_raiz(&base);
        let (todas, _) = cad.empresas();
        let lista: Vec<&nucleo::empresas::Empresa> = match emp {
            Some(i) => {
                let e = &self.empresas[i];
                let achada = e
                    .cadastro
                    .as_ref()
                    .and_then(|_| nucleo::cadastro::achar(&todas, &e.nome));
                match achada {
                    Some(a) => vec![a],
                    None => {
                        let nome = e.nome.clone();
                        self.avisar(
                            "Validar",
                            format!("{nome} ainda não está no cadastro/ (só no central.json)."),
                            false,
                        );
                        return;
                    }
                }
            }
            None => todas.iter().collect(),
        };
        match nucleo::cadastro::texto_validacao(&cad, &lista) {
            Ok((texto, erro)) => {
                let titulo = match lista.as_slice() {
                    [uma] => format!("Validar cadastro - {}", uma.nome),
                    _ => "Validar cadastro".into(),
                };
                self.validacao = Some(Validacao {
                    titulo,
                    texto,
                    erro,
                });
            }
            Err(e) => self.avisar("Validar", e.to_string(), true),
        }
    }

    /// "Abrir" de um cartão: já aberta, só mostra; senão abre a automação numa página da Central.
    fn executar(&mut self, aut_id: &str, emp: usize) {
        let chave = (aut_id.to_string(), self.empresas[emp].nome.clone());
        if self.abertas.iter().any(|a| a.chave == chave) {
            self.aba = Some(chave);
            return;
        }
        let Some(base) = self.base.clone() else {
            return;
        };
        match abrir::em_rust(&base, aut_id, &self.cat[aut_id], &self.empresas[emp]) {
            Ok(pagina) => {
                self.aba = Some(chave.clone());
                self.abertas.push(Aberta {
                    chave: chave.clone(),
                    pagina,
                });
                let quando = chrono::Local::now().naive_local();
                let hist = base.join("central_historico.json");
                if let Err(e) = central::registrar_uso(&hist, aut_id, &chave.1, quando) {
                    central::registrar_erro(
                        &log(),
                        &format!("Não gravei o central_historico.json: {e}"),
                    );
                }
            }
            Err(e) => self.avisar("Central", e, true),
        }
    }

    /// "Emitir balancete" do painel: uma aba só (sem empresa), com a pasta própria e a calibração da Folha.
    fn emitir_balancete(&mut self) {
        let chave = (ID_BALANCETE.to_string(), String::new());
        if !self.abertas.iter().any(|a| a.chave == chave) {
            let Some(base) = self.base.clone() else {
                return;
            };
            let folha = self.cat.get("folha").map(|a| central::pasta_da(&base, a));
            let pagina = automacoes::emitir_balancete::tela::EmitirBalancete::new(
                &base.join(automacoes::emitir_balancete::PASTA),
                folha.as_deref(),
            );
            self.abertas.push(Aberta {
                chave: chave.clone(),
                pagina: Box::new(pagina),
            });
        }
        self.aba = Some(chave);
    }

    /// "Fechar o mês em lote" do painel: uma aba só, com as automações ligadas de todas as empresas.
    fn fechar_mes(&mut self) {
        let chave = (ID_LOTE.to_string(), String::new());
        if !self.abertas.iter().any(|a| a.chave == chave) {
            let Some(base) = self.base.clone() else {
                return;
            };
            let alvos = automacoes::fechar_mes::alvos(&base, &self.empresas, &self.cat);
            self.abertas.push(Aberta {
                chave: chave.clone(),
                pagina: Box::new(automacoes::fechar_mes::tela::FecharMes::new(alvos)),
            });
        }
        self.aba = Some(chave);
    }

    /// "Apontamentos" do painel: uma aba só, com os erros e avisos de todas as empresas.
    fn apontamentos(&mut self) {
        let chave = (ID_APONTAMENTOS.to_string(), String::new());
        if !self.abertas.iter().any(|a| a.chave == chave) {
            let Some(base) = self.base.clone() else {
                return;
            };
            let alvos = automacoes::fechar_mes::alvos(&base, &self.empresas, &self.cat);
            self.abertas.push(Aberta {
                chave: chave.clone(),
                pagina: Box::new(automacoes::apontamentos::tela::Apontamentos::new(
                    base, alvos,
                )),
            });
        }
        self.aba = Some(chave);
    }

    fn usuario(&self) -> (String, String) {
        let u = self.cfg.get("usuario").filter(|u| u.is_object());
        let campo = |k: &str| {
            u.and_then(|u| u.get(k))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let nome = campo("nome").unwrap_or_else(|| {
            // como o .capitalize() do Python: primeira maiúscula, resto minúsculo
            let u = std::env::var("USERNAME")
                .or_else(|_| std::env::var("USER"))
                .unwrap_or_else(|_| "Usuário".into());
            let mut letras = u.chars();
            letras.next().map_or_else(String::new, |p| {
                p.to_uppercase()
                    .chain(letras.flat_map(char::to_lowercase))
                    .collect()
            })
        });
        let linha2 = campo("email").unwrap_or_else(|| format!("Central {VERSAO}"));
        (nome, linha2)
    }
}

/// A página da automação com a altura que sobra na janela, que ela divide entre as listas. O que não couber (janela
/// pequena) se alcança rolando.
fn na_janela(ui: &mut egui::Ui, chave: &(String, String), pagina: impl FnOnce(&mut egui::Ui)) {
    let livre = ui.available_rect_before_wrap();
    // a barra de rolagem fica na margem, sem cobrir os botões da direita
    let com_barra = livre.with_max_x(livre.right() + 14.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(com_barra), |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("página", chave))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let area = egui::Rect::from_min_size(ui.cursor().min, livre.size());
                ui.scope_builder(egui::UiBuilder::new().max_rect(area), pagina);
            });
    });
}

/// Ctrl e um número levam às telas do menu, na ordem dele.
const TELAS_DO_MENU: [(Key, Tela); 5] = [
    (Key::Num1, Tela::Mes),
    (Key::Num2, Tela::Empresas),
    (Key::Num3, Tela::Analise(Qual::Gargalos)),
    (Key::Num4, Tela::Analise(Qual::Prazos)),
    (Key::Num5, Tela::Analise(Qual::Comparar)),
];

impl Central {
    fn atalhos(&mut self, ctx: &egui::Context) {
        for (tecla, tela) in TELAS_DO_MENU {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, tecla)) {
                self.ir(tela);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma)) {
            self.ir(Tela::Config);
        }
    }

    /// Largura do painel lateral agora (no deslize, ease-out entre a de antes e a de destino).
    fn largura_lateral(&mut self, ctx: &egui::Context) -> f32 {
        let (fim, duracao) = if self.lateral_aberta {
            (lateral::LARGURA, ABRIR_LATERAL)
        } else {
            (lateral::LARGURA_FECHADA, FECHAR_LATERAL)
        };
        let Some((inicio, de)) = self.deslize else {
            return fim;
        };
        let linear = (inicio.elapsed().as_secs_f32() / duracao.as_secs_f32()).min(1.0);
        if linear >= 1.0 {
            self.deslize = None;
            return fim;
        }
        ctx.request_repaint();
        let t = 1.0 - (1.0 - linear).powi(3);
        de + (fim - de) * t
    }

    /// O botão do topo do painel: fecha (só os ícones) ou abre (com os nomes), deslizando.
    fn alternar_lateral(&mut self, agora: f32) {
        if self.deslize.is_some() {
            return;
        }
        self.lateral_aberta = !self.lateral_aberta;
        self.deslize = Some((Instant::now(), agora));
    }
}

impl eframe::App for Central {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        visual::acompanhar(ui.ctx());
        self.cuidar_da_copia(ui.ctx());
        let sem_janela = self.ficha.is_none()
            && self.validacao.is_none()
            && self.avisos.is_empty()
            && self.paleta.is_none()
            && !self.restaurando();
        visual::comecar_teclas(ui.ctx(), sem_janela);
        if sem_janela {
            self.atalhos(ui.ctx());
        }
        let (nome, linha2) = self.usuario();
        if self
            .aba
            .as_ref()
            .is_some_and(|c| !self.abertas.iter().any(|a| &a.chave == c))
        {
            self.aba = None;
        }
        let largura = self.largura_lateral(ui.ctx());
        // com o cadastro aberto, o resto espera (não abre outra ficha nem troca de tela por baixo)
        let livre = self.ficha.is_none();
        // menu à esquerda, de ponta a ponta; o conteúdo no mesmo fundo.
        // Ele fica também com uma automação na frente (05/12/2026): a automação é mais uma tela da janela, não
        // uma janela por cima; quem quiser espaço fecha o menu pelo botão do topo.
        self.garantir_mes();
        let itens = self.itens_abertas();
        {
            egui::Panel::left("lateral")
                .exact_size(largura)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE.fill(tema().principal))
                .show(ui, |ui| {
                    if !livre {
                        ui.disable();
                    }
                    let usuario = lateral::Usuario {
                        nome: &nome,
                        linha2: &linha2,
                    };
                    // deslizando ou aberto: o conteúdo com os nomes, cortado; fechado: só os ícones
                    let dentro = if self.lateral_aberta || self.deslize.is_some() {
                        lateral::LARGURA
                    } else {
                        lateral::LARGURA_FECHADA
                    };
                    let atual = self.aberta_na_frente().or(match self.tela {
                        Tela::Mes => Some(lateral::Atual::Mes),
                        Tela::Empresas | Tela::Empresa(_) => Some(lateral::Atual::Empresas),
                        Tela::Analise(q) => Some(lateral::Atual::Analise(q)),
                        Tela::Config => Some(lateral::Atual::Config),
                    });
                    let abertas: Vec<lateral::Aberta> = itens
                        .iter()
                        .map(|(nome, empresa)| lateral::Aberta { nome, empresa })
                        .collect();
                    let andamento = self.andamento();
                    let andamento = andamento.as_ref().map(|(c, f, t)| lateral::Andamento {
                        competencia: c,
                        feitas: *f,
                        total: *t,
                    });
                    match lateral::painel(
                        ui,
                        dentro,
                        &usuario,
                        self.empresas.len(),
                        atual,
                        andamento.as_ref(),
                        &abertas,
                    ) {
                        Some(lateral::Ir::Mes) => self.ir(Tela::Mes),
                        Some(lateral::Ir::Empresas) => self.ir(Tela::Empresas),
                        Some(lateral::Ir::Analise(q)) => self.ir(Tela::Analise(q)),
                        Some(lateral::Ir::Configuracoes) => self.ir(Tela::Config),
                        Some(lateral::Ir::EmitirBalancete) => self.emitir_balancete(),
                        Some(lateral::Ir::FecharMes) => self.fechar_mes(),
                        Some(lateral::Ir::Apontamentos) => self.apontamentos(),
                        Some(lateral::Ir::Tema) => {
                            let atual = ui.ctx().options(|o| o.theme_preference);
                            ui.ctx().set_theme(lateral::proximo_tema(atual));
                        }
                        Some(lateral::Ir::Buscar) => {
                            self.paleta = Some(telas::busca::Paleta::nova(ui.ctx()))
                        }
                        Some(lateral::Ir::Alternar) => self.alternar_lateral(largura),
                        Some(lateral::Ir::Aberta(i)) => self.mostrar_aberta(i),
                        Some(lateral::Ir::FecharAberta(i)) => self.fechar_aberta(i),
                        None => {}
                    }
                });
        }
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(tema().principal)
                    .inner_margin(Margin::same(0)),
            )
            .show(ui, |ui| {
                Frame::NONE
                    .fill(tema().principal)
                    .inner_margin(Margin::symmetric(28, 24))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        if !livre {
                            ui.disable();
                        }
                        // automação na frente: o caminho até ela e, se for de uma empresa, a faixa da tarefa do mês
                        if let Some((aut, emp)) = self.aba.clone() {
                            if self
                                .abertas
                                .iter()
                                .any(|a| a.chave == (aut.clone(), emp.clone()))
                            {
                                self.caminho_aberta(ui);
                                if self.aba.is_some() {
                                    self.faixa_tarefa(ui, &aut, &emp);
                                }
                            }
                        }
                        let pagina = self
                            .aba
                            .clone()
                            .and_then(|c| self.abertas.iter_mut().find(|a| a.chave == c));
                        if let Some(a) = pagina {
                            na_janela(ui, &a.chave, |ui| a.pagina.ui(ui));
                            // o "Abrir" de uma linha do Fechar o mês em lote
                            if let Some((empresa, aut)) = a.pagina.pedido_abrir() {
                                match self.empresas.iter().position(|e| e.nome == empresa) {
                                    Some(i) if self.cat.contains_key(&aut) => {
                                        self.executar(&aut, i)
                                    }
                                    _ => self.avisar(
                                        "Central",
                                        format!("Não achei {aut} de {empresa} no cadastro."),
                                        true,
                                    ),
                                }
                            }
                            return;
                        }
                        match self.tela {
                            Tela::Mes => self.tela_mes(ui),
                            Tela::Empresas => self.tela_empresas(ui, None),
                            Tela::Empresa(i) => self.tela_empresas(ui, Some(i)),
                            Tela::Analise(q) => self.tela_analise(ui, q),
                            Tela::Config => self.tela_config(ui),
                        }
                    });
            });
        // a ficha antes: o Esc que fecha um aviso não pode fechar a ficha também
        self.janela_ficha(ui.ctx());
        self.janelas_copia(ui.ctx());
        self.janelas(ui.ctx());
        self.mostrar_brinde(ui.ctx());
        if livre && self.avisos.is_empty() && !self.restaurando() {
            self.busca_global(ui.ctx());
        }
        visual::terminar_teclas(ui.ctx());
    }
}

fn main() -> eframe::Result {
    let opcoes = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("Central de Automações (nativa {VERSAO})"))
            .with_inner_size([1360.0, 820.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Central de Automacoes Nativa",
        opcoes,
        Box::new(|cc| {
            visual::aplicar(&cc.egui_ctx);
            Ok(Box::new(Central::new()))
        }),
    )
}
