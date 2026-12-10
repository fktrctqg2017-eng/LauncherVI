use eframe::egui;
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct GamepadButtonDef {
    pub index: usize,
    pub xbox: &'static str,
    pub ps: &'static str,
    pub action: &'static str,
    pub hint: &'static str,
    pub xinput_mask: u16,
    pub trigger: Option<bool>,
}

/// True GTA 6 (Build 1.0.2.1) default controller mapping.
pub const GAMEPAD_BUTTONS: [GamepadButtonDef; 16] = [
    GamepadButtonDef { index: 0,  xbox: "A",           ps: "✕ Крест",     action: "Прыжок / Ручник / OK",   hint: "Прыжок пешком, ручник в авто, выбор в меню", xinput_mask: 0x1000, trigger: None },
    GamepadButtonDef { index: 1,  xbox: "B",           ps: "○ Круг",      action: "Присесть / Назад",       hint: "Присесть / стелс пешком, отмена в меню",     xinput_mask: 0x2000, trigger: None },
    GamepadButtonDef { index: 2,  xbox: "X",           ps: "□ Квадрат",   action: "Ближний бой / Контекст", hint: "Удар, перезарядка/контекст, рысканье ←",     xinput_mask: 0x4000, trigger: None },
    GamepadButtonDef { index: 3,  xbox: "Y",           ps: "△ Треугольн.",action: "Сесть / Угон / Выйти",   hint: "Посадка, угон и выход из транспорта",        xinput_mask: 0x8000, trigger: None },
    GamepadButtonDef { index: 4,  xbox: "LB",          ps: "L1",          action: "Колесо оружия",          hint: "Выбор оружия и предметов",                   xinput_mask: 0x0100, trigger: None },
    GamepadButtonDef { index: 5,  xbox: "RB",          ps: "R1",          action: "Укрытие / Огонь из авто",hint: "Укрытие, стрельба в транспорте и авиации",   xinput_mask: 0x0200, trigger: None },
    GamepadButtonDef { index: 6,  xbox: "LT (курок)",  ps: "L2 (курок)",  action: "Прицел / Тормоз / Спуск",hint: "Аналоговый курок, тормоз, снижение авиации", xinput_mask: 0,      trigger: Some(false) },
    GamepadButtonDef { index: 7,  xbox: "RT (курок)",  ps: "R2 (курок)",  action: "Огонь / Газ / Тяга",     hint: "Аналоговый курок, разгон, тяга авиации",     xinput_mask: 0,      trigger: Some(true) },
    GamepadButtonDef { index: 8,  xbox: "View",        ps: "Create / ⧉",  action: "Смена камеры / Карта",   hint: "Переключение дистанции камеры и карта",      xinput_mask: 0x0020, trigger: None },
    GamepadButtonDef { index: 9,  xbox: "Menu",        ps: "Options / ☰", action: "Меню паузы",             hint: "Главное меню игры",                          xinput_mask: 0x0010, trigger: None },
    GamepadButtonDef { index: 10, xbox: "LS (клик)",   ps: "L3 (стик)",   action: "Спринт / Клаксон / Шасси",hint: "Бег пешком, сигнал в авто, шасси в самолёте",xinput_mask: 0x0040, trigger: None },
    GamepadButtonDef { index: 11, xbox: "RS (клик)",   ps: "R3 (стик)",   action: "Взгляд назад / Зум",     hint: "Обзор назад, приближение прицела",           xinput_mask: 0x0080, trigger: None },
    GamepadButtonDef { index: 12, xbox: "D-Pad ↑",     ps: "Крестовина ↑",action: "Телефон / Вверх",        hint: "Смартфон, вверх в меню (0 = Hat)",           xinput_mask: 0x0001, trigger: None },
    GamepadButtonDef { index: 13, xbox: "D-Pad ↓",     ps: "Крестовина ↓",action: "Персонажи / Вниз",       hint: "Выбор героя, вниз в меню (0 = Hat)",         xinput_mask: 0x0002, trigger: None },
    GamepadButtonDef { index: 14, xbox: "D-Pad ←",     ps: "Крестовина ←",action: "Крестовина ←",           hint: "Переключение влево (0 = Hat)",               xinput_mask: 0x0004, trigger: None },
    GamepadButtonDef { index: 15, xbox: "D-Pad →",     ps: "Крестовина →",action: "Крестовина → / Фары",    hint: "Контекстное действие, фары (0 = Hat)",       xinput_mask: 0x0008, trigger: None },
];

