//! O robô dos Relatórios da Folha: faz no Windows o que o pyautogui fazia (teclas, atalhos, digitação, mouse,
//! área de transferência, janela em primeiro plano, print de qualquer monitor) com os mesmos tempos: a pausa de
//! 0,48 s depois de cada comando (`pyautogui.PAUSE`), o "fail-safe" (mouse num canto da tela interrompe) e a
//! procura do ícone PDF pelo mesmo cálculo do OpenCV (`TM_CCOEFF_NORMED`, confiança 0,8). Fora do Windows os
//! comandos dão erro; a procura da imagem e o PNG valem em todo lugar (testados).

use super::{ler_calibracao, posicao, segundos, Falha, ALVOS, ALVOS_CALIBRAR, FATOR_ESPERA};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Espera depois de cada comando de teclado ou mouse (`pyautogui.PAUSE = 0.3 * FATOR_ESPERA`).
#[cfg(windows)]
const PAUSA: f64 = 0.3 * FATOR_ESPERA;
/// Confiança mínima da procura por imagem.
const CONFIANCA: f64 = 0.8;

fn dormir(s: f64) {
    if s > 0.0 {
        sleep(Duration::from_secs_f64(s));
    }
}

/// Imagem RGB (3 bytes por ponto, linha a linha).
#[derive(Clone, Debug, PartialEq)]
pub struct Imagem {
    pub largura: usize,
    pub altura: usize,
    pub rgb: Vec<u8>,
}

impl Imagem {
    /// Abre um PNG como RGB (o `Image.open(...).convert("RGB")`: a transparência é descartada).
    pub fn abrir(arq: &Path) -> Result<Imagem, String> {
        let erro = |e: &dyn std::fmt::Display| format!("{}: {e}", arq.display());
        let f = std::fs::File::open(arq).map_err(|e| erro(&e))?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(f));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut leitor = dec.read_info().map_err(|e| erro(&e))?;
        let mut buf = vec![0; leitor.output_buffer_size().unwrap_or(0)];
        let info = leitor.next_frame(&mut buf).map_err(|e| erro(&e))?;
        let (l, a) = (info.width as usize, info.height as usize);
        let por = match info.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Indexed => return Err(erro(&"PNG com paleta")),
        };
        let mut rgb = Vec::with_capacity(l * a * 3);
        for linha in buf[..info.buffer_size()].chunks(info.line_size) {
            for p in linha[..l * por].chunks(por) {
                if por <= 2 {
                    rgb.extend([p[0], p[0], p[0]]);
                } else {
                    rgb.extend(&p[..3]);
                }
            }
        }
        Ok(Imagem {
            largura: l,
            altura: a,
            rgb,
        })
    }

    pub fn salvar(&self, arq: &Path) -> Result<(), String> {
        let erro = |e: &dyn std::fmt::Display| format!("{}: {e}", arq.display());
        let f = std::fs::File::create(arq).map_err(|e| erro(&e))?;
        let mut enc = png::Encoder::new(
            std::io::BufWriter::new(f),
            self.largura as u32,
            self.altura as u32,
        );
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| erro(&e))?;
        w.write_image_data(&self.rgb).map_err(|e| erro(&e))
    }

    /// Imagem "lisa" (sem o ícone): no máximo 2 tons de cinza (o `convert("L")` do Pillow).
    pub fn lisa(&self) -> bool {
        let mut tons = [false; 256];
        let mut n = 0;
        for p in self.rgb.chunks(3) {
            let l = (p[0] as u32 * 19595 + p[1] as u32 * 38470 + p[2] as u32 * 7471 + 0x8000) >> 16;
            if !tons[l as usize] {
                tons[l as usize] = true;
                n += 1;
                if n > 2 {
                    return false;
                }
            }
        }
        true
    }
}

