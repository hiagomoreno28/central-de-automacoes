//! Nomes de tecla do pyautogui (os das receitas da Folha) -> código de tecla virtual do Windows (VK_*).

/// Código da tecla virtual para o nome (em minúsculas) usado nas receitas; `None` se não conhecer.
pub fn vk(nome: &str) -> Option<u16> {
    if let Some(n) = nome.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) && !nome[1..].starts_with('0') {
            return Some(0x6F + n);
        }
    }
    if let Some(n) = nome.strip_prefix("num").and_then(|n| n.parse::<u16>().ok()) {
        if nome.len() == 4 {
            return Some(0x60 + n);
        }
    }
    Some(match nome {
        "backspace" | "\x08" => 0x08,
        "tab" | "\t" => 0x09,
        "clear" => 0x0C,
        "enter" | "return" | "\n" | "\r" => 0x0D,
        "shift" => 0x10,
        "ctrl" => 0x11,
        "alt" => 0x12,
        "pause" => 0x13,
        "capslock" => 0x14,
        "esc" | "escape" => 0x1B,
        "space" | " " => 0x20,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "printscreen" | "prtsc" | "prtscr" | "prntscrn" | "print screen" => 0x2C,
        "insert" => 0x2D,
        "delete" | "del" => 0x2E,
        "win" | "winleft" => 0x5B,
        "winright" => 0x5C,
        "apps" => 0x5D,
        "multiply" => 0x6A,
        "add" => 0x6B,
        "separator" => 0x6C,
        "subtract" => 0x6D,
        "decimal" => 0x6E,
        "divide" => 0x6F,
        "numlock" => 0x90,
        "scrolllock" => 0x91,
        "shiftleft" => 0xA0,
        "shiftright" => 0xA1,
        "ctrlleft" => 0xA2,
        "ctrlright" => 0xA3,
        "altleft" => 0xA4,
        "altright" => 0xA5,
        _ => return None,
    })
}

#[cfg(test)]
mod testes {
    use super::vk;

    #[test]
    fn nomes_das_receitas() {
        assert_eq!(vk("f8"), Some(0x77));
        assert_eq!(vk("f1"), Some(0x70));
        assert_eq!(vk("f24"), Some(0x87));
        assert_eq!(vk("f25"), None);
        assert_eq!(vk("f08"), None);
        assert_eq!(vk("esc"), Some(0x1B));
        assert_eq!(vk("enter"), Some(0x0D));
        assert_eq!(vk("tab"), Some(0x09));
        assert_eq!(vk("alt"), Some(0x12));
        assert_eq!(vk("ctrl"), Some(0x11));
        assert_eq!(vk("num0"), Some(0x60));
        assert_eq!(vk("num9"), Some(0x69));
        assert_eq!(vk("num10"), None);
        assert_eq!(vk("f"), None);
        assert_eq!(vk("a"), None);
        assert_eq!(vk("F8"), None);
    }
}