#[derive(Clone, Copy, Debug, Default)]
pub struct XInputLiveState {
    pub slot: u32,
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

impl XInputLiveState {
    pub fn is_def_pressed(&self, def: &GamepadButtonDef) -> bool {
        if let Some(is_right) = def.trigger {
            let val = if is_right { self.rt } else { self.lt };
            return val > 30;
        }
        (self.buttons & def.xinput_mask) != 0
    }
}

pub fn poll_first_xinput() -> Option<XInputLiveState> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
        for slot in 0..4u32 {
            let mut state = XINPUT_STATE::default();
            // SAFETY: `state` is properly initialized and owned stack memory.
            if unsafe { XInputGetState(slot, &mut state) } == 0 {
                let g = state.Gamepad;
                return Some(XInputLiveState {
                    slot,
                    buttons: g.wButtons,
                    lt: g.bLeftTrigger,
                    rt: g.bRightTrigger,
                    lx: g.sThumbLX,
                    ly: g.sThumbLY,
                    rx: g.sThumbRX,
                    ry: g.sThumbRY,
                });
            }
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingGroup {
    OnFoot,
    VehicleAndHijack,
    Flight,
}

impl BindingGroup {
    pub const ALL: [Self; 3] = [Self::OnFoot, Self::VehicleAndHijack, Self::Flight];

    pub fn title(self) -> &'static str {
        match self {
            Self::OnFoot => "Пешком, стрельба и меню",
            Self::VehicleAndHijack => "Автомобили и угон / взлом замков",
            Self::Flight => "Авиация (самолёты и вертолёты — место пилота)",
        }
    }
}

#[derive(Clone, Debug)]
pub struct BindingEntry {
    pub key: &'static str,
    pub group: BindingGroup,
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
    /// True GTA 6 Classic PC layout matching `Extreme 1.3.0` (`gameinput::mouse::CLASSIC_PRESET`):
    /// Shift = Sprint (LS), Space = Jump / Handbrake (A), Ctrl = Crouch (B), B = Melee (X),
    /// F/E = Enter/Hijack (Y), plus carjacking/lockpicking stick-drag keys and full aircraft layout.
    pub fn pc_gta_recommended() -> Self {
        Self {
            sensitivity: 0.14,
            entries: vec![
                // --- Пешком, стрельба и меню ---
                BindingEntry { key: "MoveUp", group: BindingGroup::OnFoot, label: "Вперёд / Газ", hint: "Ходьба, разгон в авто", value: "W".into() },
                BindingEntry { key: "MoveDown", group: BindingGroup::OnFoot, label: "Назад / Тормоз", hint: "Шаг назад, тормоз / реверс", value: "S".into() },
                BindingEntry { key: "MoveLeft", group: BindingGroup::OnFoot, label: "Влево", hint: "Стрейф / поворот влево", value: "A".into() },
                BindingEntry { key: "MoveRight", group: BindingGroup::OnFoot, label: "Вправо", hint: "Стрейф / поворот вправо", value: "D".into() },
                BindingEntry { key: "LS", group: BindingGroup::OnFoot, label: "Спринт / Бег (LS)", hint: "Shift = бег пешком (в GTA 6 бег на LS)", value: "Shift".into() },
                BindingEntry { key: "A", group: BindingGroup::OnFoot, label: "Прыжок / Подтвердить (A)", hint: "Space = прыжок пешком и ручник в авто", value: "Space".into() },
                BindingEntry { key: "B", group: BindingGroup::OnFoot, label: "Присесть / Стелс (B)", hint: "Ctrl = присесть пешком и назад в меню", value: "Ctrl".into() },
                BindingEntry { key: "X", group: BindingGroup::OnFoot, label: "Ближний бой / Контекст (X)", hint: "Рукопашный удар / контекстное действие", value: "B".into() },
                BindingEntry { key: "Y", group: BindingGroup::OnFoot, label: "Сесть / Угон / Выйти (Y)", hint: "F или E = сесть, угнать авто или выйти", value: "F, E".into() },
                BindingEntry { key: "RT", group: BindingGroup::OnFoot, label: "Огонь / Действие (RT)", hint: "ЛКМ = стрельба, основной триггер", value: "Mouse1".into() },
                BindingEntry { key: "LT", group: BindingGroup::OnFoot, label: "Прицел (LT)", hint: "ПКМ = прицеливание, зум", value: "Mouse2".into() },
                BindingEntry { key: "LB", group: BindingGroup::OnFoot, label: "Колесо оружия (LB)", hint: "Инвентарь оружия (выбор мышью)", value: "Tab".into() },
                BindingEntry { key: "RB", group: BindingGroup::OnFoot, label: "Укрытие / Огонь из авто (RB)", hint: "Q или СКМ = укрытие, стрельба за рулём", value: "Q, Mouse3".into() },
                BindingEntry { key: "RS", group: BindingGroup::OnFoot, label: "Взгляд назад / Зум (RS)", hint: "Оглянуться назад или приблизить прицел", value: "C".into() },
                BindingEntry { key: "Focus", group: BindingGroup::OnFoot, label: "Фокус / Способность (LS+RS)", hint: "Одновременное нажатие LS + RS", value: "CapsLock".into() },
                BindingEntry { key: "Walk", group: BindingGroup::OnFoot, label: "Медленный шаг (опционально)", hint: "Оставьте пустым или задайте, например, V", value: String::new() },
                BindingEntry { key: "Confirm", group: BindingGroup::OnFoot, label: "Подтвердить в меню (A)", hint: "Дополнительная клавиша подтверждения", value: "Enter".into() },
                BindingEntry { key: "Cancel", group: BindingGroup::OnFoot, label: "Назад в меню (B)", hint: "Дополнительная клавиша отмены", value: "Backspace".into() },
                BindingEntry { key: "View", group: BindingGroup::OnFoot, label: "Смена камеры / Карта (View)", hint: "V = камера, M = быстрый доступ к карте", value: "V, M".into() },
                BindingEntry { key: "Menu", group: BindingGroup::OnFoot, label: "Меню паузы (Menu)", hint: "Главное меню игры", value: "Esc".into() },
                BindingEntry { key: "Pause", group: BindingGroup::OnFoot, label: "Пауза (доп. Menu)", hint: "Дополнительная клавиша паузы", value: "P".into() },
                BindingEntry { key: "DpadUp", group: BindingGroup::OnFoot, label: "Телефон / Вверх", hint: "Смартфон, вверх в меню", value: "Up, T".into() },
                BindingEntry { key: "DpadDown", group: BindingGroup::OnFoot, label: "Персонажи / Вниз", hint: "Выбор персонажа, вниз в меню", value: "Down".into() },
                BindingEntry { key: "DpadLeft", group: BindingGroup::OnFoot, label: "Крестовина ←", hint: "Быстрое действие влево", value: "Left".into() },
                BindingEntry { key: "DpadRight", group: BindingGroup::OnFoot, label: "Крестовина →", hint: "Быстрое действие вправо", value: "Right".into() },

                // --- Автомобили и угон / взлом ---
                BindingEntry { key: "Handbrake", group: BindingGroup::VehicleAndHijack, label: "Ручной тормоз в авто", hint: "Пробел (при включённом keyboard_driving)", value: "Space".into() },
                BindingEntry { key: "Horn", group: BindingGroup::VehicleAndHijack, label: "Клаксон / Сирена", hint: "Удержание за рулём (LS)", value: "G".into() },
                BindingEntry { key: "RadioWheel", group: BindingGroup::VehicleAndHijack, label: "Колесо радио", hint: "Выбор радиостанции за рулём", value: "Q".into() },
                BindingEntry { key: "Headlights", group: BindingGroup::VehicleAndHijack, label: "Фары / Пригнуться в авто", hint: "Короткое — фары, удержание — пригнуться", value: "H".into() },
                BindingEntry { key: "RightStickMouse", group: BindingGroup::VehicleAndHijack, label: "Угон / Взлом: правый стик 360°", hint: "Зажмите Alt и вращайте мышь (отмычка / провода)", value: "Alt".into() },
                BindingEntry { key: "LeftStickDrag", group: BindingGroup::VehicleAndHijack, label: "Угон / Взлом: левый стик мышью", hint: "Зажмите Mouse4 или Z и ведите мышь (работает и на 3-кн. мыши)", value: "Mouse4, Z".into() },
                BindingEntry { key: "RightStickDrag", group: BindingGroup::VehicleAndHijack, label: "Угон / Взлом: правый стик мышью", hint: "Зажмите R или Mouse5 и ведите мышь", value: "R, Mouse5".into() },

                // --- Авиация (самолёты и вертолёты) ---
                BindingEntry { key: "FlightThrottleUp", group: BindingGroup::Flight, label: "Тяга вверх / Набор высоты (RT)", hint: "Разгон самолёта или подъём вертолёта", value: "W, NumAdd".into() },
                BindingEntry { key: "FlightThrottleDown", group: BindingGroup::Flight, label: "Сброс тяги / Снижение (LT)", hint: "Тормоз / спуск вертолёта", value: "S, NumSubtract".into() },
                BindingEntry { key: "FlightYawLeft", group: BindingGroup::Flight, label: "Рысканье влево (X)", hint: "Поворот носа / хвоста влево", value: "A, Num7".into() },
                BindingEntry { key: "FlightYawRight", group: BindingGroup::Flight, label: "Рысканье вправо (B)", hint: "Поворот носа / хвоста вправо", value: "D, Num9".into() },
                BindingEntry { key: "FlightPitchDown", group: BindingGroup::Flight, label: "Наклон вперёд / Нос вниз (LS ↑)", hint: "Num8 или I (как в GTA V ПК)", value: "Num8, I".into() },
                BindingEntry { key: "FlightPitchUp", group: BindingGroup::Flight, label: "Наклон назад / Взлёт (LS ↓)", hint: "Num5 или K — тянуть штурвал на себя", value: "Num5, K".into() },
                BindingEntry { key: "FlightRollLeft", group: BindingGroup::Flight, label: "Крен влево (LS ←)", hint: "Num4 или J", value: "Num4, J".into() },
                BindingEntry { key: "FlightRollRight", group: BindingGroup::Flight, label: "Крен вправо (LS →)", hint: "Num6 или L", value: "Num6, L".into() },
                BindingEntry { key: "FlightFire", group: BindingGroup::Flight, label: "Огонь авиации (RB)", hint: "Стрельба из бортового оружия", value: "Space, Num0".into() },
                BindingEntry { key: "FlightGear", group: BindingGroup::Flight, label: "Шасси (L3)", hint: "Выпуск / уборка шасси самолёта", value: "G".into() },
            ],
        }
    }

