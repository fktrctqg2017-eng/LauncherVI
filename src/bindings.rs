use eframe::egui;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct BindingEntry {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub value: String,
}

#[derive(Clone, Debug)]
pub struct BindingsProfile {
    pub sensitivity: f32,
    pub entries: Vec<BindingEntry>,
}

impl Default for BindingsProfile {
    fn default() -> Self {
        Self::pc_gta_recommended()
    }
}

impl BindingsProfile {
    pub fn pc_gta_recommended() -> Self {
        Self {
            sensitivity: 0.14,
            entries: vec![
                BindingEntry { key: "MoveUp", label: "Вперёд / Газ", hint: "Ходьба, разгон в авто", value: "W".into() },
                BindingEntry { key: "MoveDown", label: "Назад / Тормоз", hint: "Шаг назад, тормоз / реверс", value: "S".into() },
                BindingEntry { key: "MoveLeft", label: "Влево", hint: "Стрейф / поворот влево", value: "A".into() },
                BindingEntry { key: "MoveRight", label: "Вправо", hint: "Стрейф / поворот вправо", value: "D".into() },
                BindingEntry { key: "RT", label: "Огонь / Действие (RT)", hint: "Стрельба, основной триггер", value: "Mouse1".into() },
                BindingEntry { key: "LT", label: "Прицел (LT)", hint: "Прицеливание, зум", value: "Mouse2".into() },
                BindingEntry { key: "A", label: "Спринт / Подтвердить (A)", hint: "Удержание Shift = бег; в авто LShift = наклон", value: "Shift, Enter".into() },
                BindingEntry { key: "X", label: "Прыжок / Ручник (X)", hint: "Space = прыжок пешком и ручник в авто", value: "Space".into() },
                BindingEntry { key: "Y", label: "Войти / Выйти в авто (Y)", hint: "Сесть в транспорт или покинуть его", value: "F".into() },
                BindingEntry { key: "B", label: "Перезарядка / Назад (B)", hint: "Перезарядка, рукопашный удар, отмена", value: "R, Backspace, Mouse4".into() },
                BindingEntry { key: "LB", label: "Колесо оружия (LB)", hint: "Инвентарь оружия (выбор мышью)", value: "Tab".into() },
                BindingEntry { key: "RB", label: "Укрытие / Радио (RB)", hint: "Спрятаться за укрытием", value: "Q, Mouse5".into() },
                BindingEntry { key: "LS", label: "Стелс / Сигнал (LS)", hint: "Присесть пешком, клаксон в авто", value: "Ctrl".into() },
                BindingEntry { key: "RS", label: "Взгляд назад / Зум (RS)", hint: "Оглянуться или приблизить", value: "C, Mouse3".into() },
                BindingEntry { key: "DpadUp", label: "Телефон / Вверх", hint: "Смартфон, вверх в меню", value: "Up, T".into() },
                BindingEntry { key: "DpadDown", label: "Персонажи / Вниз", hint: "Выбор персонажа, вниз в меню", value: "Down, Alt".into() },
                BindingEntry { key: "DpadLeft", label: "Бросок / Влево", hint: "Граната / быстрое действие", value: "Left, G".into() },
                BindingEntry { key: "DpadRight", label: "Взаимодействие / Фары", hint: "Контекстное действие, фары", value: "Right, E".into() },
                BindingEntry { key: "View", label: "Камера / Меню View", hint: "Смена вида камеры, быстрое меню", value: "V, M".into() },
                BindingEntry { key: "Menu", label: "Пауза / Карта (Menu)", hint: "Главное меню паузы", value: "Esc, P".into() },
            ],
        }
    }

    pub fn classic_darner() -> Self {
        let mut p = Self::pc_gta_recommended();
        for e in &mut p.entries {
            match e.key {
                "B" => e.value = "R, Backspace".into(),
                "RB" => e.value = "Q".into(),
                "Menu" => e.value = "Esc".into(),
                "View" => e.value = "V".into(),
                "DpadUp" => e.value = "Up".into(),
                "DpadDown" => e.value = "Down".into(),
                "DpadLeft" => e.value = "Left".into(),
                "DpadRight" => e.value = "Right, E".into(),
                _ => {}
            }
        }
        p
    }