/// Onde a `agulha` aparece no `palheiro` com confiança >= 0,8 (`TM_CCOEFF_NORMED` do OpenCV nas três cores,
/// como o `pyautogui.locate`): o canto de cima à esquerda da primeira, na ordem das linhas.
pub fn procurar(agulha: &Imagem, palheiro: &Imagem) -> Result<Option<(usize, usize)>, String> {
    let (tw, th, iw, ih) = (
        agulha.largura,
        agulha.altura,
        palheiro.largura,
        palheiro.altura,
    );
    if tw == 0 || th == 0 || tw > iw || th > ih {
        return Err("needle dimension(s) exceed the haystack image or region dimensions".into());
    }
    let n = (tw * th) as f64;
    // a agulha menos a média de cada cor
    let mut t = vec![0f64; tw * th * 3];
    let mut soma_t2 = 0.0;
    for c in 0..3 {
        let media = (0..tw * th)
            .map(|i| agulha.rgb[i * 3 + c] as f64)
            .sum::<f64>()
            / n;
        for i in 0..tw * th {
            let v = agulha.rgb[i * 3 + c] as f64 - media;
            t[i * 3 + c] = v;
            soma_t2 += v * v;
        }
    }
    for y in 0..=ih - th {
        for x in 0..=iw - tw {
            let (mut s, mut s2, mut cruz) = ([0f64; 3], [0f64; 3], 0.0);
            for dy in 0..th {
                let base = ((y + dy) * iw + x) * 3;
                let linha = &palheiro.rgb[base..base + tw * 3];
                let lt = &t[dy * tw * 3..(dy + 1) * tw * 3];
                for (k, (&p, &q)) in linha.iter().zip(lt).enumerate() {
                    let p = p as f64;
                    s[k % 3] += p;
                    s2[k % 3] += p * p;
                    cruz += p * q;
                }
            }
            // Σ(T - média T)(I - média I) = Σ(T - média T)·I, porque Σ(T - média T) = 0
            let var_i: f64 = (0..3).map(|c| s2[c] - s[c] * s[c] / n).sum();
            let den = (soma_t2 * var_i.max(0.0)).sqrt();
            if den > 1e-9 && cruz / den >= CONFIANCA {
                return Ok(Some((x, y)));
            }
        }
    }
    Ok(None)
}

/// `int(valor)` do Python para o "vezes" da tecla.
fn inteiro(v: Option<&Value>) -> Result<u32, String> {
    match v {
        None => Ok(1),
        Some(Value::Number(n)) => Ok(n.as_f64().unwrap_or(1.0).max(0.0) as u32),
        Some(Value::Bool(b)) => Ok(*b as u32),
        Some(Value::String(s)) => s
            .trim()
            .parse::<i64>()
            .map(|n| n.max(0) as u32)
            .map_err(|_| format!("invalid literal for int() with base 10: '{s}'")),
        Some(outro) => Err(format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{outro}'"
        )),
    }
}

/// Quem faz os passos de verdade, guardando entre eles as janelas do salvamento.
pub struct Robo {
    base: PathBuf,
    log: Box<dyn FnMut(String) + Send>,
    janela_antes: Option<isize>,
    janela_salvar: Option<isize>,
}

impl Robo {
    /// `base` = pasta da automação (`calibracao.json` e `alvos/`).
    pub fn new(base: &Path, log: Box<dyn FnMut(String) + Send>) -> Self {
        Self {
            base: base.to_path_buf(),
            log,
            janela_antes: None,
            janela_salvar: None,
        }
    }

    /// Um passo da receita (o `App.passo` do `.py`).
    pub fn passo(&mut self, p: &Value, a: &str, v: &str) -> Result<(), Falha> {
        self.fazer(p, a, v).map_err(|e| match e {
            Err(f) => f,
            Ok(m) => Falha::Erro(m),
        })
    }