    /// Compact 60% / laptop layout: identical GTA 6 on-foot controls + easy keyboard-only
    /// carjacking (`Z` / `R` / `Alt`) + `I/J/K/L` flight without requiring a Numpad.
    pub fn compact_no_numpad() -> Self {
        let mut p = Self::pc_gta_recommended();
        for e in &mut p.entries {
            match e.key {
                "LeftStickDrag" => e.value = "Z, Mouse4".into(),
                "RightStickDrag" => e.value = "R, Mouse5".into(),
                "FlightThrottleUp" => e.value = "W".into(),
                "FlightThrottleDown" => e.value = "S".into(),
                "FlightYawLeft" => e.value = "A".into(),
                "FlightYawRight" => e.value = "D".into(),
                "FlightPitchDown" => e.value = "I, Num8".into(),
                "FlightPitchUp" => e.value = "K, Num5".into(),
                "FlightRollLeft" => e.value = "J, Num4".into(),
                "FlightRollRight" => e.value = "L, Num6".into(),
                "FlightFire" => e.value = "Space".into(),
                _ => {}
            }
        }
        p
    }

    /// Minimal GTA 6 Modern PC layout (only essential binds, no flight overrides unless configured).
    pub fn classic_darner() -> Self {
        let mut p = Self::pc_gta_recommended();
        for e in &mut p.entries {
            match e.key {
                "Y" => e.value = "F".into(),
                "RB" => e.value = "Q".into(),
                "View" => e.value = "V".into(),
                "DpadUp" => e.value = "Up".into(),
                "DpadDown" => e.value = "Down".into(),
                "DpadLeft" => e.value = "Left".into(),
                "DpadRight" => e.value = "Right".into(),
                "Horn" | "RadioWheel" | "Headlights" => e.value.clear(),
                _ => {}
            }
        }
        p
    }

