//! Tela da Revisão do Balancete, numa aba da Central nativa, como a do `.py`: balancete do mês e do mês anterior
//! (PDF ou o Excel do Domínio, com "Ver texto"), Revisar, Exportar CSV, Editar regras, filtros, e as abas Apontamentos, Bancos (duplo
//! clique = saldo do extrato), Contas do balancete e Registro.

use super::{
    aviso_competencia, carregar_regras, competencia, gravar_csv, grupos_do_filtro, ler_balancete,
    ler_numero, linhas_apontamentos, linhas_bancos, linhas_contas, linhas_csv, nome_csv,
    particularidades, regras_com_padrao, regras_da_empresa, resumo, revisar, salvar_regras,
    texto_cabecalho, texto_extrato, texto_lido, texto_revisao, Apontamento, Balancete, SEV,
};
use crate::comum::tela::{
    abas, cabecalho, campo, campo_rotulado, combo, divisor, entrada, modal, nota, registro, rotulo,
    secao, tabela, LinhaTabela,
};
use crate::Automacao;
use eframe::egui::{self, vec2, Align, Color32, Layout, RichText, ScrollArea, TextEdit, Ui};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use visual::{fonte, tema, Botao, Estilo};

fn cor(tag: &str) -> Color32 {
    match tag {
        "ERRO" => tema().vermelho_tinta,
        "ATENÇÃO" => tema().ambar_tinta,
        "INFO" => tema().info_tinta,
        "ok" => tema().positivo,
        _ => tema().tinta,
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Aba {
    Apontamentos,
    Bancos,
    Contas,
    Registro,
}

/// O que está aberto por cima da aba.
enum Janela {
    Aviso(String, String),
    Texto(String, String),
    Extrato {
        codigo: String,
        pergunta: String,
        valor: String,
    },
    Regras {
        titulo: String,
        texto: String,
        confirmar: bool,
    },
}

pub struct Revisao {
    pasta_regras: PathBuf,
    pasta: String,
    /// regras do cadastro e o arquivo das particularidades da empresa
    cad: Option<(Value, PathBuf)>,
    pedida: Option<String>,
    base: PathBuf,
    regras: Value,
    bal: Option<Balancete>,
    anterior: Option<Balancete>,
    texto_bal: String,
    texto_ant: String,
    cab: String,
    extratos: BTreeMap<String, f64>,
    /// de onde vieram os saldos do extrato preenchidos sozinhos (a conciliação em lote), para a nota da aba Bancos
    origem_extratos: String,
    aps: Vec<Apontamento>,
    filtro_sev: String,
    filtro_grp: String,
    grupos: Vec<String>,
    aba: Aba,
    log: String,
    janela: Option<Janela>,
    erro_regras: Option<String>,
}

impl Revisao {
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
            Some((r, _)) => regras_com_padrao(r),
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
            anterior: None,
            texto_bal: String::new(),
            texto_ant: String::new(),
            cab: String::new(),
            extratos: BTreeMap::new(),
            origem_extratos: String::new(),
            aps: Vec::new(),
            filtro_sev: "Todos".into(),
            filtro_grp: "Todos".into(),
            grupos: vec!["Todos".into()],
            aba: Aba::Apontamentos,
            log: String::new(),
            janela,
            erro_regras: None,
        }
    }

    fn registrar(&mut self, msg: &str) {
        self.log.push_str(msg);
        self.log.push('\n');
    }

    fn avisar(&mut self, titulo: &str, texto: impl Into<String>) {
        self.janela = Some(Janela::Aviso(titulo.into(), texto.into()));
    }

    /// Lê o balancete (PDF ou Excel); `None` (com o aviso) se não deu ou se não reconheceu nenhuma conta.
    fn ler(&mut self, p: &str) -> Option<Balancete> {
        match ler_balancete(p) {
            Ok(bal) if bal.contas.is_empty() => {
                self.avisar(
                    "Atenção",
                    "Nenhuma conta reconhecida no balancete. Use 'Ver texto' e me mande o que aparece.",
                );
                None
            }
            Ok(bal) => {
                self.registrar(&texto_lido(p, &bal));
                Some(bal)
            }
            Err(e) => {
                self.avisar("Erro", format!("Não consegui ler o balancete:\n{e}"));
                None
            }
        }
    }

    fn abrir_balancete(&mut self, p: String) {
        let Some(bal) = self.ler(&p) else {
            return;
        };
        self.cab = texto_cabecalho(&bal);
        self.texto_bal = p.clone();
        self.extratos.clear();
        self.aps.clear();
        let aviso = aviso_competencia(&p, &bal);
        self.saldos_da_conciliacao(&bal);
        self.bal = Some(bal);
        self.revisar();
        if let Some(a) = aviso {
            self.registrar(&format!("ATENÇÃO: {a}"));
            self.avisar("Competência", a);
        }
    }

    /// Os saldos do extrato que a Conciliação Bancária em lote guardou para a empresa e a competência do
    /// balancete entram na aba Bancos sem digitar (o duplo clique continua trocando).
    fn saldos_da_conciliacao(&mut self, bal: &Balancete) {
        use crate::conciliacao::lote;
        self.origem_extratos.clear();
        let (Some(empresa), Some((m, a))) = (self.pedida.clone(), super::competencia(bal)) else {
            return;
        };
        let Some(arq) = lote::historico_da_raiz(&self.base) else {
            return;
        };
        let Ok(hist) = crate::comum::carregar_historico(&arq) else {
            return;
        };
        let comp = format!("{m:02}/{a}");
        let (saldos, quando) = lote::saldos_guardados(&hist, &empresa, &comp);
        if saldos.is_empty() {
            return;
        }
        let contas = super::contas_banco(bal, &self.regras);
        let (achados, sem_conta) = lote::extratos_no_balancete(&contas, &saldos);
        if achados.is_empty() && sem_conta.is_empty() {
            return;
        }
        self.origem_extratos = format!(
            "{} saldo(s) do extrato vindos da Conciliação Bancária ({quando})",
            achados.len()
        );
        self.registrar(&format!("{}.", self.origem_extratos));
        if !sem_conta.is_empty() {
            self.registrar(&format!(
                "Sem conta de banco no balancete para: {}",
                sem_conta.join(", ")
            ));
        }
        self.extratos = achados;
    }

    fn abrir_anterior(&mut self, p: String) {
        let Some(bal) = self.ler(&p) else {
            return;
        };
        self.texto_ant = p;
        self.anterior = Some(bal);
        if self.bal.is_some() {
            self.revisar();
        }
    }

    fn limpar_anterior(&mut self) {
        self.anterior = None;
        self.texto_ant.clear();
        if self.bal.is_some() {
            self.revisar();
        }
    }

    fn revisar(&mut self) {
        let Some(bal) = &self.bal else {
            self.avisar("Atenção", "Escolha o balancete primeiro.");
            return;
        };
        let mesma = self
            .anterior
            .as_ref()
            .is_some_and(|a| competencia(a) == competencia(bal));
        let comp = competencia(bal).and_then(|(m, a)| nucleo::fechamento::competencia_de(m, a));
        self.aps = revisar(bal, &self.regras, self.anterior.as_ref(), &self.extratos);
        self.grupos = grupos_do_filtro(&self.aps);
        if !self.grupos.contains(&self.filtro_grp) {
            self.filtro_grp = "Todos".into();
        }
        let msg = texto_revisao(&self.aps, self.anterior.is_some());
        self.registrar(&msg);
        // a tarefa do Mês fica com erro ou feita pelo resultado (a revisão não tem histórico próprio)
        let n = super::contagem(&self.aps);
        if let Some(e) = crate::comum::registrar_no_mes(
            &self.base,
            self.pedida.as_deref(),
            "revisao_balancete",
            comp,
            n[0],
            n[1],
            &self.texto_bal,
        ) {
            self.registrar(&e);
        }
        if mesma {
            self.avisar(
                "Atenção",
                "O balancete anterior é da mesma competência do atual.",
            );
        }
    }

    fn exportar(&mut self) {
        let Some(bal) = &self.bal else {
            self.avisar("Exportar", "Escolha o balancete primeiro.");
            return;
        };
        let Some(p) = salvar_como(&self.pasta, &nome_csv(bal)) else {
            return;
        };
        let linhas = linhas_csv(
            bal,
            self.anterior.as_ref(),
            &self.aps,
            &self.extratos,
            &self.regras,
        );
        match gravar_csv(&p, &linhas) {
            Ok(()) => self.registrar(&format!("Exportado: {p}")),
            Err(e) => self.avisar("Exportar", e),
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
        let texto = nucleo::json::texto(&dados).trim_end().to_string();
        self.janela = Some(Janela::Regras {
            titulo,
            texto,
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
                let pedida = self.pedida.clone().unwrap_or_default();
                if let Ok(Some(c)) = regras_da_empresa(&self.base, &pedida) {
                    self.regras = regras_com_padrao(&c.0);
                    self.cad = Some(c);
                }
            }
            None => {
                if novo.get("grupos").is_none() {
                    return Err("JSON inválido:\nfalta a chave 'grupos'".into());
                }
                self.regras = regras_com_padrao(&novo);
                salvar_regras(&self.pasta_regras, &self.regras)?;
            }
        }
        self.registrar("Regras salvas.");
        if self.bal.is_some() {
            self.revisar();
        }
        Ok(())
    }

    fn informar_extrato(&mut self, codigo: &str, s: &str) {
        if s.trim().is_empty() {
            self.extratos.remove(codigo);
        } else {
            match ler_numero(s) {
                Some(v) => {
                    self.extratos.insert(codigo.to_string(), v);
                }
                None => {
                    self.avisar("Erro", format!("Valor inválido: {s}"));
                    return;
                }
            }
        }
        self.revisar();
    }

    fn topo(&mut self, ui: &mut Ui) {
        let sub = self.pedida.clone().unwrap_or_else(|| "-".into());
        let (mut revisar, mut exportar, mut regras) = (false, false, false);
        cabecalho(ui, "Revisão do Balancete", &sub, |ui| {
            revisar = ui
                .add(Botao::new("Revisar").estilo(Estilo::Primario))
                .clicked();
            exportar = ui.add(Botao::new("Exportar CSV")).clicked();
            regras = ui.add(Botao::new("Editar regras")).clicked();
        });
        if revisar {
            self.revisar();
        }
        if exportar {
            self.exportar();
        }
        if regras {
            self.editar_regras();
        }
    }

    /// Cartão de entrada: o balancete do mês e o do mês anterior (campo, Escolher..., Ver texto).
    fn arquivos(&mut self, ui: &mut Ui) {
        let mut acao: Option<(&str, String)> = None;
        entrada(ui, |ui| {
            for (i, (rot, chave)) in [
                ("Balancete do mês (PDF ou Excel)", "bal"),
                ("Mês anterior (opcional)", "ant"),
            ]
            .into_iter()
            .enumerate()
            {
                if i == 1 {
                    divisor(ui);
                }
                campo_rotulado(ui, rot, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let texto = if chave == "bal" {
                            &mut self.texto_bal
                        } else {
                            &mut self.texto_ant
                        };
                        let w = (ui.available_width() - 310.0).clamp(240.0, 720.0);
                        let r = campo(ui, texto, w, false);
                        if r.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && !texto.trim().is_empty()
                        {
                            acao = Some((chave, texto.trim().to_string()));
                        }
                        if cfg!(windows) && ui.add(Botao::new("Escolher...")).clicked() {
                            let titulo = if chave == "bal" {
                                "Balancete do mês (PDF ou Excel)"
                            } else {
                                "Balancete do mês ANTERIOR (PDF ou Excel)"
                            };
                            if let Some(p) = escolher_pdf(&self.pasta, titulo) {
                                acao = Some((chave, p));
                            }
                        }
                        if ui.add(Botao::new("Ver texto")).clicked() {
                            acao = Some((
                                if chave == "bal" { "ver_bal" } else { "ver_ant" },
                                String::new(),
                            ));
                        }
                        if i == 1 && ui.add(Botao::new("Limpar")).clicked() {
                            acao = Some(("limpar", String::new()));
                        }
                    });
                    if i == 0 && !self.cab.is_empty() {
                        nota(ui, &self.cab);
                    }
                });
            }
        });
        let Some((chave, p)) = acao else {
            return;
        };
        if matches!(chave, "bal" | "ant") {
            if let Some(pai) = Path::new(&p).parent().filter(|x| !x.as_os_str().is_empty()) {
                self.pasta = pai.display().to_string();
            }
        }
        match chave {
            "bal" => self.abrir_balancete(p),
            "ant" => self.abrir_anterior(p),
            "limpar" => self.limpar_anterior(),
            ver => {
                let bal = if ver == "ver_bal" {
                    &self.bal
                } else {
                    &self.anterior
                };
                match bal {
                    Some(b) => {
                        self.janela = Some(Janela::Texto(
                            format!("Texto do balancete – {}", crate::caminho::nome(&b.caminho)),
                            b.texto.clone(),
                        ))
                    }
                    None => self.avisar("Ver texto", "Escolha o balancete primeiro."),
                }
            }
        }
    }

    fn abas(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let itens = [
                (Aba::Apontamentos, "Apontamentos".to_string()),
                (Aba::Bancos, "Bancos".to_string()),
                (Aba::Contas, "Contas do balancete".to_string()),
                (Aba::Registro, "Registro".to_string()),
            ];
            abas(ui, &itens, &mut self.aba);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                match self.aba {
                    Aba::Apontamentos => {
                        let grp = self.filtro_grp.clone();
                        combo(ui, "filtro de grupo", &grp, 200.0, |ui| {
                            for g in &self.grupos {
                                ui.selectable_value(&mut self.filtro_grp, g.clone(), g);
                            }
                        });
                        let sev = self.filtro_sev.clone();
                        combo(ui, "filtro de gravidade", &sev, 110.0, |ui| {
                            for s in std::iter::once("Todos").chain(SEV) {
                                ui.selectable_value(&mut self.filtro_sev, s.to_string(), s);
                            }
                        });
                        rotulo(ui, "Mostrar");
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(resumo(&self.aps))
                                .font(fonte("corpo_m"))
                                .color(tema().tinta),
                        );
                    }
                    Aba::Bancos if self.origem_extratos.is_empty() => {
                        nota(ui, "duplo clique num banco = saldo do extrato")
                    }
                    Aba::Bancos => nota(
                        ui,
                        &format!(
                            "{} · duplo clique num banco = saldo do extrato",
                            self.origem_extratos
                        ),
                    ),
                    _ => {}
                }
            });
        });
        ui.add_space(10.0);
        let altura = (ui.available_height() - 40.0).max(160.0);
        match self.aba {
            Aba::Apontamentos => {
                let linhas = linhas_apontamentos(&self.aps, &self.filtro_sev, &self.filtro_grp);
                let ls: Vec<LinhaTabela> = linhas
                    .iter()
                    .map(|(t, v)| (cor(t), false, &v[..]))
                    .collect();
                tabela(
                    ui,
                    "apontamentos do balancete",
                    &[
                        ("Gravidade", 75.0, false),
                        ("Grupo", 130.0, false),
                        ("Conta", 260.0, false),
                        ("Classificação", 115.0, false),
                        ("Valor", 100.0, true),
                        ("Problema", 360.0, false),
                        ("O que conferir", 380.0, false),
                    ],
                    &ls,
                    None,
                    altura,
                );
            }
            Aba::Bancos => {
                let Some(bal) = &self.bal else {
                    return;
                };
                let linhas = linhas_bancos(bal, &self.regras, &self.extratos);
                let ls: Vec<LinhaTabela> = linhas
                    .iter()
                    .map(|(_, t, v)| (cor(t), false, &v[..]))
                    .collect();
                let r = tabela(
                    ui,
                    "bancos do balancete",
                    &[
                        ("Código", 60.0, false),
                        ("Conta", 340.0, false),
                        ("Saldo anterior", 120.0, true),
                        ("Débito", 120.0, true),
                        ("Crédito", 120.0, true),
                        ("Saldo atual", 120.0, true),
                        ("Extrato", 120.0, true),
                        ("Diferença", 110.0, true),
                    ],
                    &ls,
                    None,
                    altura,
                );
                if let Some((k, true)) = r {
                    let cod = linhas[k].0.clone();
                    if let Some(c) = bal.contas.iter().find(|c| c.codigo == cod) {
                        let (pergunta, valor) = texto_extrato(c, self.extratos.get(&cod).copied());
                        self.janela = Some(Janela::Extrato {
                            codigo: cod,
                            pergunta,
                            valor,
                        });
                    }
                }
            }
            Aba::Contas => {
                let Some(bal) = &self.bal else {
                    return;
                };
                let linhas = linhas_contas(bal, &self.regras);
                let ls: Vec<LinhaTabela> = linhas
                    .iter()
                    .map(|(t, v)| (tema().tinta, t == "sint", &v[..]))
                    .collect();
                tabela(
                    ui,
                    "contas do balancete",
                    &[
                        ("Código", 60.0, false),
                        ("Classificação", 120.0, false),
                        ("Conta", 320.0, false),
                        ("Grupo", 130.0, false),
                        ("Saldo anterior", 120.0, true),
                        ("Débito", 110.0, true),
                        ("Crédito", 110.0, true),
                        ("Saldo atual", 120.0, true),
                    ],
                    &ls,
                    None,
                    altura,
                );
            }
            Aba::Registro => secao(
                ui,
                "Registro",
                "",
                |_| {},
                |ui| registro(ui, "registro do balancete", &self.log, altura - 70.0),
            ),
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        let Some(j) = self.janela.take() else {
            return;
        };
        match j {
            Janela::Aviso(t, x) => {
                if modal(ctx, "aviso do balancete", &t, &x, &["OK"]).is_none() {
                    self.janela = Some(Janela::Aviso(t, x));
                }
            }
            Janela::Texto(titulo, texto) => {
                let mut aberta = true;
                egui::Window::new(&titulo)
                    .open(&mut aberta)
                    .default_size(vec2(1000.0, 650.0))
                    .show(ctx, |ui| {
                        ScrollArea::both()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(&texto).font(fonte("texto")))
                                        .extend(),
                                );
                            });
                    });
                if aberta {
                    self.janela = Some(Janela::Texto(titulo, texto));
                }
            }
            Janela::Extrato {
                codigo,
                pergunta,
                mut valor,
            } => {
                let mut fim = None;
                egui::Modal::new(egui::Id::unique("saldo do extrato")).show(ctx, |ui| {
                    ui.set_max_width(460.0);
                    ui.label(
                        RichText::new("Saldo do extrato")
                            .font(fonte("nav"))
                            .color(tema().tinta),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(&pergunta)
                            .font(fonte("corpo"))
                            .color(tema().tinta),
                    );
                    ui.add_space(8.0);
                    let r = campo(ui, &mut valor, 200.0, true);
                    r.request_focus();
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.add(Botao::new("OK").estilo(Estilo::Primario)).clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::Enter))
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
                match fim {
                    Some(true) => self.informar_extrato(&codigo, &valor),
                    Some(false) => {}
                    None => {
                        self.janela = Some(Janela::Extrato {
                            codigo,
                            pergunta,
                            valor,
                        })
                    }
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
                    .default_size(vec2(850.0, 650.0))
                    .show(ctx, |ui| {
                        if cad {
                            ui.label(
                                RichText::new(
                                    "Só o que difere das regras gerais (cadastro/geral/revisao_balancete.json). \
                                     Cruzamento com o mesmo \"id\" troca o geral; \"desligar\": [ids] tira um cruzamento geral.",
                                )
                                .font(fonte("legenda"))
                                .color(tema().apagado),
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
                        "restaurar regras",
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
                            self.janela = Some(Janela::Regras {
                                titulo,
                                texto,
                                confirmar,
                            });
                            // o erro por cima, sem perder o que foi digitado: volta para as regras depois
                            self.erro_regras = Some(e);
                            return;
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
}

impl Automacao for Revisao {
    fn ui(&mut self, ui: &mut Ui) {
        self.topo(ui);
        ui.add_space(16.0);
        self.arquivos(ui);
        ui.add_space(16.0);
        self.abas(ui);
        let ctx = ui.ctx().clone();
        self.janelas(&ctx);
        if let Some(e) = self.erro_regras.clone() {
            if modal(&ctx, "erro nas regras", "Erro", &e, &["OK"]).is_some() {
                self.erro_regras = None;
            }
        }
    }
}

#[cfg(windows)]
fn escolher_pdf(pasta: &str, titulo: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(titulo)
        .add_filter("PDF ou Excel", &["pdf", "xls", "xlsx"])
        .add_filter("Todos", &["*"])
        .set_directory(pasta)
        .pick_file()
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
fn escolher_pdf(_pasta: &str, _titulo: &str) -> Option<String> {
    None
}

/// Fora do Windows não há a janela de salvar: grava na pasta atual.
#[cfg(not(windows))]
fn salvar_como(pasta: &str, nome: &str) -> Option<String> {
    Some(crate::caminho::juntar(pasta, &[nome]))
}