    /// Erro: `Ok(texto)` para os erros comuns, `Err(Falha)` para o "sem dados".
    fn fazer(&mut self, p: &Value, a: &str, v: &str) -> Result<(), Result<String, Falha>> {
        match a {
            "esperar" => dormir(segundos(p, v).map_err(Ok)?),
            "tecla" => so::pressionar(v, inteiro(p.get("vezes")).map_err(Ok)?, 0.15).map_err(Ok)?,
            "atalho" => so::atalho(&v.split('+').collect::<Vec<_>>()).map_err(Ok)?,
            "escrever" => so::escrever(v, 0.08).map_err(Ok)?,
            "digitar" => {
                // via área de transferência (aceita acentos)
                so::copiar(v).map_err(Ok)?;
                dormir(0.2);
                so::atalho(&["ctrl", "v"]).map_err(Ok)?;
            }
            "esperar_janela_salvar" => {
                // só segue quando uma janela NOVA (a de salvar) aparece em primeiro plano
                let limite = super::float_py(v).map_err(Ok)?;
                let comeco = Instant::now();
                while comeco.elapsed().as_secs_f64() < limite {
                    let (h, titulo) = so::janela_ativa();
                    if h != 0 && Some(h) != self.janela_antes {
                        self.janela_salvar = Some(h);
                        (self.log)(format!(
                            "    janela '{titulo}' abriu em {:.0} s",
                            comeco.elapsed().as_secs_f64()
                        ));
                        dormir(0.8 * FATOR_ESPERA); // dá tempo do campo de nome ficar pronto
                        return Ok(());
                    }
                    dormir(0.3);
                }
                // não deu para reconhecer a janela: segue do jeito antigo (pelo tempo)
                self.janela_salvar = None;
                (self.log)(format!(
                    "    ⚠ não reconheci a janela de salvar em {v} s; seguindo assim mesmo"
                ));
            }
            "nome_arquivo" => {
                // Alt+N, Ctrl+A e cola o nome, só se a janela de salvar ainda for a ativa
                if let Some(esperada) = self.janela_salvar {
                    if so::janela_ativa().0 != esperada {
                        return Err(Ok(
                            "a janela de salvar não está mais em primeiro plano; nome não digitado"
                                .into(),
                        ));
                    }
                }
                so::atalho(&["alt", "n"]).map_err(Ok)?;
                so::atalho(&["ctrl", "a"]).map_err(Ok)?;
                so::copiar(v).map_err(Ok)?;
                dormir(0.2);
                so::atalho(&["ctrl", "v"]).map_err(Ok)?;
                dormir(0.3);
            }
            "conferir_salvou" => {
                // depois do Save a janela de salvar precisa fechar
                if let Some(esperada) = self.janela_salvar {
                    let limite = super::float_py(v).map_err(Ok)?;
                    let comeco = Instant::now();
                    while comeco.elapsed().as_secs_f64() < limite {
                        if so::janela_ativa().0 != esperada {
                            return Ok(());
                        }
                        dormir(0.3);
                    }
                    return Err(Ok(
                        "a janela de salvar não fechou (arquivo já existe ou outro aviso na tela)"
                            .into(),
                    ));
                }
            }
            "clicar_imagem" => {
                let img = Imagem::abrir(Path::new(v)).map_err(Ok)?;
                let (w, h) = so::tamanho_tela();
                let tela = so::capturar(0, 0, w, h).map_err(Ok)?;
                match procurar(&img, &tela).map_err(Ok)? {
                    Some((x, y)) => {
                        let (cx, cy) = (x + img.largura / 2, y + img.altura / 2);
                        so::mover(cx as i32, cy as i32, 0.0).map_err(Ok)?;
                        so::clicar(false).map_err(Ok)?;
                    }
                    None => return Err(Ok(format!("imagem não encontrada: {v}"))),
                }
            }
            "verificar_relatorio" => self.verificar_relatorio(v)?,
            "clicar_alvo" => self
                .clicar_alvo(v, nucleo::py::verdadeiro(p.get("duplo")))
                .map_err(Ok)?,
            _ => return Err(Ok(format!("ação desconhecida: {a}"))),
        }
        Ok(())
    }

    /// Segue assim que o relatório abre (o ícone PDF aparece na barra esquerda); se não abrir no tempo, fecha o
    /// aviso "não há dados" e a tela de parâmetros e pula o relatório.
    fn verificar_relatorio(&mut self, v: &str) -> Result<(), Result<String, Falha>> {
        let alvos = self.base.join(ALVOS);
        let img = alvos.join("icone_pdf.png");
        if !img.exists() {
            return Err(Ok("Faça antes 'Calibrar cliques'.".into()));
        }
        let icone = Imagem::abrir(&img).map_err(Ok)?;
        if icone.lisa() {
            return Err(Ok(
                "A imagem do ícone PDF está lisa/preta. Refaça 'Calibrar cliques' com o relatório aberto."
                    .into(),
            ));
        }
        let (x, y) = posicao(&ler_calibracao(&self.base).map_err(Ok)?, "icone_pdf").map_err(Ok)?;
        let limite = super::float_py(v).map_err(Ok)?;
        let comeco = Instant::now();
        let (mut ultimo_erro, mut area) = (None, None);
        while comeco.elapsed().as_secs_f64() < limite {
            let achou = so::capturar(x - 80, y - 80, 160, 160).and_then(|a| {
                let r = procurar(&icone, &a);
                area = Some(a);
                r
            });
            match achou {
                Ok(Some(_)) => {
                    (self.log)(format!(
                        "    relatório abriu em {:.0} s",
                        comeco.elapsed().as_secs_f64()
                    ));
                    dormir(FATOR_ESPERA);
                    return Ok(());
                }
                Ok(None) => {}
                Err(e) => {
                    if ultimo_erro.as_ref() != Some(&e) {
                        (self.log)(format!("    erro ao procurar o ícone: {e}"));
                    }
                    ultimo_erro = Some(e);
                }
            }
            dormir(1.0);
        }
        // guarda o que estava na tela para conferir depois
        if let Some(a) = area {
            if a.salvar(&alvos.join("ultima_falha.png")).is_ok() {
                (self.log)("    ícone PDF não encontrado (veja alvos\\ultima_falha.png)".into());
            }
        }
        so::pressionar("enter", 1, 0.0).map_err(Ok)?; // fecha o aviso "não há dados"
        dormir(1.0);
        so::pressionar("esc", 1, 0.0).map_err(Ok)?; // fecha a tela de parâmetros
        dormir(1.5);
        Err(Err(Falha::SemDados))
    }