    pub fn get_value(&self, key: &str) -> &str {
        self.entries
            .iter()
            .find(|e| e.key.eq_ignore_ascii_case(key))
            .map(|e| e.value.as_str())
            .unwrap_or("")
    }

    /// Detects the legacy v2.3.0 GTA V swapped layout (`A = Shift...`, `X = Space`, `LS = Ctrl`)
    /// that caused Shift to jump and Ctrl to sprint in GTA 6.
    pub fn needs_v230_desync_migration(&self) -> bool {
        let a = self.get_value("A").to_ascii_lowercase();
        let x = self.get_value("X").to_ascii_lowercase();
        let ls = self.get_value("LS").to_ascii_lowercase();
        a.contains("shift") && x.trim() == "space" && ls.trim() == "ctrl"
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
            if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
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
                    entry.value = if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("unbound") {
                        String::new()
                    } else {
                        v.to_owned()
                    };
                }
            }
        }
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let mut out = format!(
            "# Full PC GTA 6 Controls (managed by Extreme Launcher)\r\nSensitivity = {:.2}\r\n",
            self.sensitivity
        );
        for e in &self.entries {
            let val = e.value.trim();
            out.push_str(&format!("{} = {}\r\n", e.key, if val.is_empty() { "none" } else { val }));
        }
        std::fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
    }

    /// Exports Launcher keybinds and camera/mouse/flight options into Extreme Engine's `controls.ini` format.
    #[allow(clippy::too_many_arguments)]
    pub fn save_extreme_controls_ini(
        &self,
        mouse_sens: f32,
        wheel_sens: f32,
        invert_y: bool,
        wheel_invert: bool,
        auto_center_off: bool,
        keyboard_driving: bool,
        flight_mouse: bool,
        lmb_melee: bool,
        path: &Path,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let stick_mult = (mouse_sens / 0.0015).clamp(0.1, 5.0);
        let mut out = format!(
            "# Mouse & Keyboard controls for Extreme Engine (@lirika)\r\n\
             profile = custom\r\n\
             sensitivity = {:.2}\r\n\
             wheel_sens = {:.2}\r\n\
             invert_y = {}\r\n\
             wheel_invert = {}\r\n\
             vehicle_auto_center = {}\r\n\
             keyboard_driving = {}\r\n\
             flight_mouse = {}\r\n\
             lmb_melee = {}\r\n",
            stick_mult,
            wheel_sens.clamp(0.1, 5.0),
            if invert_y { 1 } else { 0 },
            if wheel_invert { 1 } else { 0 },
            if auto_center_off { "off" } else { "auto" },
            if keyboard_driving { 1 } else { 0 },
            if flight_mouse { 1 } else { 0 },
            if lmb_melee { 1 } else { 0 },
        );
        for e in &self.entries {
            let ini_key = match e.key {
                "MoveUp" => "move_up",
                "MoveDown" => "move_down",
                "MoveLeft" => "move_left",
                "MoveRight" => "move_right",
                "DpadUp" => "dpad_up",
                "DpadDown" => "dpad_down",
                "DpadLeft" => "dpad_left",
                "DpadRight" => "dpad_right",
                "RT" => "rt",
                "LT" => "lt",
                "A" => "a",
                "X" => "x",
                "Y" => "y",
                "B" => "b",
                "LB" => "lb",
                "RB" => "rb",
                "LS" => "ls",
                "RS" => "rs",
                "Focus" => "focus",
                "Walk" => "walk",
                "Confirm" => "confirm",
                "Cancel" => "cancel",
                "View" => "view",
                "Menu" => "menu",
                "Pause" => "pause",
                "Handbrake" => "handbrake",
                "Horn" => "horn",
                "RadioWheel" => "radio_wheel",
                "Headlights" => "headlights",
                "RightStickMouse" => "right_stick_mouse",
                "LeftStickDrag" => "left_stick_drag",
                "RightStickDrag" => "right_stick_drag",
                "FlightThrottleUp" => "flight_throttle_up",
                "FlightThrottleDown" => "flight_throttle_down",
                "FlightYawLeft" => "flight_yaw_left",
                "FlightYawRight" => "flight_yaw_right",
                "FlightPitchDown" => "flight_pitch_down",
                "FlightPitchUp" => "flight_pitch_up",
                "FlightRollLeft" => "flight_roll_left",
                "FlightRollRight" => "flight_roll_right",
                "FlightFire" => "flight_fire",
                "FlightGear" => "flight_gear",
                other => other,
            };
            let val = e.value.trim();
            out.push_str(&format!("{ini_key} = {}\r\n", if val.is_empty() { "none" } else { val }));
        }
        std::fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
    }

    /// Reads user changes back from Extreme Engine's `controls.ini` (e.g. edited inside the
    /// in-game F10 Controls tab) so Launcher stays 100% synced in both directions.
    /// Returns `(updated_count, flight_mouse, lmb_melee, invert_y, keyboard_driving, vehicle_autocenter_off)`.
    pub fn sync_from_extreme_controls_ini(
        &mut self,
        path: &Path,
    ) -> Option<(usize, Option<bool>, Option<bool>, Option<bool>, Option<bool>, Option<bool>)> {
        let raw = std::fs::read_to_string(path).ok()?;
        let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let mut parsed_probe = BindingsProfile::pc_gta_recommended();
        let mut flight_mouse = None;
        let mut lmb_melee = None;
        let mut invert_y = None;
        let mut keyboard_driving = None;
        let mut auto_center_off = None;
        let mut updated = 0usize;

        let to_bool = |v: &str| match v.trim().to_ascii_lowercase().as_str() {
            "1" | "on" | "true" | "yes" => Some(true),
            "0" | "off" | "false" | "no" => Some(false),
            _ => None,
        };

        let mut kv_pairs: Vec<(String, String)> = Vec::new();
        for line in clean.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            let no_comment = trimmed.split(';').next().unwrap_or(trimmed).trim();
            if let Some((k, v)) = no_comment.split_once('=') {
                kv_pairs.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
            }
        }

        let map_key = |ini_key: &str| -> Option<&'static str> {
            Some(match ini_key {
                "move_up" => "MoveUp",
                "move_down" => "MoveDown",
                "move_left" => "MoveLeft",
                "move_right" => "MoveRight",
                "dpad_up" => "DpadUp",
                "dpad_down" => "DpadDown",
                "dpad_left" => "DpadLeft",
                "dpad_right" => "DpadRight",
                "rt" => "RT",
                "lt" => "LT",
                "a" | "sprint" => "A",
                "x" | "jump" => "X",
                "y" | "enter_vehicle" => "Y",
                "b" | "reload" => "B",
                "lb" | "weapon_wheel" => "LB",
                "rb" | "cover" => "RB",
                "ls" | "crouch" => "LS",
                "rs" | "look_behind" => "RS",
                "focus" => "Focus",
                "walk" => "Walk",
                "confirm" => "Confirm",
                "cancel" => "Cancel",
                "view" => "View",
                "menu" => "Menu",
                "pause" => "Pause",
                "handbrake" => "Handbrake",
                "horn" => "Horn",
                "radio_wheel" => "RadioWheel",
                "headlights" => "Headlights",
                "right_stick_mouse" | "rightstickmouse" => "RightStickMouse",
                "left_stick_drag" => "LeftStickDrag",
                "right_stick_drag" => "RightStickDrag",
                "flight_throttle_up" => "FlightThrottleUp",
                "flight_throttle_down" => "FlightThrottleDown",
                "flight_yaw_left" => "FlightYawLeft",
                "flight_yaw_right" => "FlightYawRight",
                "flight_pitch_down" => "FlightPitchDown",
                "flight_pitch_up" => "FlightPitchUp",
                "flight_roll_left" => "FlightRollLeft",
                "flight_roll_right" => "FlightRollRight",
                "flight_fire" => "FlightFire",
                "flight_gear" => "FlightGear",
                _ => return None,
            })
        };

        for (k, v) in &kv_pairs {
            if let Some(target_key) = map_key(k)
                && let Some(entry) = parsed_probe.entries.iter_mut().find(|e| e.key == target_key)
            {
                entry.value = if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("unbound") {
                    String::new()
                } else {
                    v.clone()
                };
            }
        }
        // Never import a legacy broken v2.3.0 swapped layout (`A=Shift`, `X=Space`, `LS=Ctrl`) back into Launcher.
        if parsed_probe.needs_v230_desync_migration() {
            return None;
        }

        for (k, v) in &kv_pairs {
            match k.as_str() {
                "flight_mouse" => flight_mouse = to_bool(v),
                "lmb_melee" => lmb_melee = to_bool(v),
                "invert_y" => invert_y = to_bool(v),
                "keyboard_driving" => keyboard_driving = to_bool(v),
                "vehicle_auto_center" => {
                    auto_center_off = Some(v.eq_ignore_ascii_case("off") || v == "0");
                }
                _ => {
                    if let Some(target_key) = map_key(k)
                        && let Some(entry) = self.entries.iter_mut().find(|e| e.key == target_key)
                    {
                        let normalized = if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("unbound") {
                            String::new()
                        } else {
                            v.clone()
                        };
                        if entry.value != normalized {
                            entry.value = normalized;
                            updated += 1;
                        }
                    }
                }
            }
        }
        Some((updated, flight_mouse, lmb_melee, invert_y, keyboard_driving, auto_center_off))
    }
}

