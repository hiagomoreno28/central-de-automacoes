//! Tela da Conferência da Folha, numa aba da Central nativa, como a do `.py`: balancete (PDF, com "Ver texto"), uma
//! linha por tipo de relatório da folha (Adicionar..., Ver texto, Limpar; vários PDFs do mesmo tipo são somados),
//! "Abrir pasta da competência...", Conferir, Exportar CSV, Editar regras e as abas Conferência, Contas do balancete
//! (duplo clique = nova conferência) e Registro. No "Ver texto" de um relatório, "Criar valor" a partir do texto
//! selecionado.

use super::{
    aviso_competencias, carregar_regras, classificar, competencia, conferir, gravar_csv,
    itens_valores, ler_balancete, ler_pdf, linhas_contas, linhas_csv, linhas_resultado,
    linhas_valores, nome_csv, nome_valor, nova_conferencia, particularidades, regras_da_empresa,
    resumo, salvar_regras, texto_cabecalho, texto_linha, texto_ver, valor_novo, valores, Linha,
};
use crate::balancete::Balancete;
use crate::comum::tela::{
    abas, cabecalho, campo, campo_rotulado, divisor, entrada, linha_arquivo, modal, nota, registro,
    rotulo, secao, tabela, LinhaTabela, Tom, COR_ATENCAO as AVISO, COR_ERRO as ERRO,
    COR_OK as POSITIVO,
};
use crate::Automacao;
use eframe::egui::{self, vec2, Align, Color32, Layout, RichText, ScrollArea, TextEdit, Ui};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use visual::{fonte, Botao, Estilo, APAGADO, TINTA};