    pub fn load_from_file(path: &Path) -> Self {
        let mut p = Self::default();
        let Ok(raw) = std::fs::read_to_string(path) else {
            return p;
        };
        p.parse_text(&raw);
        p
    }

    pub fn parse_text(&mut self, raw: &str) {
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = t.split_once('=') {
                let k = k.trim();
                let v = v.trim();
                if k.eq_ignore_ascii_case("Sensitivity") {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        self.sensitivity = val.clamp(0.01, 2.0);
                    }
                    continue;
                }
                if let Some(entry) = self.entries.iter_mut().find(|e| e.key.eq_ignore_ascii_case(k)) {
                    entry.value = v.to_owned();
                }
            }
        }
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let mut out = format!(
            "# Full PC GTA 6 Controls (managed by GTA6Launcher)\r\nSensitivity = {:.2}\r\n",
            self.sensitivity
        );
        for e in &self.entries {
            out.push_str(&format!("{} = {}\r\n", e.key, e.value.trim()));
        }
        std::fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
    }
}

/// Captures a keyboard or mouse input from egui during interactive rebind mode.
pub fn capture_egui_input(ctx: &egui::Context) -> Option<String> {
    ctx.input(|i| {
        if i.smooth_scroll_delta.y > 1.0 {
            return Some("WheelUp".into());
        }
        if i.smooth_scroll_delta.y < -1.0 {
            return Some("WheelDown".into());
        }
        if i.pointer.button_pressed(egui::PointerButton::Primary) {
            return Some("Mouse1".into());
        }
        if i.pointer.button_pressed(egui::PointerButton::Secondary) {
            return Some("Mouse2".into());
        }
        if i.pointer.button_pressed(egui::PointerButton::Middle) {
            return Some("Mouse3".into());
        }
        if i.pointer.button_pressed(egui::PointerButton::Extra1) {
            return Some("Mouse4".into());
        }
        if i.pointer.button_pressed(egui::PointerButton::Extra2) {
            return Some("Mouse5".into());
        }
        for ev in &i.events {
            if let egui::Event::Key { key, pressed: true, .. } = ev
                && let Some(name) = egui_key_to_darner(*key)
            {
                return Some(name.into());
            }
        }
        None
    })
}

fn egui_key_to_darner(key: egui::Key) -> Option<&'static str> {
    use egui::Key::*;
    Some(match key {
        A => "A", B => "B", C => "C", D => "D", E => "E", F => "F", G => "G",
        H => "H", I => "I", J => "J", K => "K", L => "L", M => "M", N => "N",
        O => "O", P => "P", Q => "Q", R => "R", S => "S", T => "T", U => "U",
        V => "V", W => "W", X => "X", Y => "Y", Z => "Z",
        Num0 => "0", Num1 => "1", Num2 => "2", Num3 => "3", Num4 => "4",
        Num5 => "5", Num6 => "6", Num7 => "7", Num8 => "8", Num9 => "9",
        Space => "Space",
        Tab => "Tab",
        Enter => "Enter",
        Backspace => "Backspace",
        Escape => "Esc",
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        Insert => "Ins",
        Delete => "Del",
        Home => "Home",
        End => "End",
        PageUp => "PgUp",
        PageDown => "PgDn",
        Minus => "-",
        Equals => "=",
        OpenBracket => "[",
        CloseBracket => "]",
        Semicolon => ";",
        Quote => "'",
        Comma => ",",
        Period => ".",
        Slash => "/",
        Backtick => "`",
        Backslash => "\\",
        F1 => "F1", F2 => "F2", F3 => "F3", F4 => "F4",
        F5 => "F5", F6 => "F6", F7 => "F7", F8 => "F8",
        F9 => "F9", F10 => "F10", F11 => "F11", F12 => "F12",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_roundtrip_bindings_ini() {
        let mut b = BindingsProfile::default();
        b.parse_text("Sensitivity = 0.22\nX = Space, G\nMenu = Esc, P\n");
        assert!((b.sensitivity - 0.22).abs() < 0.001);
        assert_eq!(b.entries.iter().find(|e| e.key == "X").unwrap().value, "Space, G");
        assert_eq!(b.entries.iter().find(|e| e.key == "Menu").unwrap().value, "Esc, P");
    }
}