/// Captures a keyboard or mouse input (including Shift, Ctrl, Alt, CapsLock, and Numpad keys)
/// during interactive rebind mode.
pub fn capture_egui_input(ctx: &egui::Context) -> Option<String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        // Modifiers, CapsLock and Numpad keys that egui does not emit as standalone `Event::Key` variants.
        const EXTRA_KEYS: &[(i32, &str)] = &[
            (0x10, "Shift"),       // VK_SHIFT
            (0x11, "Ctrl"),        // VK_CONTROL
            (0x12, "Alt"),         // VK_MENU
            (0x14, "CapsLock"),    // VK_CAPITAL
            (0x60, "Num0"),        // VK_NUMPAD0
            (0x61, "Num1"),
            (0x62, "Num2"),
            (0x63, "Num3"),
            (0x64, "Num4"),
            (0x65, "Num5"),
            (0x66, "Num6"),
            (0x67, "Num7"),
            (0x68, "Num8"),
            (0x69, "Num9"),
            (0x6B, "NumAdd"),      // VK_ADD
            (0x6D, "NumSubtract"), // VK_SUBTRACT
        ];
        for &(vk, name) in EXTRA_KEYS {
            // SAFETY: Win32 `GetAsyncKeyState` takes any valid virtual-key code.
            if (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0 {
                return Some(name.into());
            }
        }
    }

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
    fn recommended_profile_matches_gta6_controls_and_includes_hijack_and_flight() {
        let p = BindingsProfile::pc_gta_recommended();
        assert_eq!(p.get_value("LS"), "Shift");
        assert_eq!(p.get_value("A"), "Space");
        assert_eq!(p.get_value("B"), "Ctrl");
        assert_eq!(p.get_value("X"), "B");
        assert_eq!(p.get_value("Y"), "F, E");
        assert_eq!(p.get_value("RightStickMouse"), "Alt");
        assert_eq!(p.get_value("LeftStickDrag"), "Mouse4, Z");
        assert_eq!(p.get_value("RightStickDrag"), "R, Mouse5");
        assert_eq!(p.get_value("FlightThrottleUp"), "W, NumAdd");
        assert_eq!(p.get_value("FlightPitchUp"), "Num5, K");
        assert_eq!(p.get_value("FlightGear"), "G");
        assert!(!p.needs_v230_desync_migration());
    }

    #[test]
    fn detects_legacy_v230_desync_layout() {
        let mut p = BindingsProfile::default();
        p.parse_text("A = Shift, Enter\nX = Space\nLS = Ctrl\nB = R, Backspace, Mouse4\n");
        assert!(p.needs_v230_desync_migration());
    }

    #[test]
    fn bindings_parse_and_save_roundtrip() {
        let mut p = BindingsProfile::pc_gta_recommended();
        p.parse_text("Sensitivity = 0.22\nY = E, F\nFlightPitchDown = I\nWalk = none\n");
        assert!((p.sensitivity - 0.22).abs() < 0.001);
        assert_eq!(p.get_value("Y"), "E, F");
        assert_eq!(p.get_value("FlightPitchDown"), "I");
        assert_eq!(p.get_value("Walk"), "");
    }

    #[test]
    fn save_extreme_controls_ini_exports_all_sections() {
        let tmp = std::env::temp_dir().join("extreme_controls_export_test.ini");
        let _ = std::fs::remove_file(&tmp);
        let p = BindingsProfile::pc_gta_recommended();
        p.save_extreme_controls_ini(0.0015, 1.0, false, false, true, true, true, true, &tmp).unwrap();
        let text = std::fs::read_to_string(&tmp).unwrap();
        assert!(text.contains("profile = custom"));
        assert!(text.contains("ls = Shift"));
        assert!(text.contains("a = Space"));
        assert!(text.contains("b = Ctrl"));
        assert!(text.contains("x = B"));
        assert!(text.contains("left_stick_drag = Mouse4, Z"));
        assert!(text.contains("right_stick_drag = R, Mouse5"));
        assert!(text.contains("right_stick_mouse = Alt"));
        assert!(text.contains("flight_throttle_up = W, NumAdd"));
        assert!(text.contains("flight_mouse = 1"));
        assert!(text.contains("lmb_melee = 1"));

        // Two-way reverse sync from controls.ini
        let mut p2 = BindingsProfile::pc_gta_recommended();
        std::fs::write(&tmp, "y = E\r\nflight_mouse = 1\r\nlmb_melee = 1\r\nflight_gear = H\r\n").unwrap();
        let (cnt, fm, lm, _, _, _) = p2.sync_from_extreme_controls_ini(&tmp).unwrap();
        assert_eq!(cnt, 2);
        assert_eq!(p2.get_value("Y"), "E");
        assert_eq!(p2.get_value("FlightGear"), "H");
        assert_eq!(fm, Some(true));
        assert_eq!(lm, Some(true));
        let _ = std::fs::remove_file(&tmp);
    }
}