fn cor(tag: &str) -> Color32 {
    match tag {
        "ok" => POSITIVO,
        "erro" => ERRO,
        "aviso" => AVISO,
        _ => TINTA,
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Aba {
    Conferencia,
    Contas,
    Registro,
}

/// O que está aberto por cima da aba.
enum Janela {
    Aviso(String, String),
    /// texto de um PDF; com `tipo`, o "Criar valor" (rótulo selecionado, nome, coluna, linha)
    Texto {
        titulo: String,
        texto: String,
        tipo: Option<String>,
        rotulo: String,
        nome: String,
        coluna: String,
        linha: String,
    },
    ConfirmarValor {
        nome: String,
        cfg: Value,
        texto: String,
        /// a linha do Registro depois de salvar
        registro: String,
    },
    Nova {
        conta: usize,
        lado: String,
        formula: String,
        nomes: Vec<String>,
        itens: Vec<String>,
    },
    Regras {
        titulo: String,
        texto: String,
        confirmar: bool,
    },
}

/// Os PDFs de um tipo de relatório: (caminho, texto), na ordem em que entraram.
type Relatorio = (String, Vec<(String, String)>);

pub struct Conferencia {
    pasta_regras: PathBuf,
    pasta: String,
    /// regras do cadastro e o arquivo das particularidades da empresa
    cad: Option<(Value, PathBuf)>,
    pedida: Option<String>,
    base: PathBuf,
    regras: Value,
    bal: Option<Balancete>,
    texto_bal: String,
    cab: String,
    rels: Vec<Relatorio>,
    resultado: Vec<Linha>,
    resumo: String,
    aba: Aba,
    log: String,
    janela: Option<Janela>,
    erro: Option<(String, String)>,
}

impl Conferencia {
    /// `base` = pasta da automação (o `regras.json` sem cadastro); `pedida` = empresa da Central.
    pub fn new(base: &Path, pedida: Option<&str>) -> Self {
        let mut janela = None;
        let mut cad = None;
        if let Some(p) = pedida {
            match regras_da_empresa(base, p) {
                Ok(c) => cad = c,
                Err(e) => {
                    janela = Some(Janela::Aviso(
                        "Cadastro".into(),
                        format!("Erro no cadastro/ (usei o regras.json):\n{e}"),
                    ))
                }
            }
        }
        let regras = match &cad {
            Some((r, _)) => r.clone(),
            None => carregar_regras(base).unwrap_or_else(|e| {
                janela = Some(Janela::Aviso("Regras".into(), e));
                super::padrao()
            }),
        };
        Self {
            pasta_regras: base.to_path_buf(),
            pasta: std::env::var("USERPROFILE")
                .or_else(|_| std::env::var("HOME"))
                .unwrap_or_default(),
            cad,
            pedida: pedida.map(String::from),
            base: base.to_path_buf(),
            regras,
            bal: None,
            texto_bal: String::new(),
            cab: String::new(),
            rels: Vec::new(),
            resultado: Vec::new(),
            resumo: String::new(),
            aba: Aba::Conferencia,
            log: String::new(),
            janela,
            erro: None,
        }
    }

    fn registrar(&mut self, msg: &str) {
        self.log.push_str(msg);
        self.log.push('\n');
    }

    fn avisar(&mut self, titulo: &str, texto: impl Into<String>) {
        self.janela = Some(Janela::Aviso(titulo.into(), texto.into()));
    }

    fn tipos(&self) -> Vec<String> {
        self.regras
            .get("relatorios")
            .and_then(Value::as_object)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Os textos de cada tipo (o `self.textos` do `.py`).
    fn textos(&self) -> Vec<(String, Vec<String>)> {
        self.rels
            .iter()
            .map(|(t, ps)| (t.clone(), ps.iter().map(|x| x.1.clone()).collect()))
            .collect()
    }

    /// Os caminhos de cada tipo (o `self.arquivos` do `.py`).
    fn arquivos(&self) -> Vec<(String, Vec<String>)> {
        self.rels
            .iter()
            .map(|(t, ps)| (t.clone(), ps.iter().map(|x| x.0.clone()).collect()))
            .collect()
    }

    /// Lê o balancete e/ou os relatórios [(tipo, caminho)]. Relatório que já está na linha não é lido de novo.
    fn carregar(&mut self, bal: Option<String>, rels: Vec<(String, String)>) {
        let tipos = self.tipos();
        let mut erros = Vec::new();
        if let Some(p) = bal {
            match ler_balancete(&p) {
                Ok(b) => self.balancete_lido(&p, b),
                Err(e) => erros.push(format!("{}: {e}", crate::caminho::nome(&p))),
            }
        }
        for (t, p) in rels {
            let ja = self
                .rels
                .iter()
                .any(|(x, ps)| *x == t && ps.iter().any(|q| q.0 == p));
            if !tipos.contains(&t) || ja {
                continue;
            }
            match ler_pdf(&p) {
                Ok(texto) => {
                    match self.rels.iter_mut().find(|(x, _)| *x == t) {
                        Some((_, ps)) => ps.push((p.clone(), texto)),
                        None => self.rels.push((t.clone(), vec![(p.clone(), texto)])),
                    }
                    self.registrar(&format!("{t}: + {p}"));
                }
                Err(e) => erros.push(format!("{}: {e}", crate::caminho::nome(&p))),
            }
        }
        if !erros.is_empty() {
            self.avisar("Erro", format!("Não consegui ler:\n{}", erros.join("\n")));
        }
    }

    fn balancete_lido(&mut self, p: &str, bal: Balancete) {
        self.texto_bal = p.to_string();
        self.cab = texto_cabecalho(&bal);
        self.registrar(&format!(
            "Balancete: {} – {} contas lidas",
            crate::caminho::nome(p),
            bal.contas.len()
        ));
        if bal.contas.is_empty() {
            self.avisar(
                "Atenção",
                "Nenhuma conta reconhecida no balancete. Use 'Ver texto' e me mande o que aparece.",
            );
        }
        self.bal = Some(bal);
    }

    fn classificar(&mut self, ps: &[String]) {
        let (bal, rels, nao) = classificar(ps, &self.regras, self.bal.is_some());
        for p in nao {
            self.registrar(&format!(
                "Não identifiquei o tipo de: {p} (use 'Adicionar...' na linha certa)"
            ));
        }
        self.carregar(bal, rels);
    }

    /// Lê todos os PDFs da pasta e das subpastas (ex.: FOLHA\MATRIZ e FOLHA\AGROLAR).
    fn abrir_pasta(&mut self, d: String) {
        self.pasta = d.clone();
        self.rels.clear();
        let mut todos = Vec::new();
        crate::comum::arquivos(Path::new(&d), "", &mut todos);
        let pdf = |n: &str| {
            if cfg!(windows) {
                n.to_lowercase().ends_with(".pdf")
            } else {
                n.ends_with(".pdf")
            }
        };
        // a ordem do `sorted(Path(d).rglob("*.pdf"))`: pedaço a pedaço do caminho (no Windows sem diferenciar
        // maiúsculas)
        let mut ps: Vec<(Vec<String>, String)> = todos
            .into_iter()
            .filter(|(c, _)| pdf(c))
            .map(|(c, r)| {
                let chave = r
                    .split(['/', '\\'])
                    .map(|x| {
                        if cfg!(windows) {
                            x.to_lowercase()
                        } else {
                            x.to_string()
                        }
                    })
                    .collect();
                (chave, crate::caminho::normal(&c))
            })
            .collect();
        ps.sort();
        let ps: Vec<String> = ps.into_iter().map(|x| x.1).collect();
        self.registrar(&format!("Pasta {d}: {} PDF(s)", ps.len()));
        self.classificar(&ps);
    }

    fn conferir(&mut self) {
        let Some(bal) = &self.bal else {
            self.avisar("Atenção", "Escolha o balancete primeiro.");
            return;
        };
        let textos = self.textos();
        let aviso = aviso_competencias(&bal.texto, &textos);
        let comp = competencia(&bal.texto);
        let vals = valores(&self.regras, &textos, comp.as_deref());
        self.resultado = conferir(&bal.contas, &self.regras, &vals);
        if let Some(a) = &aviso {
            self.registrar(&format!("ATENÇÃO: {a}"));
        }
        for l in linhas_valores(&vals) {
            self.registrar(&l);
        }
        let (texto, reg) = resumo(&self.resultado);
        self.resumo = texto;
        self.registrar(&reg);
        // a tarefa do Mês fica com erro (divergente) ou feita pelo resultado
        let conta = |tag: &str| {
            self.resultado
                .iter()
                .filter(|l| super::tag_status(&l.status) == tag)
                .count()
        };
        let (erros, atencao) = (conta("erro"), conta("aviso"));
        let arquivo = self
            .bal
            .as_ref()
            .map(|b| b.caminho.clone())
            .unwrap_or_default();
        if let Some(e) = crate::comum::registrar_no_mes(
            &self.base,
            self.pedida.as_deref(),
            "conferencia_folha",
            comp,
            erros,
            atencao,
            &arquivo,
        ) {
            self.registrar(&e);
        }
        if let Some(a) = aviso {
            self.avisar("Competências diferentes", a);
        }
    }

    fn exportar(&mut self) {
        if self.resultado.is_empty() {
            self.avisar("Exportar", "Rode a conferência primeiro.");
            return;
        }
        let Some(p) = salvar_como(&self.pasta, &nome_csv(self.bal.as_ref())) else {
            return;
        };
        let linhas = linhas_csv(self.bal.as_ref(), &self.arquivos(), &self.resultado);
        match gravar_csv(&p, &linhas) {
            Ok(()) => self.registrar(&format!("Exportado: {p}")),
            Err(e) => self.avisar("Exportar", e),
        }
    }

    /// Aplica `funcao` e grava: no cadastro, só no arquivo da empresa; senão, no `regras.json`.
    fn gravar(&mut self, funcao: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
        match self.cad.clone() {
            Some((_, arq)) => {
                let mut dados = particularidades(&arq)?;
                if !dados.is_object() {
                    dados = json!({});
                }
                funcao(dados.as_object_mut().unwrap());
                nucleo::json::gravar(&arq, &dados)
                    .map_err(|e| format!("{}: {e}", arq.display()))?;
                self.recarregar_cadastro();
            }
            None => {
                if let Some(m) = self.regras.as_object_mut() {
                    funcao(m);
                }
                salvar_regras(&self.pasta_regras, &self.regras)?;
            }
        }
        Ok(())
    }

    fn recarregar_cadastro(&mut self) {
        let pedida = self.pedida.clone().unwrap_or_default();
        if let Ok(Some(c)) = regras_da_empresa(&self.base, &pedida) {
            self.regras = c.0.clone();
            self.cad = Some(c);
        }
    }

    fn editar_regras(&mut self) {
        let (titulo, dados) = match &self.cad {
            Some((_, arq)) => (
                format!(
                    "Particularidades de {} ({})",
                    self.pedida.as_deref().unwrap_or(""),
                    arq.display()
                ),
                match particularidades(arq) {
                    Ok(v) => v,
                    Err(e) => {
                        self.avisar("Regras", e);
                        return;
                    }
                },
            ),
            None => ("Regras (regras.json)".into(), self.regras.clone()),
        };
        self.janela = Some(Janela::Regras {
            titulo,
            texto: nucleo::json::texto(&dados).trim_end().to_string(),
            confirmar: false,
        });
    }

    /// Salvar do "Editar regras": `Err` = o texto da caixa de erro (a janela continua aberta).
    fn salvar_regras(&mut self, texto: &str) -> Result<(), String> {
        let novo: Value =
            serde_json::from_str(texto).map_err(|e| format!("JSON inválido:\n{e}"))?;
        if !novo.is_object() {
            return Err("JSON inválido:\nprecisa ser um objeto { ... }".into());
        }
        match &self.cad {
            Some((_, arq)) => {
                nucleo::json::gravar(arq, &novo).map_err(|e| format!("{}: {e}", arq.display()))?;
                self.recarregar_cadastro();
            }
            None => {
                for chave in ["relatorios", "valores", "conferencias"] {
                    if novo.get(chave).is_none() {
                        return Err(format!("JSON inválido:\nfalta a chave '{chave}'"));
                    }
                }
                self.regras = novo;
                salvar_regras(&self.pasta_regras, &self.regras)?;
            }
        }
        // os tipos que saíram das regras saem da tela
        let tipos = self.tipos();
        self.rels.retain(|(t, _)| tipos.contains(t));
        self.registrar("Regras salvas.");
        Ok(())
    }

    fn ver_texto(&mut self, tipo: Option<String>) {
        let texto = match &tipo {
            None => self
                .bal
                .as_ref()
                .map(|b| b.texto.clone())
                .unwrap_or_default(),
            Some(t) => self
                .rels
                .iter()
                .find(|(x, _)| x == t)
                .map(|(_, ps)| {
                    let (a, ts): (Vec<String>, Vec<String>) = ps.iter().cloned().unzip();
                    texto_ver(&a, &ts)
                })
                .unwrap_or_default(),
        };
        if texto.is_empty() {
            self.avisar("Ver texto", "Escolha o PDF primeiro.");
            return;
        }
        self.janela = Some(Janela::Texto {
            titulo: format!("Texto do PDF – {}", tipo.as_deref().unwrap_or("Balancete")),
            texto,
            tipo,
            rotulo: String::new(),
            nome: String::new(),
            coluna: "1".into(),
            linha: "0".into(),
        });
    }

    fn nova(&mut self, k: usize) {
        let Some(bal) = &self.bal else {
            return;
        };
        let conta = &bal.contas[k];
        let comp = competencia(&bal.texto);
        let vals = valores(&self.regras, &self.textos(), comp.as_deref());
        let (nomes, itens) = itens_valores(&self.regras, &vals, conta);
        self.janela = Some(Janela::Nova {
            conta: k,
            lado: "credito".into(),
            formula: String::new(),
            nomes,
            itens,
        });
    }

    fn topo(&mut self, ui: &mut Ui) {
        let sub = self.pedida.clone().unwrap_or_else(|| "-".into());
        let (mut conferir, mut exportar, mut regras) = (false, false, false);
        cabecalho(ui, "Conferência da Folha", &sub, |ui| {
            conferir = ui
                .add(Botao::new("Conferir").estilo(Estilo::Primario))
                .clicked();
            exportar = ui.add(Botao::new("Exportar CSV")).clicked();
            regras = ui.add(Botao::new("Editar regras")).clicked();
        });
        if conferir {
            self.conferir();
        }
        if exportar {
            self.exportar();
        }
        if regras {
            self.editar_regras();
        }
    }

    /// Cartão de entrada: o balancete (campo, Escolher..., Ver texto) e uma linha por tipo de relatório.
    fn arquivos_ui(&mut self, ui: &mut Ui) {
        let mut acao: Option<(&str, String)> = None;
        entrada(ui, |ui| {
            campo_rotulado(ui, "Balancete (PDF)", |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let w = (ui.available_width() - 230.0).clamp(240.0, 720.0);
                    let r = campo(ui, &mut self.texto_bal, w, false);
                    if r.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !self.texto_bal.trim().is_empty()
                    {
                        acao = Some(("bal", self.texto_bal.trim().to_string()));
                    }
                    if cfg!(windows) && ui.add(Botao::new("Escolher...")).clicked() {
                        if let Some(p) = escolher_pdfs(&self.pasta, "Balancete em PDF", false).pop()
                        {
                            acao = Some(("bal", p));
                        }
                    }
                    if ui.add(Botao::new("Ver texto")).clicked() {
                        acao = Some(("ver", String::new()));
                    }
                });
                if !self.cab.is_empty() {
                    nota(ui, &self.cab);
                }
            });
            divisor(ui);
            ui.horizontal(|ui| {
                rotulo(ui, "Relatórios da folha (PDF)");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui.add(Botao::new("Limpar tudo")).clicked() {
                        acao = Some(("limpar_tudo", String::new()));
                    }
                    if cfg!(windows) {
                        if ui
                            .add(Botao::new("Selecionar vários relatórios..."))
                            .clicked()
                        {
                            acao = Some(("varios", String::new()));
                        }
                        if ui
                            .add(Botao::new("Abrir pasta da competência..."))
                            .clicked()
                        {
                            acao = Some(("pasta", String::new()));
                        }
                    }
                });
            });
            ui.add_space(4.0);
            let arquivos = self.arquivos();
            for tipo in self.tipos() {
                let ps = arquivos
                    .iter()
                    .find(|(t, _)| *t == tipo)
                    .map_or(&[][..], |(_, p)| &p[..]);
                let linha = texto_linha(ps, &self.pasta);
                let ok = match ps.len() {
                    1 => "1 PDF".to_string(),
                    n => format!("{n} PDFs"),
                };
                linha_arquivo(
                    ui,
                    &tipo,
                    250.0,
                    (!ps.is_empty()).then_some(linha.as_str()),
                    &ok,
                    "nenhum PDF",
                    Tom::Neutro,
                    |ui| {
                        if ui.add(Botao::new("Limpar").ativo(!ps.is_empty())).clicked() {
                            acao = Some(("limpar", tipo.clone()));
                        }
                        if ui.add(Botao::new("Ver texto")).clicked() {
                            acao = Some(("ver_rel", tipo.clone()));
                        }
                        if cfg!(windows) && ui.add(Botao::new("Adicionar...")).clicked() {
                            acao = Some(("adicionar", tipo.clone()));
                        }
                    },
                );
            }
        });
        let Some((chave, p)) = acao else {
            return;
        };
        match chave {
            "bal" => {
                if let Some(pai) = Path::new(&p).parent().filter(|x| !x.as_os_str().is_empty()) {
                    self.pasta = pai.display().to_string();
                }
                self.carregar(Some(p), Vec::new());
            }
            "ver" => self.ver_texto(None),
            "ver_rel" => self.ver_texto(Some(p)),
            "limpar" => self.rels.retain(|(t, _)| *t != p),
            "limpar_tudo" => self.rels.clear(),
            "pasta" => {
                if let Some(d) = escolher_pasta(&self.pasta) {
                    self.abrir_pasta(d);
                }
            }
            "varios" => {
                let ps = escolher_pdfs(&self.pasta, "Relatórios da folha (vários PDFs)", true);
                if let Some(pai) = ps.first().and_then(|p| Path::new(p).parent()) {
                    self.pasta = pai.display().to_string();
                }
                self.classificar(&ps);
            }
            _ => {
                let titulo = format!("PDF – {p} (pode escolher vários)");
                let ps = escolher_pdfs(&self.pasta, &titulo, true);
                if let Some(pai) = ps.first().and_then(|x| Path::new(x).parent()) {
                    self.pasta = pai.display().to_string();
                }
                self.carregar(None, ps.into_iter().map(|x| (p.clone(), x)).collect());
            }
        }
    }

    fn abas(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let itens = [
                (Aba::Conferencia, "Conferência".to_string()),
                (Aba::Contas, "Contas do balancete".to_string()),
                (Aba::Registro, "Registro".to_string()),
            ];
            abas(ui, &itens, &mut self.aba);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.aba == Aba::Contas {
                    nota(ui, "duplo clique numa conta = nova regra");
                } else {
                    ui.label(
                        RichText::new(&self.resumo)
                            .font(fonte("corpo_m"))
                            .color(TINTA),
                    );
                }
            });
        });
        ui.add_space(10.0);
        let altura = (ui.available_height() - 40.0).max(160.0);
        match self.aba {
            Aba::Conferencia => {
                let linhas = linhas_resultado(&self.resultado);
                let ls: Vec<LinhaTabela> = linhas
                    .iter()
                    .map(|(t, v)| (cor(t), false, &v[..]))
                    .collect();
                tabela(
                    ui,
                    "conferência da folha",
                    &[
                        ("Conta", 170.0, false),
                        ("Classificação", 110.0, false),
                        ("Lado", 80.0, false),
                        ("Balancete", 100.0, true),
                        ("Relatórios", 100.0, true),
                        ("Diferença", 90.0, true),
                        ("Status", 200.0, false),
                        ("Fórmula", 280.0, false),
                        ("Obs.", 320.0, false),
                    ],
                    &ls,
                    None,
                    altura,
                );
            }
            Aba::Contas => {
                let Some(bal) = &self.bal else {
                    return;
                };
                let linhas = linhas_contas(&bal.contas, &self.regras);
                let ls: Vec<LinhaTabela> = linhas
                    .iter()
                    .map(|(t, v)| (cor(t), t == "sint", &v[..]))
                    .collect();
                let r = tabela(
                    ui,
                    "contas do balancete da folha",
                    &[
                        ("Código", 60.0, false),
                        ("Classificação", 120.0, false),
                        ("Conta", 280.0, false),
                        ("Saldo anterior", 120.0, true),
                        ("Débito", 110.0, true),
                        ("Crédito", 110.0, true),
                        ("Saldo atual", 120.0, true),
                        ("Regras", 140.0, false),
                    ],
                    &ls,
                    None,
                    altura,
                );
                if let Some((k, true)) = r {
                    self.nova(k);
                }
            }
            Aba::Registro => secao(
                ui,
                "Registro",
                "",
                |_| {},
                |ui| {
                    registro(
                        ui,
                        "registro da conferência da folha",
                        &self.log,
                        altura - 70.0,
                    )
                },
            ),
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        let Some(j) = self.janela.take() else {
            return;
        };
        match j {
            Janela::Aviso(t, x) => {
                if modal(ctx, "aviso da conferência da folha", &t, &x, &["OK"]).is_none() {
                    self.janela = Some(Janela::Aviso(t, x));
                }
            }
            Janela::Texto {
                titulo,
                texto,
                tipo,
                mut rotulo,
                mut nome,
                mut coluna,
                mut linha,
            } => {
                let mut aberta = true;
                let mut criar = false;
                egui::Window::new(&titulo)
                    .open(&mut aberta)
                    .default_size(vec2(1000.0, 650.0))
                    .show(ctx, |ui| {
                        if tipo.is_some() {
                            ui.horizontal(|ui| {
                                crate::comum::tela::rotulo(ui, "Rótulo (selecione no texto):");
                                campo(ui, &mut rotulo, 260.0, false);
                                crate::comum::tela::rotulo(ui, "Nome:");
                                campo(ui, &mut nome, 140.0, false);
                                crate::comum::tela::rotulo(
                                    ui,
                                    "Nº depois do rótulo (1, 2, -1 = último):",
                                );
                                campo(ui, &mut coluna, 40.0, true);
                                crate::comum::tela::rotulo(ui, "Linha (0 = mesma, 1 = de baixo):");
                                campo(ui, &mut linha, 40.0, true);
                                if ui
                                    .add(Botao::new("Criar valor").estilo(Estilo::Primario))
                                    .clicked()
                                {
                                    criar = true;
                                }
                            });
                            ui.add_space(6.0);
                        }
                        ScrollArea::both()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let mut so_ler = texto.as_str();
                                let saida = TextEdit::multiline(&mut so_ler)
                                    .font(fonte("texto"))
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .show(ui);
                                if let Some(sel) = saida.cursor_range {
                                    let s = sel.slice_str(&texto).trim();
                                    if !s.is_empty() && !s.contains('\n') {
                                        rotulo = s.to_string();
                                    }
                                }
                            });
                    });
                if criar {
                    if let Some(t) = &tipo {
                        self.criar_valor(t, &rotulo, &nome, &coluna, &linha);
                    }
                }
                if aberta && self.janela.is_none() {
                    self.janela = Some(Janela::Texto {
                        titulo,
                        texto,
                        tipo,
                        rotulo,
                        nome,
                        coluna,
                        linha,
                    });
                }
            }
            Janela::ConfirmarValor {
                nome,
                cfg,
                texto,
                registro,
            } => match modal(ctx, "criar valor", "Criar valor", &texto, &["Sim", "Não"]) {
                Some(0) => {
                    let (n, c) = (nome.clone(), cfg.clone());
                    let r = self.gravar(move |r| {
                        let vs = r.entry("valores").or_insert_with(|| json!({}));
                        if let Some(m) = vs.as_object_mut() {
                            m.insert(n, c);
                        }
                    });
                    match r {
                        Ok(()) => self.registrar(&registro),
                        Err(e) => self.avisar("Erro", e),
                    }
                }
                Some(_) => {}
                None => {
                    self.janela = Some(Janela::ConfirmarValor {
                        nome,
                        cfg,
                        texto,
                        registro,
                    })
                }
            },
            Janela::Nova {
                conta,
                mut lado,
                mut formula,
                nomes,
                itens,
            } => {
                let Some(c) = self.bal.as_ref().and_then(|b| b.contas.get(conta)).cloned() else {
                    return;
                };
                let mut fim = None;
                egui::Modal::new(egui::Id::unique("nova conferência da folha")).show(ctx, |ui| {
                    ui.set_max_width(640.0);
                    ui.label(
                        RichText::new(format!("{}  ({})", c.descricao, c.classificacao))
                            .font(fonte("nav"))
                            .color(TINTA),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Débito {}    Crédito {}",
                            super::brl(Some(c.debito)),
                            super::brl(Some(c.credito))
                        ))
                        .font(fonte("corpo"))
                        .color(APAGADO),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        rotulo(ui, "Lado:");
                        egui::ComboBox::from_id_salt("lado da nova conferência")
                            .selected_text(RichText::new(&lado).font(fonte("corpo")))
                            .show_ui(ui, |ui| {
                                for l in ["credito", "debito", "c-d"] {
                                    ui.selectable_value(&mut lado, l.to_string(), l);
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        rotulo(ui, "Fórmula:");
                        campo(ui, &mut formula, 500.0, false);
                    });
                    ui.add_space(6.0);
                    rotulo(ui, "Valores disponíveis (clique para inserir):");
                    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for (n, item) in nomes.iter().zip(&itens) {
                            if ui
                                .selectable_label(false, RichText::new(item).font(fonte("texto")))
                                .clicked()
                            {
                                if !formula.trim().is_empty() {
                                    formula.push_str(" + ");
                                }
                                formula.push_str(n);
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(Botao::new("Salvar").estilo(Estilo::Primario))
                            .clicked()
                        {
                            fim = Some(true);
                        }
                        if ui.add(Botao::new("Cancelar")).clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::Escape))
                        {
                            fim = Some(false);
                        }
                    });
                });
                let manter = match fim {
                    Some(true) if formula.trim().is_empty() => true,
                    Some(true) => {
                        match nova_conferencia(
                            &c,
                            &lado,
                            &formula,
                            &self.regras,
                            &nomes,
                            self.cad.is_some(),
                        ) {
                            Ok(nova) => {
                                let r = self.gravar(move |r| {
                                    let cs = r.entry("conferencias").or_insert_with(|| json!([]));
                                    if let Some(a) = cs.as_array_mut() {
                                        a.push(nova);
                                    }
                                });
                                match r {
                                    Ok(()) => self.registrar(&format!(
                                        "Conferência criada: {} {lado} = {formula}",
                                        c.descricao
                                    )),
                                    Err(e) => self.avisar("Erro", e),
                                }
                                false
                            }
                            Err(e) => {
                                self.erro = Some(("Erro".into(), e));
                                true
                            }
                        }
                    }
                    Some(false) => false,
                    None => true,
                };
                if manter {
                    self.janela = Some(Janela::Nova {
                        conta,
                        lado,
                        formula,
                        nomes,
                        itens,
                    });
                }
            }
            Janela::Regras {
                titulo,
                mut texto,
                mut confirmar,
            } => {
                let mut aberta = true;
                let mut salvar = false;
                let cad = self.cad.is_some();
                egui::Window::new(&titulo)
                    .open(&mut aberta)
                    .default_size(vec2(800.0, 600.0))
                    .show(ctx, |ui| {
                        if cad {
                            ui.label(
                                RichText::new(
                                    "Só o que difere das regras gerais (cadastro/geral/conferencia_folha.json). \
                                     Conferência com o mesmo \"id\" troca a geral; \"desligar\": [ids] tira uma conferência geral.",
                                )
                                .font(fonte("legenda"))
                                .color(APAGADO),
                            );
                        }
                        ui.horizontal(|ui| {
                            if ui.add(Botao::new("Salvar").estilo(Estilo::Primario)).clicked() {
                                salvar = true;
                            }
                            let rot = if cad { "Só as regras gerais" } else { "Restaurar padrão" };
                            if ui.add(Botao::new(rot)).clicked() {
                                confirmar = true;
                            }
                        });
                        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            ui.add(
                                TextEdit::multiline(&mut texto)
                                    .font(fonte("texto"))
                                    .code_editor()
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    });
                if confirmar {
                    match modal(
                        ctx,
                        "restaurar regras da folha",
                        "Restaurar",
                        "Voltar às regras padrão? (as suas serão perdidas)",
                        &["Sim", "Não"],
                    ) {
                        Some(0) => {
                            texto = if cad {
                                "{}".into()
                            } else {
                                nucleo::json::texto(&super::padrao()).trim_end().to_string()
                            };
                            confirmar = false;
                        }
                        Some(_) => confirmar = false,
                        None => {}
                    }
                }
                if salvar {
                    match self.salvar_regras(&texto) {
                        Ok(()) => return,
                        Err(e) => {
                            // o erro por cima, sem perder o que foi digitado
                            self.erro = Some(("Erro".into(), e));
                        }
                    }
                }
                if aberta {
                    self.janela = Some(Janela::Regras {
                        titulo,
                        texto,
                        confirmar,
                    });
                }
            }
        }
    }

    fn criar_valor(&mut self, tipo: &str, rotulo: &str, nome: &str, coluna: &str, linha: &str) {
        let rotulo = rotulo.trim();
        if rotulo.is_empty() {
            self.erro = Some((
                "Criar valor".into(),
                "Selecione o texto do rótulo primeiro.".into(),
            ));
            return;
        }
        let nome = nome_valor(nome);
        if nome.is_empty() {
            self.erro = Some((
                "Criar valor".into(),
                "Dê um nome ao valor (sem espaços, ex.: fgts_folha).".into(),
            ));
            return;
        }
        let textos: Vec<String> = self
            .rels
            .iter()
            .find(|(t, _)| t == tipo)
            .map(|(_, ps)| ps.iter().map(|x| x.1.clone()).collect())
            .unwrap_or_default();
        let (cfg, v, detalhe) = valor_novo(
            tipo,
            rotulo,
            coluna.trim().parse().ok(),
            linha.trim().parse().ok().filter(|l: &i64| *l >= 0),
            &textos,
        );
        let mostrado = v.map_or("NÃO ACHEI".to_string(), |x| super::brl(Some(x)));
        self.janela = Some(Janela::ConfirmarValor {
            texto: format!("{nome} = {mostrado}\n({detalhe})\n\nSalvar este valor nas regras?"),
            registro: format!(
                "Valor criado: {nome} = {} ({tipo}, rótulo '{rotulo}')",
                super::brl(v)
            ),
            nome,
            cfg,
        });
    }
}