    fn clicar_alvo(&mut self, nome: &str, duplo: bool) -> Result<(), String> {
        if !self.base.join(super::CALIBRACAO).exists() {
            return Err(
                "Grave a posição antes: 'Calibrar cliques' (ou edite calibracao.json).".into(),
            );
        }
        // posição FIXA: não muda sozinha
        let (x, y) = posicao(&ler_calibracao(&self.base)?, nome)?;
        (self.log)(format!("    clique em {nome}: {x},{y}"));
        so::mover(x, y, 0.4)?;
        dormir(0.4);
        self.janela_antes = Some(so::janela_ativa().0); // para reconhecer a janela que o clique abrir
        so::clicar(duplo)
    }
}

/// "Testar posições": só move o mouse até cada posição gravada, sem clicar.
pub fn testar(base: &Path, log: &mut dyn FnMut(String)) -> Result<(), String> {
    let cal = ler_calibracao(base)?;
    for nome in cal.keys() {
        let (x, y) = posicao(&cal, nome)?;
        log(format!("Mouse indo para {nome}: {x},{y} (sem clicar)"));
        so::mover(x, y, 1.0)?;
        dormir(2.0);
    }
    Ok(())
}

/// "Calibrar cliques", depois do OK do aviso de um alvo: 5 s para pôr o mouse sobre ele, grava a posição e o
/// recorte de 40x40 em volta (sem o mouse em cima). Devolve se o recorte ficou liso (sem o ícone).
pub fn calibrar_alvo(base: &Path, nome: &str, log: &mut dyn FnMut(String)) -> Result<bool, String> {
    let alvos = base.join(ALVOS);
    std::fs::create_dir_all(&alvos).map_err(|e| format!("{}: {e}", alvos.display()))?;
    let mut dados = ler_calibracao(base)?;
    for s in (1..=5).rev() {
        log(format!("[{nome}] mouse sobre o alvo… {s}"));
        dormir(1.0);
    }
    let (x, y) = so::posicao();
    dados.insert(nome.into(), serde_json::json!([x, y]));
    so::mover(x + 200, y, 0.3)?; // tira o mouse de cima (sem destaque)
    dormir(0.6);
    let recorte = so::capturar(x - 20, y - 20, 40, 40)?;
    recorte.salvar(&alvos.join(format!("{nome}.png")))?;
    log(format!("  gravado {nome}: {x},{y}"));
    super::gravar_calibracao(base, &dados)?;
    Ok(recorte.lisa())
}

/// Os alvos que o "Calibrar cliques" pede, em ordem.
pub fn alvos_calibrar() -> &'static [(&'static str, &'static str)] {
    &ALVOS_CALIBRAR
}