impl Automacao for Conferencia {
    fn ui(&mut self, ui: &mut Ui) {
        self.topo(ui);
        ui.add_space(16.0);
        self.arquivos_ui(ui);
        ui.add_space(16.0);
        self.abas(ui);
        let ctx = ui.ctx().clone();
        self.janelas(&ctx);
        if let Some((t, e)) = self.erro.clone() {
            if modal(&ctx, "erro da conferência da folha", &t, &e, &["OK"]).is_some() {
                self.erro = None;
            }
        }
    }
}

#[cfg(windows)]
fn escolher_pdfs(pasta: &str, titulo: &str, varios: bool) -> Vec<String> {
    let d = rfd::FileDialog::new()
        .set_title(titulo)
        .add_filter("PDF", &["pdf"])
        .add_filter("Todos", &["*"])
        .set_directory(pasta);
    let ps = if varios {
        d.pick_files().unwrap_or_default()
    } else {
        d.pick_file().into_iter().collect()
    };
    ps.into_iter().map(|p| p.display().to_string()).collect()
}

#[cfg(windows)]
fn escolher_pasta(pasta: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Pasta da competência (ex.: 09-2026\\FOLHA)")
        .set_directory(pasta)
        .pick_folder()
        .map(|p| p.display().to_string())
}

#[cfg(windows)]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("CSV (Excel)", &["csv"])
        .set_directory(pasta)
        .set_file_name(nome)
        .save_file()
        .map(|p| p.display().to_string())
}

#[cfg(not(windows))]
fn escolher_pdfs(_pasta: &str, _titulo: &str, _varios: bool) -> Vec<String> {
    Vec::new()
}

#[cfg(not(windows))]
fn escolher_pasta(_pasta: &str) -> Option<String> {
    None
}

/// Fora do Windows não há a janela de salvar: grava na pasta atual.
#[cfg(not(windows))]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    Some(crate::caminho::juntar(pasta, &[nome]))
}