#[cfg(windows)]
mod so {
    //! Os comandos do pyautogui no Windows (`keybd_event`/`mouse_event`, como ele faz).
    use super::{dormir, Imagem, PAUSA};
    use crate::folha::teclas;
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
        DIB_RGB_COLORS, SRCCOPY,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, mouse_event, VkKeyScanW, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowTextW, SetCursorPos,
        SM_CXSCREEN, SM_CYSCREEN,
    };

    const CF_UNICODETEXT: u32 = 13;

    pub fn posicao() -> (i32, i32) {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    pub fn tamanho_tela() -> (i32, i32) {
        unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
    }

    /// Mouse num canto da tela principal interrompe (o FAILSAFE do pyautogui).
    fn failsafe() -> Result<(), String> {
        let (x, y) = posicao();
        let (w, h) = tamanho_tela();
        if (x == 0 || x == w - 1) && (y == 0 || y == h - 1) {
            return Err(
                "fail-safe: o mouse foi para um canto da tela (automação interrompida)".into(),
            );
        }
        Ok(())
    }

    /// (tecla virtual, modificadores do VkKeyScan, precisa de Shift) do nome da tecla ou do caractere.
    fn codigo(nome: &str) -> Option<(u8, i16, bool)> {
        let mut cs = nome.chars();
        let (c, um) = (cs.next(), cs.next().is_none());
        if let Some(vk) = teclas::vk(nome) {
            return Some((vk as u8, 0, false));
        }
        let c = c.filter(|c| um && (' '..='~').contains(c))?;
        let r = unsafe { VkKeyScanW(c as u16) };
        if r == -1 {
            return None;
        }
        let shift = "~!@#$%^&*()_+{}|:\"<>?".contains(c) || c.is_uppercase();
        Some(((r & 0xff) as u8, r >> 8, shift))
    }

    fn evento(vk: u8, solta: bool) {
        unsafe { keybd_event(vk, 0, if solta { KEYEVENTF_KEYUP } else { 0 }, 0) };
    }

    fn baixo(nome: &str) {
        let Some((vk, mods, shift)) = codigo(nome) else {
            return;
        };
        let antes = [
            (mods & 4 != 0, 0x12),
            (mods & 2 != 0, 0x11),
            (mods & 1 != 0 || shift, 0x10),
        ];
        for (sim, m) in antes {
            if sim {
                evento(m, false);
            }
        }
        evento(vk, false);
        for (sim, m) in antes.iter().rev() {
            if *sim {
                evento(*m, true);
            }
        }
    }

    fn cima(nome: &str) {
        if let Some((vk, _, _)) = codigo(nome) {
            evento(vk, true);
        }
    }

    /// Nome com mais de uma letra vale em minúsculas ("F8" = "f8").
    fn nome_tecla(n: &str) -> String {
        if n.chars().count() > 1 {
            n.to_lowercase()
        } else {
            n.to_string()
        }
    }

    pub fn pressionar(nome: &str, vezes: u32, intervalo: f64) -> Result<(), String> {
        failsafe()?;
        let n = nome_tecla(nome);
        for _ in 0..vezes {
            baixo(&n);
            cima(&n);
            dormir(intervalo);
        }
        dormir(PAUSA);
        Ok(())
    }

    pub fn atalho(teclas: &[&str]) -> Result<(), String> {
        failsafe()?;
        let ns: Vec<String> = teclas.iter().map(|t| nome_tecla(t)).collect();
        for n in &ns {
            baixo(n);
        }
        for n in ns.iter().rev() {
            cima(n);
        }
        dormir(PAUSA);
        Ok(())
    }

    pub fn escrever(texto: &str, intervalo: f64) -> Result<(), String> {
        failsafe()?;
        for c in texto.chars() {
            let n = c.to_string();
            baixo(&n);
            cima(&n);
            dormir(intervalo);
            failsafe()?;
        }
        dormir(PAUSA);
        Ok(())
    }

    /// Move o mouse em linha reta em `duracao` segundos (como o `moveTo` do pyautogui).
    pub fn mover(x: i32, y: i32, duracao: f64) -> Result<(), String> {
        failsafe()?;
        let (x0, y0) = posicao();
        let distancia = (x - x0).abs().max((y - y0).abs()).max(1) as f64;
        if duracao > 0.1 {
            let mut passos = distancia;
            let mut espera = duracao / passos;
            if espera < 0.05 {
                passos = (duracao / 0.05).floor().max(1.0);
                espera = duracao / passos;
            }
            let n = passos as i32;
            for i in 0..n {
                dormir(espera);
                let f = i as f64 / n as f64;
                let (px, py) = (
                    x0 + ((x - x0) as f64 * f) as i32,
                    y0 + ((y - y0) as f64 * f) as i32,
                );
                unsafe { SetCursorPos(px, py) };
            }
        }
        unsafe { SetCursorPos(x, y) };
        dormir(PAUSA);
        Ok(())
    }

    pub fn clicar(duplo: bool) -> Result<(), String> {
        failsafe()?;
        for _ in 0..if duplo { 2 } else { 1 } {
            unsafe {
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
            }
        }
        dormir(PAUSA);
        Ok(())
    }

    /// (identificador, título) da janela em primeiro plano.
    pub fn janela_ativa() -> (isize, String) {
        unsafe {
            let h = GetForegroundWindow();
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), 256).max(0) as usize;
            (h as isize, String::from_utf16_lossy(&buf[..n]))
        }
    }

    pub fn copiar(texto: &str) -> Result<(), String> {
        let dados: Vec<u16> = texto.encode_utf16().chain([0]).collect();
        unsafe {
            // outra janela pode estar usando a área de transferência
            let mut aberta = false;
            for _ in 0..10 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    aberta = true;
                    break;
                }
                dormir(0.1);
            }
            if !aberta {
                return Err("área de transferência ocupada".into());
            }
            EmptyClipboard();
            let mem = GlobalAlloc(GMEM_MOVEABLE, dados.len() * 2);
            let p = GlobalLock(mem) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(dados.as_ptr(), p, dados.len());
                GlobalUnlock(mem);
                SetClipboardData(CF_UNICODETEXT, mem);
            }
            CloseClipboard();
        }
        Ok(())
    }

    /// Print de uma região em coordenadas de tela, em qualquer monitor (o fora da tela sai preto).
    pub fn capturar(x: i32, y: i32, w: i32, h: i32) -> Result<Imagem, String> {
        unsafe {
            let tela = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(tela);
            let bmp = CreateCompatibleBitmap(tela, w, h);
            let velho = SelectObject(mem, bmp);
            let ok = BitBlt(mem, 0, 0, w, h, tela, x, y, SRCCOPY | CAPTUREBLT);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            SelectObject(mem, velho);
            let linhas = GetDIBits(
                mem,
                bmp,
                0,
                h as u32,
                bgra.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), tela);
            if ok == 0 || linhas == 0 {
                return Err("não consegui capturar a tela".into());
            }
            Ok(Imagem {
                largura: w as usize,
                altura: h as usize,
                rgb: bgra.chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect(),
            })
        }
    }
}

#[cfg(not(windows))]
mod so {
    use super::Imagem;

    const SO_WINDOWS: &str = "o robô da Folha só funciona no Windows";

    pub fn posicao() -> (i32, i32) {
        (0, 0)
    }
    pub fn tamanho_tela() -> (i32, i32) {
        (0, 0)
    }
    pub fn pressionar(_: &str, _: u32, _: f64) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn atalho(_: &[&str]) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn escrever(_: &str, _: f64) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn mover(_: i32, _: i32, _: f64) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn clicar(_: bool) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn janela_ativa() -> (isize, String) {
        (0, String::new())
    }
    pub fn copiar(_: &str) -> Result<(), String> {
        Err(SO_WINDOWS.into())
    }
    pub fn capturar(_: i32, _: i32, _: i32, _: i32) -> Result<Imagem, String> {
        Err(SO_WINDOWS.into())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Pontos pseudoaleatórios (uma rampa casaria em todo lugar: a correlação normalizada não vê a inclinação).
    fn xadrez(l: usize, a: usize, semente: u32) -> Imagem {
        let mut s = semente.wrapping_mul(2654435761).wrapping_add(1);
        let mut rgb = Vec::new();
        for _ in 0..l * a * 3 {
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            rgb.push((s >> 16) as u8);
        }
        Imagem {
            largura: l,
            altura: a,
            rgb,
        }
    }

    fn recorte(img: &Imagem, x0: usize, y0: usize, l: usize, a: usize) -> Imagem {
        let mut rgb = Vec::new();
        for y in y0..y0 + a {
            let i = (y * img.largura + x0) * 3;
            rgb.extend(&img.rgb[i..i + l * 3]);
        }
        Imagem {
            largura: l,
            altura: a,
            rgb,
        }
    }

    #[test]
    fn acha_o_recorte_onde_ele_esta() {
        let tela = xadrez(60, 50, 0);
        let icone = recorte(&tela, 23, 17, 12, 9);
        assert_eq!(procurar(&icone, &tela).unwrap(), Some((23, 17)));
        let liso = Imagem {
            largura: 12,
            altura: 9,
            rgb: vec![40; 12 * 9 * 3],
        };
        assert_eq!(procurar(&liso, &tela).unwrap(), None);
        assert!(liso.lisa());
        assert!(!icone.lisa());
        assert!(procurar(&tela, &icone).is_err());
    }

    #[test]
    fn png_ida_e_volta() {
        let img = xadrez(13, 7, 3);
        let arq = std::env::temp_dir().join(format!("folha_png_{}.png", std::process::id()));
        img.salvar(&arq).unwrap();
        assert_eq!(Imagem::abrir(&arq).unwrap(), img);
        let _ = std::fs::remove_file(arq);
    }
}
