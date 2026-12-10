#[cfg(test)]
use crate::detect::EngineKind;
use crate::engine::EngineCapabilities;
use crate::hardware::{GpuVendor, HardwareSnapshot, parse_rtx_series};
use crate::logs::LogAnalysis;
use std::collections::BTreeMap;
use std::path::Path;

/// Verified anti-stutter streaming and pipeline pacing flags supported by `ExtremeUtility.exe` / `darner.exe`.
const ZERO_STUTTER_KV: &[(&str, &str)] = &[
    ("DARNER_PIPELINE_PREFETCH", "1"),
    ("DARNER_PIPELINE_SIBLINGS", "1"),
    ("DARNER_PIPELINE_QUICK_FIRST", "1"),
    ("DARNER_PIPELINE_WAIT_MS", "4"),
    ("DARNER_TEXTURE_NO_WAIT", "1"),
    ("DARNER_UPLOAD_AHEAD", "1"),
    ("DARNER_PRELUDE_UPLOADS", "1"),
    ("DARNER_TEXTURE_STAGE_MS", "24"),
    ("DARNER_DLSS_WINDOW_HOLD", "1"),
    ("DARNER_QUIET_WAITS", "1"),
    ("DARNER_WAIT_SHARE", "1"),
    ("DARNER_HELPER_PRIORITY", "1"),
];

/// Verified lighting, chroma scrub, NaN guard, and specular stabilization flags.
const CLEAN_LIGHTING_KV: &[(&str, &str)] = &[
    ("DARNER_AMBIENT_CHROMA_SCRUB", "1"),
    ("DARNER_NAN_SCRUB", "1"),
    ("DARNER_AMBIENT_SPECULAR_BOUND", "1"),
    ("DARNER_WATER_LIGHT", "1"),
    ("DARNER_AMBIENT_HOLD", "0.2"),
    ("DARNER_EARLY_DEPTH", "1"),
    ("DARNER_BVH_MISS", "1"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilePreset {
    Auto,
    Low,
    Medium,
    High,
    Ultra,
    MaxFps,
}

impl ProfilePreset {
    pub const ALL: [Self; 6] = [Self::Auto, Self::Low, Self::Medium, Self::High, Self::Ultra, Self::MaxFps];

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Ultra => "ultra",
            Self::MaxFps => "maxfps",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            "ultra" => Self::Ultra,
            "maxfps" => Self::MaxFps,
            _ => Self::Auto,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Auto => "Auto / Min Lag (Рекомендуемый)",
            Self::Low => "Low — Максимум FPS (без FG)",
            Self::Medium => "Medium — Баланс качества",
            Self::High => "High — Series X 1080->1440",
            Self::Ultra => "Ultra — 1440p (нагрузка VRAM)",
            Self::MaxFps => "MaxFPS — DLSS + FrameGen 2x",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Auto => "Series S 626p • DLSS Balanced • Reflex Boost • Half Tex",
            Self::Low => "Series S 540p • DLSS Performance • Low Tex • Мин. нагрузка VRAM",
            Self::Medium => "Series S 720p • DLSS Quality • Half Tex • Баланс 60 FPS",
            Self::High => "Series X 1080to1440 • DLSS Quality • Medium Tex",
            Self::Ultra => "Series X 1440p • DLSS Quality • Полные текстуры",
            Self::MaxFps => "Series S 540p • DLSS Performance • FrameGen 2x • Reflex Boost",
        }
    }

    pub fn xml_preset(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
            Self::MaxFps => "MaxFPS",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalibrationResult {
    Skipped,
    Maintained(String),
    Adjusted(String),
}

fn step_along_ladder(field: &mut String, ladder: &[&str]) -> bool {
    if let Some(pos) = ladder.iter().position(|&v| v == field.as_str())
        && pos + 1 < ladder.len()
    {
        *field = ladder[pos + 1].to_owned();
        return true;
    }
    false
}

#[derive(Clone, Debug)]
pub struct DarnerSettings {
    pub console: String,
    pub res: String,
    pub s_res: String,
    pub dlss_mode: String,
    pub dlss_preset: String,
    pub framegen: String,
    pub fg_type: String,
    pub rt_mode: String,
    pub reflex: String,
    pub fps_limit: u32,
    pub texture_quality: String,
    pub texture_room_pct: u32,
    pub held_levels: bool,
    pub levels_on_demand: bool,
    pub texture_catchup_full: bool,
    pub scratch_card: String,
    pub thin_threads: u32,
    pub wide_threads: u32,
    pub pipeline_workers: u32,
    pub dstorage_workers: u32,
    pub under_threads: u32,
    pub land_threads: u32,
    pub dstorage_staging_next: bool,
    pub fast_cores: bool,
    pub submit_split: u32,
    pub off_line: bool,
    pub placed_reuse: bool,
    pub placed_order: bool,
    pub placed_fills: bool,
    pub card_forward: bool,
    pub gpu_detile: bool,
    pub wait_resident: String,
    pub indirect_merge: bool,
    pub port_constants: bool,
    pub card_buffers_min_kb: u32,
    pub allocator_trim_s: u32,
    pub ram_trim: String,
    pub windows_bar_mb: Option<u32>,
    pub memory_card_mb: Option<u32>,
    pub shared_pressure: bool,
    pub ask_fast: bool,
    pub ask_line: bool,
    pub send_onepass: bool,
    pub pack_small: bool,
    pub refresh_add_sift: bool,
    pub present_sent: bool,
    pub fullscreen: bool,
    pub tearing: bool,
    pub streamline_present: bool,
    pub skip_bink: bool,
    pub face_mesh_fix: bool,
    pub ambient_light: bool,
    pub probe_neutral: bool,
    pub ambient_air: bool,
    pub controls: String,
    pub pad_prompts: String,
    pub dualsense_mode: String,
    pub generic_pads: bool,
    pub pad_buttons: String,
    pub mnk: bool,
    pub mouse_capture: bool,
    pub ime_english: bool,
    pub bindings_only: bool,
    pub drive_space_rb: bool,
    pub mouse_sens: f32,
    pub wheel_sens: f32,
    pub map_drag_sens: f32,
    pub invert_y: bool,
    pub vehicle_autocenter_off: bool,
    pub keyboard_driving: bool,
    pub flight_mouse: bool,
    pub lmb_melee: bool,
    pub zero_stutter: bool,
    pub clean_lighting: bool,
    // --- Extreme Engine 1.4.0 native F10 & high-performance kernel controls ---
    pub sharpening: String,
    pub exposure: String,
    pub first_person: bool,
    pub hud_placement: String,
    pub hud_scale: String,
    pub nvapi_cvv: bool,
    pub extreme_lang: String,
    pub extreme_copy_memo: bool,
    pub extreme_descriptor_stripes: u32,
    pub extreme_keep_world_load: bool,
    pub extreme_quad_prewarm: bool,
    pub extreme_pipeline_wait_ms: u32,
    pub extreme_host_float: bool,
    pub extreme_dsp_reverb: bool,
    pub extreme_dstorage_staging_mb: u32,
    pub extreme_title_memory: bool,
    pub extra: BTreeMap<String, String>,
}

impl Default for DarnerSettings {
    fn default() -> Self {
        let mut s = Self {
            console: "series-s".into(),
            res: "1080to1440".into(),
            s_res: "720".into(),
            dlss_mode: "quality".into(),
            dlss_preset: "auto".into(),
            framegen: "0".into(),
            fg_type: "dlss".into(),
            rt_mode: "off".into(),
            reflex: "boost".into(),
            fps_limit: 1000,
            texture_quality: "half".into(),
            texture_room_pct: 88,
            held_levels: true,
            levels_on_demand: false,
            texture_catchup_full: false,
            scratch_card: "auto".into(),
            thin_threads: 3,
            wide_threads: 2,
            pipeline_workers: 1,
            dstorage_workers: 4,
            under_threads: 3,
            land_threads: 2,
            dstorage_staging_next: true,
            fast_cores: false,
            submit_split: 0,
            off_line: false,
            placed_reuse: false,
            placed_order: true,
            placed_fills: true,
            card_forward: false,
            gpu_detile: true,
            wait_resident: "textures".into(),
            indirect_merge: true,
            port_constants: true,
            card_buffers_min_kb: 256,
            allocator_trim_s: 20,
            ram_trim: "soft".into(),
            windows_bar_mb: Some(256),
            memory_card_mb: Some(1024),
            shared_pressure: true,
            ask_fast: true,
            ask_line: true,
            send_onepass: true,
            pack_small: false,
            refresh_add_sift: true,
            present_sent: false,
            fullscreen: true,
            tearing: true,
            streamline_present: true,
            skip_bink: false,
            face_mesh_fix: true,
            ambient_light: true,
            probe_neutral: true,
            ambient_air: true,
            controls: "keyboard".into(),
            pad_prompts: "auto".into(),
            dualsense_mode: "auto".into(),
            generic_pads: true,
            pad_buttons: String::new(),
            mnk: true,
            mouse_capture: true,
            ime_english: true,
            bindings_only: true,
            drive_space_rb: true,
            mouse_sens: 0.0015,
            wheel_sens: 1.0,
            map_drag_sens: 1.0,
            invert_y: false,
            vehicle_autocenter_off: true,
            keyboard_driving: true,
            flight_mouse: false,
            lmb_melee: false,
            zero_stutter: true,
            clean_lighting: true,
            sharpening: "off".into(),
            exposure: "0.0".into(),
            first_person: false,
            hud_placement: "centered".into(),
            hud_scale: "100%".into(),
            nvapi_cvv: false,
            extreme_lang: "ru".into(),
            extreme_copy_memo: true,
            extreme_descriptor_stripes: 1,
            extreme_keep_world_load: true,
            extreme_quad_prewarm: false,
            extreme_pipeline_wait_ms: 16,
            extreme_host_float: false,
            extreme_dsp_reverb: true,
            extreme_dstorage_staging_mb: 0,
            extreme_title_memory: false,
            extra: BTreeMap::new(),
        };
        s.apply_preset(ProfilePreset::Auto);
        s
    }
}

impl DarnerSettings {
    pub fn is_gamepad_mode(&self) -> bool {
        matches!(self.controls.as_str(), "gamepad" | "dualsense")
    }

    pub fn input_mode_id(&self) -> &'static str {
        match self.controls.as_str() {
            "gamepad" => "gamepad",
            "dualsense" => "dualsense",
            _ => "keyboard",
        }
    }

    /// Switches cleanly between Keyboard+Mouse and pure controller mode (Xbox or DualSense),
    /// keeping `DARNER_CONTROLS`, `DARNER_MNK`, `DARNER_MOUSE_CAPTURE`, and `DARNER_BINDINGS_ONLY` consistent.
    pub fn set_input_mode(&mut self, mode: &str) {
        match mode {
            "gamepad" => {
                self.controls = "gamepad".into();
                self.mnk = false;
                self.mouse_capture = false;
                self.bindings_only = false;
            }
            "dualsense" => {
                self.controls = "dualsense".into();
                self.mnk = false;
                self.mouse_capture = false;
                self.bindings_only = false;
            }
            _ => {
                self.controls = "keyboard".into();
                self.mnk = true;
                self.mouse_capture = true;
                self.bindings_only = true;
            }
        }
    }

    /// Parses `DARNER_PAD_BUTTONS` (12 or 16 comma-separated HID button indices); returns zeros when auto.
    pub fn parse_pad_buttons(&self) -> [u16; 16] {
        let mut out = [0u16; 16];
        let nums: Vec<u16> = self
            .pad_buttons
            .split(',')
            .filter_map(|s| s.trim().parse::<u16>().ok())
            .collect();
        if nums.len() == 12 || nums.len() == 16 {
            for (i, v) in nums.into_iter().take(16).enumerate() {
                out[i] = v;
            }
        }
        out
    }

    /// Updates a single slot (0..16) in `DARNER_PAD_BUTTONS`.
    /// When currently auto (empty), seeds the remaining slots from the default PlayStation/HID layout first.
    pub fn set_pad_button(&mut self, index: usize, btn_num: u16) {
        if index >= 16 {
            return;
        }
        let mut arr = if self.pad_buttons.trim().is_empty() {
            [3, 2, 4, 1, 5, 6, 7, 8, 9, 10, 11, 12, 0, 0, 0, 0]
        } else {
            self.parse_pad_buttons()
        };
        arr[index] = btn_num.min(32);
        let len = if arr[12..].iter().all(|&n| n == 0) { 12 } else { 16 };
        self.pad_buttons = arr[..len].iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    }

    pub fn apply_pad_layout_preset(&mut self, preset_id: &str) {
        self.pad_buttons = match preset_id {
            "ps" => "3,2,4,1,5,6,7,8,9,10,11,12".into(),
            "dinput" => "2,3,1,4,5,6,7,8,9,10,11,12".into(),
            "switch" => "1,2,3,4,5,6,7,8,9,10,11,12".into(),
            "xbox_bt" => "1,2,4,5,7,8,0,0,11,12,14,15".into(),
            _ => String::new(),
        };
    }

    pub fn leave_out_value(&self) -> &'static str {
        if self.face_mesh_fix {
            "731a39171b568298"
        } else {
            "02384a60fda6f2d0,731a39171b568298"
        }
    }

    pub fn apply_preset(&mut self, preset: ProfilePreset) {
        self.ambient_light = true;
        self.ambient_air = true;
        self.rt_mode = "off".into();
        self.reflex = "boost".into();
        self.fps_limit = match preset {
            ProfilePreset::High | ProfilePreset::Ultra | ProfilePreset::MaxFps => 120,
            _ => 60,
        };
        self.dlss_preset = "auto".into();
        self.fg_type = "auto".into();
        self.submit_split = 0;
        self.off_line = false;
        self.probe_neutral = true;
        match preset {
            ProfilePreset::Auto => {
                self.console = "series-s".into();
                self.s_res = "626".into();
                self.res = "1080to1440".into();
                self.dlss_mode = "balanced".into();
                self.framegen = "0".into();
                self.texture_quality = "half".into();
                self.texture_room_pct = 88;
            }
            ProfilePreset::Low => {
                self.console = "series-s".into();
                self.s_res = "540".into();
                self.res = "1080to1440".into();
                self.dlss_mode = "performance".into();
                self.framegen = "0".into();
                self.texture_quality = "low".into();
                self.texture_room_pct = 84;
                self.ambient_light = false;
                self.ambient_air = false;
            }
            ProfilePreset::Medium => {
                self.console = "series-s".into();
                self.s_res = "720".into();
                self.res = "1080to1440".into();
                self.dlss_mode = "balanced".into();
                self.framegen = "0".into();
                self.texture_quality = "half".into();
                self.texture_room_pct = 88;
            }
            ProfilePreset::High => {
                self.console = "series-x".into();
                self.s_res = "720".into();
                self.res = "1080to1440".into();
                self.dlss_mode = "quality".into();
                self.framegen = "0".into();
                self.texture_quality = "medium".into();
                self.texture_room_pct = 88;
            }
            ProfilePreset::Ultra => {
                self.console = "series-x".into();
                self.s_res = "720".into();
                self.res = "1440".into();
                self.dlss_mode = "quality".into();
                self.framegen = "0".into();
                self.texture_quality = String::new();
                self.texture_room_pct = 90;
            }
            ProfilePreset::MaxFps => {
                self.console = "series-s".into();
                self.s_res = "540".into();
                self.res = "1080to1440".into();
                self.dlss_mode = "performance".into();
                self.framegen = "2".into();
                self.texture_quality = "half".into();
                self.texture_room_pct = 82;
                self.ambient_light = false;
                self.ambient_air = false;
            }
        }
    }

    /// Applies hardware-safe CPU, GPU-vendor, VRAM, and RAM constraints on top of the active preset
    /// so every preset works reliably across NVIDIA/AMD/Intel GPUs and low/mid/high PC specs.
    pub fn apply_hardware_constraints(&mut self, hw: &HardwareSnapshot) {
        let threads = hw.logical_threads.max(2);
        let vram = hw.gpu_vram_gb;
        let ram = hw.ram_total_gb;
        let gpu_low = hw.gpu_name.to_ascii_lowercase();
        let is_nvidia = hw.gpu_vendor == GpuVendor::Nvidia;
        let is_rtx = is_nvidia && (gpu_low.contains("rtx") || gpu_low.contains("blackwell"));
        let rtx_gen = if is_rtx { parse_rtx_series(&hw.gpu_name) } else { None };
        let supports_dlss_fg = is_rtx && rtx_gen.is_some_and(|g| g >= 40);

        // 1. Scale CPU thread workers cleanly (keep DirectStorage decompression parallel enough to avoid multi-minute asset loads)
        let (thin, wide, dstorage, under, land, pipe) = if threads <= 4 {
            (2, 2, 2, 2, 2, 1)
        } else if threads <= 8 {
            (3, 2, 4, 3, 2, 1)
        } else if threads <= 16 {
            (5, 4, 6, 5, 4, 2)
        } else {
            (8, 4, 8, 6, 6, 3)
        };
        if self.extreme_pipeline_wait_ms == 0 {
            self.extreme_pipeline_wait_ms = 16;
        }
        self.thin_threads = thin;
        self.wide_threads = wide;
        self.dstorage_workers = dstorage;
        self.under_threads = under;
        self.land_threads = land;
        self.pipeline_workers = pipe;
        self.fast_cores = false;
        self.placed_order = true;
        self.placed_fills = true;
        self.card_forward = false;
        self.gpu_detile = true;
        self.held_levels = true;
        // DARNER_LEVELS_ON_DEMAND=1 breaks foliage; experimental flags (CATCHUP_FULL, PACK_SMALL, PRESENT_SENT, PLACED_REUSE) stay off for flicker safety.
        self.levels_on_demand = false;
        self.texture_catchup_full = false;
        self.wait_resident = "textures".into();
        self.pack_small = false;
        self.present_sent = false;
        self.placed_reuse = false;

        // 2. Vendor-safe upscaling, Reflex, FrameGen, and Streamline hooks
        if is_rtx {
            if self.reflex == "off" {
                self.reflex = "boost".into();
            }
            self.streamline_present = true;
            if vram > 0.0 && vram < 6.5 && matches!(self.dlss_mode.as_str(), "quality" | "dlaa") {
                self.dlss_mode = "performance".into();
            } else if vram > 0.0 && vram < 9.5 && self.dlss_mode == "dlaa" {
                self.dlss_mode = "balanced".into();
            }
            // RTX 20/30 lack hardware DLSS FG: switch generator to universal MVFG instead of dead DLSS FG.
            if !supports_dlss_fg {
                if self.framegen != "0" {
                    self.fg_type = "mvfg".into();
                } else {
                    self.framegen = "0".into();
                }
            }
        } else if is_nvidia {
            // Non-RTX NVIDIA (e.g. GTX 10/16 series): keep Reflex/Present; Extreme uses FSR + MVFG automatically.
            self.reflex = "on".into();
            self.streamline_present = true;
            if self.dlss_mode == "dlaa" {
                self.dlss_mode = "balanced".into();
            }
            if self.framegen != "0" {
                self.fg_type = "mvfg".into();
            }
        } else {
            // AMD Radeon / Intel Arc: disable NVIDIA-only Reflex/Streamline overhead; Extreme auto-selects FSR + MVFG.
            self.reflex = "off".into();
            self.streamline_present = false;
            if self.dlss_mode == "dlaa" {
                self.dlss_mode = "balanced".into();
            }
            if self.framegen != "0" {
                self.fg_type = "mvfg".into();
            }
        }

        // 3. Cap 16 GB RAM PCs (Windows reports ~15.7-16.0 GB) to avoid pagefile thrashing & OOM swaps
        let is_low_ram = ram > 0.0 && ram <= 16.5;
        let is_mid_ram = ram > 0.0 && ram <= 24.5;
        if is_low_ram {
            self.console = "series-s".into();
            self.res = "1080to1440".into();
            if self.s_res != "360" && self.s_res != "540" {
                self.s_res = "540".into();
            }
            self.texture_quality = "low".into();
            self.ambient_light = false;
            self.ambient_air = false;
            self.pipeline_workers = 1;
            self.allocator_trim_s = if ram < 14.0 { 15 } else { 20 };
            self.ram_trim = "soft".into();
            self.shared_pressure = true;
            if is_rtx && matches!(self.dlss_mode.as_str(), "quality" | "dlaa") {
                self.dlss_mode = "balanced".into();
            }
        } else if ram > 0.0 {
            self.allocator_trim_s = if ram < 24.0 { 20 } else { 30 };
            self.ram_trim = if is_mid_ram { "soft".into() } else { "0".into() };
            self.shared_pressure = is_mid_ram;
        }

        // 4. Guard GPU memory pool & texture room against real DXGI VRAM ceilings without cross-overflowing to RAM swap
        let fg_active = self.framegen != "0";
        if vram > 0.0 && vram < 5.5 {
            self.texture_quality = "low".into();
            self.scratch_card = "0".into();
            self.windows_bar_mb = Some(256);
            self.memory_card_mb = Some(768);
            self.shared_pressure = true;
            self.card_buffers_min_kb = 256;
            self.texture_room_pct = self.texture_room_pct.clamp(80, 84);
        } else if vram > 0.0 && vram < 7.5 {
            if self.texture_quality.is_empty() || self.texture_quality == "medium" {
                self.texture_quality = "half".into();
            }
            self.scratch_card = "0".into();
            self.windows_bar_mb = Some(512);
            self.memory_card_mb = Some(1024);
            self.shared_pressure = true;
            self.card_buffers_min_kb = 256;
            self.texture_room_pct = self.texture_room_pct.clamp(82, 86);
        } else if vram > 0.0 && vram < 9.5 {
            // 8 GB VRAM cards (real Windows DXGI budget ~6.0-7.1 GB): clamp textures to low and prevent MFG 3x-6x VRAM blowout.
            if matches!(self.texture_quality.as_str(), "" | "medium" | "half") {
                self.texture_quality = "low".into();
            }
            if matches!(self.framegen.as_str(), "3" | "4" | "5" | "6") {
                self.framegen = "2".into();
            }
            if self.console == "series-x" {
                self.console = "series-s".into();
            }
            if self.res == "1440" || self.res == "4k" {
                self.res = "1080to1440".into();
            }
            if is_low_ram || self.s_res == "720" || self.s_res == "1080" {
                self.s_res = "540".into();
            }
            self.scratch_card = "0".into();
            self.windows_bar_mb = if ram == 0.0 || ram >= 20.5 { Some(0) } else { Some(256) };
            self.memory_card_mb = Some(1024);
            self.shared_pressure = is_mid_ram;
            self.card_buffers_min_kb = 256;
            self.texture_room_pct = if fg_active {
                self.texture_room_pct.min(82)
            } else {
                self.texture_room_pct.clamp(82, 86)
            };
        } else if vram >= 11.5 {
            self.scratch_card = "auto".into();
            self.windows_bar_mb = None;
            self.memory_card_mb = None;
            self.card_buffers_min_kb = 1024;
            self.texture_room_pct = if fg_active {
                self.texture_room_pct.clamp(84, 88)
            } else {
                self.texture_room_pct.clamp(88, 92)
            };
        } else {
            self.scratch_card = "auto".into();
            self.windows_bar_mb = None;
            self.memory_card_mb = None;
            self.card_buffers_min_kb = 512;
            self.texture_room_pct = if fg_active {
                self.texture_room_pct.min(82)
            } else {
                self.texture_room_pct.clamp(86, 90)
            };
        }
    }

    /// Applies the chosen preset AND immediately adapts threads, GPU hooks, and memory pools to `hw`.
    pub fn apply_preset_for_hardware(&mut self, preset: ProfilePreset, hw: &HardwareSnapshot) -> String {
        self.apply_preset(preset);
        self.apply_hardware_constraints(hw);
        let threads = hw.logical_threads.max(2);
        let vram_txt = if hw.gpu_vram_gb > 0.1 {
            format!("{:.0} ГБ VRAM", hw.gpu_vram_gb)
        } else {
            "VRAM н/д".to_owned()
        };
        format!(
            "Пресет {} адаптирован под {}T CPU · {} · {:.0} ГБ ОЗУ (DLSS: {}, текстуры: {})",
            preset.id(),
            threads,
            vram_txt,
            hw.ram_total_gb,
            self.dlss_mode,
            if self.texture_quality.is_empty() { "full" } else { &self.texture_quality }
        )
    }

    /// Dynamically tunes all engine, VRAM, thread, and upscaler parameters for the detected PC.
    pub fn apply_individual_optimization(&mut self, hw: &HardwareSnapshot) -> (ProfilePreset, String) {
        let cores = hw.physical_cores.max(1);
        let vram = hw.gpu_vram_gb;
        let ram = hw.ram_total_gb;
        let gpu_low = hw.gpu_name.to_ascii_lowercase();
        let is_rtx = hw.gpu_vendor == GpuVendor::Nvidia && (gpu_low.contains("rtx") || gpu_low.contains("blackwell"));
        let rtx_gen = if is_rtx { parse_rtx_series(&hw.gpu_name) } else { None };
        let supports_dlss_fg = is_rtx && rtx_gen.is_some_and(|g| g >= 40);
        let is_low_ram = ram > 0.0 && ram <= 16.5;

        let chosen_preset = if (vram > 0.0 && vram < 5.5) || is_low_ram {
            ProfilePreset::Low
        } else if vram >= 11.5 && cores >= 6 && ram >= 24.0 {
            ProfilePreset::High
        } else if vram >= 7.5 {
            ProfilePreset::Auto
        } else {
            ProfilePreset::Medium
        };

        let _ = self.apply_preset_for_hardware(chosen_preset, hw);
        if is_low_ram {
            self.texture_quality = "low".into();
            self.s_res = "540".into();
            self.ambient_light = false;
            self.ambient_air = false;
            self.framegen = "0".into();
            if is_rtx {
                self.dlss_mode = "performance".into();
            }
            self.texture_room_pct = if vram > 0.0 && vram < 7.5 { 84 } else { 86 };
        } else if vram >= 11.5 {
            self.texture_quality = "medium".into();
            if supports_dlss_fg && ram >= 24.0 {
                self.framegen = "2".into();
                self.texture_room_pct = 86;
            } else {
                self.framegen = "0".into();
                self.texture_room_pct = 90;
            }
        } else if vram >= 7.5 {
            // Laptop/desktop 8 GB cards (6.2-6.5 GB DXGI budget) overflow VRAM with half textures & BAR windows; default to low + safe room.
            self.texture_quality = "low".into();
            self.texture_room_pct = 85;
            self.s_res = "540".into();
            self.framegen = "0".into();
            if is_rtx {
                self.dlss_mode = "balanced".into();
            }
        } else if vram >= 5.5 {
            self.texture_quality = "low".into();
            self.texture_room_pct = 84;
            self.s_res = "540".into();
            self.framegen = "0".into();
        }

        // Universal low-latency bus & anti-flicker optimizations (SUBMIT_SPLIT=0, WAIT_RESIDENT=textures, unstable flags off)
        self.dstorage_staging_next = true;
        self.fast_cores = false;
        self.submit_split = 0;
        self.off_line = false;
        self.placed_reuse = false;
        self.wait_resident = "textures".into();
        self.indirect_merge = true;
        self.port_constants = true;
        self.card_forward = false;
        self.scratch_card = if vram > 0.0 && vram < 11.5 { "0".into() } else { "auto".into() };
        self.ask_fast = true;
        self.ask_line = true;
        self.send_onepass = true;
        self.pack_small = false;
        self.refresh_add_sift = true;
        self.present_sent = false;
        self.fullscreen = true;
        self.tearing = true;
        if self.is_gamepad_mode() {
            let mode = self.controls.clone();
            self.set_input_mode(&mode);
        } else {
            self.set_input_mode("keyboard");
        }
        self.ime_english = true;
        self.drive_space_rb = true;
        self.levels_on_demand = false;
        self.texture_catchup_full = false;
        self.probe_neutral = true;

        // Extreme 1.4.0+ native performance defaults scaled to CPU/RAM
        self.extreme_copy_memo = true;
        self.extreme_descriptor_stripes = if ram >= 24.0 { 2 } else { 1 };
        self.extreme_keep_world_load = true;
        self.extreme_quad_prewarm = ram >= 15.0;
        if self.extreme_pipeline_wait_ms == 0 {
            self.extreme_pipeline_wait_ms = 16;
        }
        self.extreme_dstorage_staging_mb = 0; // Auto 48/64/96/128 MiB in kernel 1.4.0
        self.extreme_dsp_reverb = cores >= 6; // On 4-core CPUs, bypassing CPU convolution reverb frees render cycles

        let threads = hw.logical_threads.max(2);
        let vram_txt = if vram > 0.1 { format!("{vram:.0} ГБ VRAM") } else { "VRAM н/д".to_owned() };
        let final_summary = format!(
            "Подобран профиль {} ({}T CPU · {} · {:.0} ГБ ОЗУ · DLSS: {})",
            chosen_preset.id(),
            threads,
            vram_txt,
            ram,
            self.dlss_mode
        );
        (chosen_preset, final_summary)
    }

    /// Migrates saved settings from launcher v1.0.8 or earlier so flicker/VRAM/swap issues
    /// (SUBMIT_SPLIT=2, missing Probe Neutral, WAIT_RESIDENT=0, PACK_SMALL=1, 8GB BAR caps) are healed.
    pub fn migrate_from_older_schema(&mut self, hw: &HardwareSnapshot, selected_profile: &str) {
        self.levels_on_demand = false;
        self.texture_catchup_full = false;
        self.wait_resident = "textures".into();
        self.pack_small = false;
        self.present_sent = false;
        self.placed_reuse = false;
        self.card_forward = false;
        self.submit_split = 0;
        self.off_line = false;
        self.probe_neutral = true;
        self.fast_cores = false;
        self.allocator_trim_s = if hw.ram_total_gb > 0.0 && hw.ram_total_gb <= 16.5 { 15 } else { 20 };
        if hw.logical_threads >= 8 && self.dstorage_workers <= 2 {
            self.dstorage_workers = 4;
        }
        if self.extreme_pipeline_wait_ms == 0 {
            self.extreme_pipeline_wait_ms = 16;
        }
        if selected_profile == "auto" {
            let _ = self.apply_individual_optimization(hw);
            return;
        }
        let vram = hw.gpu_vram_gb;
        let ram = hw.ram_total_gb;
        let is_rtx = hw.gpu_vendor == GpuVendor::Nvidia && hw.gpu_name.to_ascii_lowercase().contains("rtx");
        let supports_dlss_fg = is_rtx && parse_rtx_series(&hw.gpu_name).is_some_and(|g| g >= 40);
        let unsafe_fg = self.framegen != "0"
            && (!supports_dlss_fg || (vram > 0.0 && vram < 9.5) || (ram > 0.0 && ram <= 16.5));
        let starved_room = self.framegen == "0" && self.texture_room_pct < 82;
        if unsafe_fg || starved_room || (ram > 0.0 && ram <= 24.5) || (vram > 0.0 && vram < 9.5) {
            self.apply_hardware_constraints(hw);
        }
    }

    /// Guards `auto` profile on <=8 GB VRAM GPUs against stale/imported `Full` textures or FrameGen
    /// (which exhaust VRAM during fast driving and cause black flickering textures).
    /// Returns `true` if any unsafe setting was corrected.
    pub fn enforce_profile_hardware_safety(&mut self, hw: &HardwareSnapshot, selected_profile: &str) -> bool {
        let vram = hw.gpu_vram_gb;
        let is_low_vram = vram > 0.0 && vram < 9.5;
        if selected_profile != "auto" && !is_low_vram {
            return false;
        }
        let before = (
            self.texture_quality.clone(),
            self.framegen.clone(),
            self.console.clone(),
            self.s_res.clone(),
            self.res.clone(),
            self.texture_room_pct,
        );
        self.apply_hardware_constraints(hw);
        if selected_profile == "auto" && is_low_vram && self.framegen != "0" {
            self.framegen = "0".into();
        }
        before
            != (
                self.texture_quality.clone(),
                self.framegen.clone(),
                self.console.clone(),
                self.s_res.clone(),
                self.res.clone(),
                self.texture_room_pct,
            )
    }

    /// Adaptive post-session calibration targeting stable >= 30 gameplay FPS without VRAM overflow.
    pub fn calibrate_from_log(&mut self, analysis: &LogAnalysis, hw: &HardwareSnapshot) -> CalibrationResult {
        let gp_stats = analysis.gameplay_fps_stats();
        let no_room = analysis.no_room_count;
        let vram = hw.gpu_vram_gb;
        let ram = hw.ram_total_gb;
        let Some((avg_fps, samples)) = gp_stats else {
            if no_room < 3 {
                return CalibrationResult::Skipped;
            }
            return self.apply_vram_step_down(no_room, vram);
        };

        let gpu_low = hw.gpu_name.to_ascii_lowercase();
        let is_rtx = hw.gpu_vendor == GpuVendor::Nvidia && (gpu_low.contains("rtx") || gpu_low.contains("blackwell"));
        let rtx_gen = if is_rtx { parse_rtx_series(&hw.gpu_name) } else { None };
        let fg_safe_hw = is_rtx
            && rtx_gen.is_some_and(|g| g >= 40)
            && (vram == 0.0 || vram >= 9.5)
            && (ram == 0.0 || ram > 16.5);

        let mut changes: Vec<String> = Vec::new();

        // 1. Eliminate VRAM queue exhaustion ("no room, new textures wait") first.
        if no_room >= 3
            && let Some(desc) = self.step_down_vram(vram)
        {
            changes.push(desc);
        }

        // 2. If gameplay FPS is below 28 FPS, step down cost by one clear notch per session.
        if avg_fps < 28.0 {
            if self.dlss_mode == "dlaa" && is_rtx {
                self.dlss_mode = "balanced".into();
                changes.push("DLSS: DLAA -> Balanced".into());
            } else if fg_safe_hw && no_room == 0 && self.framegen == "0" {
                self.framegen = "2".into();
                changes.push("FrameGen: Выкл -> 2×".into());
            } else if step_along_ladder(&mut self.s_res, &["1080", "720", "626", "540"]) {
                changes.push(format!("Сцена: {}p", self.s_res));
            } else if is_rtx && step_along_ladder(&mut self.dlss_mode, &["quality", "balanced", "performance"]) {
                changes.push(format!("DLSS: {}", self.dlss_mode));
            } else if self.ambient_light || self.ambient_air {
                self.ambient_light = false;
                self.ambient_air = false;
                changes.push("Ambient-освещение/дымка: Выкл".into());
            } else if step_along_ladder(&mut self.texture_quality, &["", "medium", "half", "low"]) {
                let lbl = if self.texture_quality.is_empty() { "Full" } else { &self.texture_quality };
                changes.push(format!("Текстуры: {lbl}"));
            }
            if !changes.is_empty() {
                return CalibrationResult::Adjusted(format!(
                    "Авто-калибровка ({avg_fps:.1} FPS / {samples} зам., VRAM overflow={no_room}): {}",
                    changes.join(", ")
                ));
            }
            return CalibrationResult::Maintained(format!(
                "Авто-калибровка: {avg_fps:.1} FPS — профиль уже на минимальном пресете"
            ));
        }

        if !changes.is_empty() {
            return CalibrationResult::Adjusted(format!(
                "Авто-калибровка ({avg_fps:.1} FPS, VRAM overflow={no_room}): {}",
                changes.join(", ")
            ));
        }

        // 3. Headroom >= 45 FPS and zero VRAM overflow -> step quality up safely ("по нарастающей").
        if avg_fps >= 45.0 && no_room == 0 {
            let is_low_ram = ram > 0.0 && ram <= 16.5;
            let max_s_res: &[&str] = if is_low_ram || (vram > 0.0 && vram < 7.5) {
                &["360", "540", "626"]
            } else {
                &["360", "540", "626", "720"]
            };
            if step_along_ladder(&mut self.s_res, max_s_res) {
                changes.push(format!("Сцена: {}p", self.s_res));
            } else if is_rtx && step_along_ladder(&mut self.dlss_mode, &["ultraperformance", "performance", "balanced", "quality"]) {
                changes.push(format!("DLSS: {}", self.dlss_mode));
            } else if !is_low_ram && self.texture_quality == "low" && (vram == 0.0 || vram >= 7.5) {
                self.texture_quality = "half".into();
                changes.push("Текстуры: Half".into());
            } else if !is_low_ram && self.texture_quality == "half" && vram >= 11.5 {
                self.texture_quality = "medium".into();
                changes.push("Текстуры: Medium".into());
            }
            if !changes.is_empty() {
                return CalibrationResult::Adjusted(format!(
                    "Авто-калибровка +качество ({avg_fps:.1} FPS, VRAM в норме): {}",
                    changes.join(", ")
                ));
            }
        }

        CalibrationResult::Maintained(format!(
            "Авто-калибровка: стабильные {avg_fps:.1} FPS без переполнения VRAM — настройки сохранены"
        ))
    }

    fn apply_vram_step_down(&mut self, no_room: usize, vram_gb: f64) -> CalibrationResult {
        if let Some(desc) = self.step_down_vram(vram_gb) {
            CalibrationResult::Adjusted(format!(
                "Авто-калибровка (VRAM overflow={no_room}): {desc}"
            ))
        } else {
            CalibrationResult::Skipped
        }
    }

    fn step_down_vram(&mut self, vram_gb: f64) -> Option<String> {
        if self.framegen != "0" {
            self.framegen = "0".into();
            self.texture_room_pct = if vram_gb > 0.0 && vram_gb < 7.5 { 84 } else { 88 };
            Some(format!("FrameGen: Выкл, Texture Room: {}%", self.texture_room_pct))
        } else if step_along_ladder(&mut self.texture_quality, &["", "medium", "half", "low"]) {
            Some(format!("Текстуры: {}", self.texture_quality))
        } else if step_along_ladder(&mut self.s_res, &["1080", "720", "626", "540"]) {
            Some(format!("Сцена: {}p", self.s_res))
        } else if self.ambient_light || self.ambient_air {
            self.ambient_light = false;
            self.ambient_air = false;
            Some("Ambient-освещение/дымка: Выкл".into())
        } else if self.texture_room_pct > 86 {
            self.texture_room_pct = self.texture_room_pct.saturating_sub(2).max(86);
            Some(format!("Texture Room: {}%", self.texture_room_pct))
        } else {
            None
        }
    }

    pub fn load_from_file(path: &Path) -> Self {
        let mut s = Self::default();
        let Ok(raw) = std::fs::read_to_string(path) else {
            return s;
        };
        s.parse_text(&raw);
        s
    }

    pub fn parse_text(&mut self, raw: &str) {
        let mut map = BTreeMap::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                map.insert(k.trim().to_owned(), v.trim().trim_matches(['"', '\'', '`']).to_owned());
            }
        }
        let get = |k: &str| map.get(k).map(String::as_str);
        let flag = |k: &str, cur: bool| match get(k) {
            Some("1" | "true") => true,
            Some("0" | "false" | "") => false,
            _ => cur,
        };
        if let Some(v) = get("DARNER_MENU_CONSOLE") { self.console = v.to_owned(); }
        if let Some(v) = get("DARNER_MENU_RES") { self.res = v.to_owned(); }
        if let Some(v) = get("DARNER_MENU_S_RES") { self.s_res = v.to_owned(); }
        if let Some(v) = get("DARNER_MENU_DLSS") { self.dlss_mode = v.to_owned(); }
        if let Some(v) = get("DARNER_DLSS_PRESET") { self.dlss_preset = v.to_owned(); }
        if let Some(v) = get("DARNER_MENU_FRAMEGEN") { self.framegen = v.to_owned(); }
        if let Some(v) = get("DARNER_MENU_FG_TYPE") { self.fg_type = v.to_owned(); }
        if let Some(v) = get("DARNER_MENU_RT") { self.rt_mode = v.to_owned(); }
        if let Some(v) = get("DARNER_REFLEX") { self.reflex = if v.is_empty() { "off".into() } else { v.to_owned() }; }
        if let Some(v) = get("DARNER_MENU_FPS").and_then(|n| n.parse().ok()) { self.fps_limit = v; }
        if let Some(v) = get("DARNER_TEXTURE_QUALITY") { self.texture_quality = v.to_owned(); }
        if let Some(v) = get("DARNER_TEXTURE_ROOM_PERCENT").and_then(|n| n.parse().ok()) { self.texture_room_pct = v; }
        self.held_levels = flag("DARNER_HELD_LEVELS", self.held_levels);
        self.levels_on_demand = flag("DARNER_LEVELS_ON_DEMAND", self.levels_on_demand);
        self.texture_catchup_full = flag("DARNER_TEXTURE_CATCHUP_FULL", self.texture_catchup_full);
        if let Some(v) = get("DARNER_SCRATCH_CARD") { self.scratch_card = v.to_owned(); }
        if let Some(v) = get("DARNER_THIN_THREADS").and_then(|n| n.parse().ok()) { self.thin_threads = v; }
        if let Some(v) = get("DARNER_WIDE_THREADS").and_then(|n| n.parse().ok()) { self.wide_threads = v; }
        if let Some(v) = get("DARNER_PIPELINE_WORKERS").and_then(|n| n.parse().ok()) { self.pipeline_workers = v; }
        if let Some(v) = get("DARNER_DSTORAGE_WORKERS").and_then(|n| n.parse().ok()) { self.dstorage_workers = v; }
        if let Some(v) = get("DARNER_UNDER_THREADS").and_then(|n| n.parse().ok()) { self.under_threads = v; }
        if let Some(v) = get("DARNER_LAND_THREADS").and_then(|n| n.parse().ok()) { self.land_threads = v; }
        self.dstorage_staging_next = flag("DARNER_DSTORAGE_STAGING_NEXT", self.dstorage_staging_next);
        self.fast_cores = flag("DARNER_FAST_CORES", self.fast_cores);
        if let Some(v) = get("DARNER_SUBMIT_SPLIT").and_then(|n| n.parse().ok()) { self.submit_split = v; }
        self.off_line = flag("DARNER_OFF_LINE", self.off_line);
        self.placed_reuse = flag("DARNER_PLACED_REUSE", self.placed_reuse);
        self.placed_order = flag("DARNER_PLACED_ORDER", self.placed_order);
        self.placed_fills = flag("DARNER_PLACED_FILLS", self.placed_fills);
        self.card_forward = flag("DARNER_CARD_FORWARD", self.card_forward);
        self.gpu_detile = flag("DARNER_GPU_DETILE", self.gpu_detile);
        if let Some(v) = get("DARNER_WAIT_RESIDENT") {
            self.wait_resident = match v {
                "1" | "true" => "1".into(),
                "0" | "false" => "0".into(),
                "textures" => "textures".into(),
                _ => self.wait_resident.clone(),
            };
        }
        self.indirect_merge = flag("DARNER_INDIRECT_MERGE", self.indirect_merge);
        self.port_constants = flag("DARNER_PORT_CONSTANTS", self.port_constants);
        if let Some(v) = get("DARNER_CARD_BUFFERS_MIN_KB").and_then(|n| n.parse().ok()) { self.card_buffers_min_kb = v; }
        if let Some(v) = get("DARNER_ALLOCATOR_TRIM_S").and_then(|n| n.parse().ok()) { self.allocator_trim_s = v; }
        if let Some(v) = get("DARNER_RAM_TRIM") { self.ram_trim = v.to_owned(); }
        self.windows_bar_mb = get("DARNER_WINDOWS_BAR_MB").and_then(|n| n.parse().ok());
        self.memory_card_mb = get("DARNER_MEMORY_CARD_MB").and_then(|n| n.parse().ok());
        self.shared_pressure = flag("DARNER_SHARED_PRESSURE", self.shared_pressure);
        self.ask_fast = flag("DARNER_ASK_FAST", self.ask_fast);
        self.ask_line = flag("DARNER_ASK_LINE", self.ask_line);
        self.send_onepass = flag("DARNER_SEND_ONEPASS", self.send_onepass);
        self.pack_small = flag("DARNER_PACK_SMALL", self.pack_small);
        self.refresh_add_sift = flag("DARNER_REFRESH_ADD_SIFT", self.refresh_add_sift);
        self.present_sent = flag("DARNER_PRESENT_SENT", self.present_sent);
        self.fullscreen = flag("DARNER_FULLSCREEN", self.fullscreen);
        self.tearing = flag("DARNER_TEARING", self.tearing);
        self.streamline_present = flag("DARNER_STREAMLINE_PRESENT", self.streamline_present);
        self.skip_bink = flag("DARNER_SKIP_BINK", self.skip_bink);
        if let Some(v) = get("DARNER_LEAVE_OUT") {
            self.face_mesh_fix = !v.contains("02384a60fda6f2d0");
        }
        if let Some(v) = get("DARNER_AMBIENT") { self.ambient_light = !v.is_empty() && v != "0"; }
        if let Some(v) = get("DARNER_PROBE_NEUTRAL") { self.probe_neutral = !v.is_empty() && v != "0"; }
        if let Some(v) = get("DARNER_AMBIENT_AIR") { self.ambient_air = !v.is_empty() && v != "0"; }
        if let Some(v) = get("DARNER_CONTROLS") { self.controls = v.to_owned(); }
        if let Some(v) = get("DARNER_PROMPTS") {
            self.pad_prompts = if v.is_empty() { "auto".into() } else { v.to_owned() };
        }
        if let Some(v) = get("DARNER_DUALSENSE") {
            self.dualsense_mode = if v.is_empty() { "auto".into() } else { v.to_owned() };
        }
        self.generic_pads = flag("DARNER_GENERIC_PADS", self.generic_pads);
        if let Some(v) = get("DARNER_PAD_BUTTONS") { self.pad_buttons = v.to_owned(); }
        self.mnk = flag("DARNER_MNK", self.mnk);
        self.mouse_capture = flag("DARNER_MOUSE_CAPTURE", self.mouse_capture);
        self.ime_english = flag("DARNER_IME_ENGLISH", self.ime_english);
        self.bindings_only = flag("DARNER_BINDINGS_ONLY", self.bindings_only);
        self.drive_space_rb = flag("DARNER_DRIVE_SPACE_RB", self.drive_space_rb);
        self.zero_stutter = flag("DARNER_TEXTURE_NO_WAIT", self.zero_stutter);
        self.clean_lighting = flag("DARNER_AMBIENT_CHROMA_SCRUB", self.clean_lighting);
        if let Some(v) = get("DARNER_MOUSE_SENS").and_then(|n| n.parse().ok()) { self.mouse_sens = v; }
        if let Some(v) = get("DARNER_WHEEL_SENS").and_then(|n| n.parse().ok()) { self.wheel_sens = v; }
        if let Some(v) = get("DARNER_MAP_DRAG_SENS").and_then(|n| n.parse().ok()) { self.map_drag_sens = v; }
        self.invert_y = flag("DARNER_MOUSE_INVERT_Y", self.invert_y);
        self.vehicle_autocenter_off = flag("DARNER_VEHICLE_CAM_AUTOCENTER_OFF", self.vehicle_autocenter_off);
        self.keyboard_driving = flag("DARNER_KEYBOARD_DRIVING", self.keyboard_driving);
        self.flight_mouse = flag("DARNER_FLIGHT_MOUSE", self.flight_mouse);
        self.lmb_melee = flag("DARNER_LMB_MELEE", self.lmb_melee);
        if let Some(v) = get("EXTREME_SHARPENING") { self.sharpening = v.to_owned(); }
        if let Some(v) = get("EXTREME_EXPOSURE") { self.exposure = v.to_owned(); }
        self.first_person = flag("EXTREME_FIRST_PERSON", self.first_person);
        if let Some(v) = get("EXTREME_HUD_PLACEMENT") { self.hud_placement = v.to_owned(); }
        if let Some(v) = get("EXTREME_HUD_SCALE") { self.hud_scale = v.to_owned(); }
        self.nvapi_cvv = flag("EXTREME_NVAPI_CVV", self.nvapi_cvv);
        if let Some(v) = get("EXTREME_LANG") { self.extreme_lang = v.to_owned(); }
        self.extreme_copy_memo = flag("EXTREME_COPY_MEMO", self.extreme_copy_memo);
        if let Some(v) = get("EXTREME_DESCRIPTOR_STRIPES").and_then(|n| n.parse().ok()) {
            self.extreme_descriptor_stripes = v;
        }
        self.extreme_keep_world_load = flag("EXTREME_KEEP_WORLD_LOAD", self.extreme_keep_world_load);
        self.extreme_quad_prewarm = flag("EXTREME_QUAD_PREWARM", self.extreme_quad_prewarm);
        if let Some(v) = get("EXTREME_PIPELINE_WAIT_MS").and_then(|n| n.parse().ok()) {
            self.extreme_pipeline_wait_ms = v;
        }
        self.extreme_host_float = flag("EXTREME_HOST_FLOAT", self.extreme_host_float);
        self.extreme_dsp_reverb = flag("EXTREME_DSP_REVERB", self.extreme_dsp_reverb);
        if let Some(v) = get("EXTREME_DSTORAGE_STAGING_MB").and_then(|n| n.parse().ok()) {
            self.extreme_dstorage_staging_mb = v;
        }
        self.extreme_title_memory = flag("EXTREME_TITLE_MEMORY", self.extreme_title_memory);

        let known: &[&str] = &[
            "DARNER_MENU_CONSOLE", "DARNER_MENU_RES", "DARNER_MENU_S_RES", "DARNER_MENU_DLSS",
            "DARNER_DLSS_PRESET", "DARNER_MENU_FRAMEGEN", "DARNER_MENU_FG_TYPE", "DARNER_MENU_RT",
            "DARNER_REFLEX", "DARNER_MENU_FPS", "DARNER_TEXTURE_QUALITY", "DARNER_TEXTURE_ROOM_PERCENT",
            "DARNER_HELD_LEVELS", "DARNER_LEVELS_ON_DEMAND", "DARNER_TEXTURE_CATCHUP_FULL", "DARNER_SCRATCH_CARD",
            "DARNER_THIN_THREADS", "DARNER_WIDE_THREADS", "DARNER_PIPELINE_WORKERS",
            "DARNER_DSTORAGE_WORKERS", "DARNER_UNDER_THREADS", "DARNER_LAND_THREADS",
            "DARNER_DSTORAGE_STAGING_NEXT", "DARNER_FAST_CORES",
            "DARNER_SUBMIT_SPLIT", "DARNER_OFF_LINE", "DARNER_PLACED_REUSE",
            "DARNER_PLACED_ORDER", "DARNER_PLACED_FILLS", "DARNER_CARD_FORWARD", "DARNER_GPU_DETILE",
            "DARNER_WAIT_RESIDENT",
            "DARNER_INDIRECT_MERGE", "DARNER_PORT_CONSTANTS", "DARNER_CARD_BUFFERS_MIN_KB",
            "DARNER_ALLOCATOR_TRIM_S", "DARNER_RAM_TRIM", "DARNER_WINDOWS_BAR_MB",
            "DARNER_MEMORY_CARD_MB", "DARNER_SHARED_PRESSURE",
            "DARNER_ASK_FAST", "DARNER_ASK_LINE", "DARNER_SEND_ONEPASS",
            "DARNER_PACK_SMALL", "DARNER_REFRESH_ADD_SIFT", "DARNER_PRESENT_SENT",
            "DARNER_FULLSCREEN", "DARNER_TEARING", "DARNER_STREAMLINE_PRESENT", "DARNER_SKIP_BINK", "DARNER_LEAVE_OUT",
            "DARNER_AMBIENT", "DARNER_PROBE_NEUTRAL", "DARNER_AMBIENT_AIR", "DARNER_CONTROLS",
            "DARNER_PROMPTS", "DARNER_DUALSENSE", "DARNER_GENERIC_PADS", "DARNER_PAD_BUTTONS",
            "DARNER_MNK",
            "DARNER_MOUSE_CAPTURE", "DARNER_IME_ENGLISH", "DARNER_BINDINGS_ONLY", "DARNER_DRIVE_SPACE_RB",
            "DARNER_MOUSE_SENS", "DARNER_WHEEL_SENS", "DARNER_MAP_DRAG_SENS",
            "DARNER_MOUSE_INVERT_Y", "DARNER_VEHICLE_CAM_AUTOCENTER_OFF", "DARNER_KEYBOARD_DRIVING",
            "DARNER_FLIGHT_MOUSE", "DARNER_LMB_MELEE",
            "EXTREME_SHARPENING", "EXTREME_EXPOSURE", "EXTREME_FIRST_PERSON",
            "EXTREME_HUD_PLACEMENT", "EXTREME_HUD_SCALE", "EXTREME_NVAPI_CVV", "EXTREME_LANG",
            "EXTREME_COPY_MEMO", "EXTREME_DESCRIPTOR_STRIPES", "EXTREME_KEEP_WORLD_LOAD",
            "EXTREME_QUAD_PREWARM", "EXTREME_PIPELINE_WAIT_MS", "EXTREME_HOST_FLOAT",
            "EXTREME_DSP_REVERB", "EXTREME_DSTORAGE_STAGING_MB", "EXTREME_TITLE_MEMORY",
        ];
        self.extra.clear();
        let is_builtin_default = |k: &str, v: &str| {
            ZERO_STUTTER_KV
                .iter()
                .chain(CLEAN_LIGHTING_KV.iter())
                .any(|&(dk, dv)| dk == k && dv == v)
        };
        for (k, v) in map {
            if !known.contains(&k.as_str()) && !is_builtin_default(&k, &v) {
                self.extra.insert(k, v);
            }
        }
    }

    pub fn to_kv_map(&self) -> BTreeMap<String, String> {
        let mut m = self.extra.clone();
        let b = |v: bool| if v { "1".to_owned() } else { "0".to_owned() };
        m.insert("DARNER_MENU_SETTINGS_VERSION".into(), "2".into());
        m.insert("DARNER_MENU_AUTO_OFFERED".into(), "1".into());
        m.insert("DARNER_MENU_PRESET".into(), "custom".into());
        m.insert("DARNER_MENU_CONSOLE".into(), self.console.clone());
        m.insert("DARNER_MENU_RES".into(), self.res.clone());
        m.insert("DARNER_MENU_S_RES".into(), self.s_res.clone());
        m.insert("DARNER_MENU_DLSS".into(), self.dlss_mode.clone());
        m.insert("DARNER_DLSS_PRESET".into(), self.dlss_preset.clone());
        m.insert("DARNER_MENU_FRAMEGEN".into(), self.framegen.clone());
        m.insert("DARNER_MENU_FG_TYPE".into(), self.fg_type.clone());
        m.insert("DARNER_MENU_RT".into(), self.rt_mode.clone());
        m.insert("DARNER_REFLEX".into(), if self.reflex == "off" { String::new() } else { self.reflex.clone() });
        m.insert("DARNER_MENU_FPS".into(), self.fps_limit.to_string());
        m.insert("DARNER_TEXTURE_QUALITY".into(), self.texture_quality.clone());
        m.insert("DARNER_TEXTURE_ROOM_PERCENT".into(), self.texture_room_pct.to_string());
        m.insert("DARNER_HELD_LEVELS".into(), b(self.held_levels));
        m.insert("DARNER_LEVELS_ON_DEMAND".into(), b(self.levels_on_demand));
        m.insert("DARNER_TEXTURE_CATCHUP_FULL".into(), b(self.texture_catchup_full));
        m.insert("DARNER_SCRATCH_CARD".into(), self.scratch_card.clone());
        m.insert("DARNER_THIN_THREADS".into(), self.thin_threads.to_string());
        m.insert("DARNER_WIDE_THREADS".into(), self.wide_threads.to_string());
        m.insert("DARNER_PIPELINE_WORKERS".into(), self.pipeline_workers.to_string());
        m.insert("DARNER_DSTORAGE_WORKERS".into(), self.dstorage_workers.to_string());
        m.insert("DARNER_UNDER_THREADS".into(), self.under_threads.to_string());
        m.insert("DARNER_LAND_THREADS".into(), self.land_threads.to_string());
        m.insert("DARNER_DSTORAGE_STAGING_NEXT".into(), b(self.dstorage_staging_next));
        m.insert("DARNER_FAST_CORES".into(), b(self.fast_cores));
        m.insert("DARNER_SUBMIT_SPLIT".into(), self.submit_split.to_string());
        m.insert("DARNER_OFF_LINE".into(), b(self.off_line));
        m.insert("DARNER_PLACED_REUSE".into(), b(self.placed_reuse));
        m.insert("DARNER_PLACED_ORDER".into(), b(self.placed_order));
        m.insert("DARNER_PLACED_FILLS".into(), b(self.placed_fills));
        m.insert("DARNER_CARD_FORWARD".into(), b(self.card_forward));
        m.insert("DARNER_GPU_DETILE".into(), b(self.gpu_detile));
        m.insert("DARNER_WAIT_RESIDENT".into(), self.wait_resident.clone());
        m.insert("DARNER_INDIRECT_MERGE".into(), b(self.indirect_merge));
        m.insert("DARNER_PORT_CONSTANTS".into(), b(self.port_constants));
        m.insert("DARNER_CARD_BUFFERS_MIN_KB".into(), self.card_buffers_min_kb.to_string());
        m.insert("DARNER_ALLOCATOR_TRIM_S".into(), self.allocator_trim_s.to_string());
        m.insert("DARNER_RAM_TRIM".into(), self.ram_trim.clone());
        if let Some(mb) = self.windows_bar_mb {
            m.insert("DARNER_WINDOWS_BAR_MB".into(), mb.to_string());
        }
        if let Some(mb) = self.memory_card_mb {
            m.insert("DARNER_MEMORY_CARD_MB".into(), mb.to_string());
        }
        m.insert("DARNER_SHARED_PRESSURE".into(), b(self.shared_pressure));
        m.insert("DARNER_ASK_FAST".into(), b(self.ask_fast));
        m.insert("DARNER_ASK_LINE".into(), b(self.ask_line));
        m.insert("DARNER_SEND_ONEPASS".into(), b(self.send_onepass));
        m.insert("DARNER_PACK_SMALL".into(), b(self.pack_small));
        m.insert("DARNER_REFRESH_ADD_SIFT".into(), b(self.refresh_add_sift));
        m.insert("DARNER_PRESENT_SENT".into(), b(self.present_sent));
        m.insert("DARNER_FULLSCREEN".into(), b(self.fullscreen));
        m.insert("DARNER_TEARING".into(), b(self.tearing));
        m.insert("DARNER_STREAMLINE_PRESENT".into(), b(self.streamline_present));
        m.insert("DARNER_SKIP_BINK".into(), b(self.skip_bink));
        m.insert("DARNER_LEAVE_OUT".into(), self.leave_out_value().to_owned());
        m.insert("DARNER_AMBIENT".into(), if self.ambient_light { "0.8".into() } else { String::new() });
        m.insert("DARNER_PROBE_NEUTRAL".into(), if self.probe_neutral { "0.3".into() } else { "0".into() });
        m.insert("DARNER_AMBIENT_AIR".into(), if self.ambient_air { "1".into() } else { String::new() });
        m.insert("DARNER_CONTROLS".into(), self.controls.clone());
        m.insert(
            "DARNER_PROMPTS".into(),
            if self.pad_prompts == "auto" { String::new() } else { self.pad_prompts.clone() },
        );
        m.insert(
            "DARNER_DUALSENSE".into(),
            if self.dualsense_mode == "auto" { String::new() } else { self.dualsense_mode.clone() },
        );
        m.insert("DARNER_GENERIC_PADS".into(), b(self.generic_pads));
        m.insert("DARNER_PAD_BUTTONS".into(), self.pad_buttons.clone());
        m.insert("DARNER_MNK".into(), b(self.mnk));
        m.insert("DARNER_MOUSE_CAPTURE".into(), b(self.mouse_capture));
        m.insert("DARNER_IME_ENGLISH".into(), b(self.ime_english));
        m.insert("DARNER_BINDINGS_ONLY".into(), b(self.bindings_only));
        m.insert("DARNER_DRIVE_SPACE_RB".into(), b(self.drive_space_rb));
        m.insert("DARNER_MOUSE_SENS".into(), format!("{:.4}", self.mouse_sens));
        m.insert("DARNER_WHEEL_SENS".into(), format!("{:.2}", self.wheel_sens));
        m.insert("DARNER_MAP_DRAG_SENS".into(), format!("{:.2}", self.map_drag_sens));
        m.insert("DARNER_MOUSE_INVERT_Y".into(), b(self.invert_y));
        m.insert("DARNER_VEHICLE_CAM_AUTOCENTER_OFF".into(), b(self.vehicle_autocenter_off));
        m.insert("DARNER_KEYBOARD_DRIVING".into(), b(self.keyboard_driving));
        m.insert("DARNER_FLIGHT_MOUSE".into(), b(self.flight_mouse));
        m.insert("DARNER_LMB_MELEE".into(), b(self.lmb_melee));
        m.insert("EXTREME_SHARPENING".into(), self.sharpening.clone());
        m.insert("EXTREME_EXPOSURE".into(), self.exposure.clone());
        m.insert("EXTREME_FIRST_PERSON".into(), b(self.first_person));
        m.insert("EXTREME_HUD_PLACEMENT".into(), self.hud_placement.clone());
        m.insert("EXTREME_HUD_SCALE".into(), self.hud_scale.clone());
        m.insert("EXTREME_NVAPI_CVV".into(), b(self.nvapi_cvv));
        m.insert("EXTREME_LANG".into(), self.extreme_lang.clone());
        m.insert("EXTREME_COPY_MEMO".into(), b(self.extreme_copy_memo));
        m.insert("EXTREME_DESCRIPTOR_STRIPES".into(), self.extreme_descriptor_stripes.to_string());
        m.insert("EXTREME_KEEP_WORLD_LOAD".into(), b(self.extreme_keep_world_load));
        m.insert("EXTREME_QUAD_PREWARM".into(), b(self.extreme_quad_prewarm));
        m.insert("EXTREME_PIPELINE_WAIT_MS".into(), self.extreme_pipeline_wait_ms.to_string());
        m.insert("EXTREME_HOST_FLOAT".into(), b(self.extreme_host_float));
        m.insert("EXTREME_DSP_REVERB".into(), b(self.extreme_dsp_reverb));
        m.insert("EXTREME_DSTORAGE_STAGING_MB".into(), self.extreme_dstorage_staging_mb.to_string());
        m.insert("EXTREME_TITLE_MEMORY".into(), b(self.extreme_title_memory));
        if self.zero_stutter {
            for &(k, v) in ZERO_STUTTER_KV {
                m.entry(k.to_owned()).or_insert_with(|| v.to_owned());
            }
        }
        if self.clean_lighting {
            for &(k, v) in CLEAN_LIGHTING_KV {
                m.entry(k.to_owned()).or_insert_with(|| v.to_owned());
            }
        }
        m
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let map = self.to_kv_map();
        let mut out = String::from("# Synced by LauncherGTAVI (Extreme Launcher)\r\n");
        for (k, v) in &map {
            out.push_str(k);
            out.push('=');
            out.push_str(v);
            out.push_str("\r\n");
        }
        std::fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
    }

    /// Builds exact CLI arguments using conservative default capabilities for `is_darner`.
    #[cfg(test)]
    pub fn build_play_args(&self, is_darner: bool) -> Vec<String> {
        let kind = if is_darner { EngineKind::Darner } else { EngineKind::Victory };
        self.build_play_args_for_caps(is_darner, &EngineCapabilities::conservative_for(kind), false)
    }

    /// Builds exact CLI arguments filtered to the actual probed capabilities of the target engine binary.
    pub fn build_play_args_for_caps(
        &self,
        is_darner: bool,
        caps: &EngineCapabilities,
        preserve_shaders_on_core_change: bool,
    ) -> Vec<String> {
        let mut args = vec!["play".to_owned()];
        if self.console == "series-s" {
            args.push("--series-s".into());
        }
        args.extend(["--res".into(), self.res.clone()]);
        let dlss = if self.dlss_mode == "ultraperformance" && !caps.supports_dlss_ultra_perf {
            "performance".to_owned()
        } else {
            self.dlss_mode.clone()
        };
        args.extend(["--dlss".into(), dlss]);
        args.extend(["--fps".into(), self.fps_limit.to_string()]);

        if matches!(self.framegen.as_str(), "2" | "3" | "4" | "5" | "6") && caps.supports_framegen {
            if caps.supports_fg_type {
                args.extend(["--fg-type".into(), self.fg_type.clone()]);
            }
            args.extend(["--framegen".into(), self.framegen.clone()]);
        } else if caps.supports_no_framegen_ready {
            args.push("--no-framegen-ready".into());
        }
        if caps.supports_reflex && matches!(self.reflex.as_str(), "on" | "boost") {
            args.extend(["--reflex".into(), self.reflex.clone()]);
        }

        if !caps.supports_set {
            return args;
        }

        let pfx = caps.env_prefix;
        let b = |v: bool| if v { "1" } else { "0" };
        let mut push_set = |key: &str, val: &str| {
            args.push("--set".into());
            args.push(format!("{key}={val}"));
        };

        push_set(&format!("{pfx}_THIN_THREADS"), &self.thin_threads.to_string());
        push_set(&format!("{pfx}_WIDE_THREADS"), &self.wide_threads.to_string());
        push_set(&format!("{pfx}_PIPELINE_WORKERS"), &self.pipeline_workers.to_string());
        push_set(&format!("{pfx}_DSTORAGE_WORKERS"), &self.dstorage_workers.to_string());
        push_set(&format!("{pfx}_TEXTURE_ROOM_PERCENT"), &self.texture_room_pct.to_string());
        push_set(&format!("{pfx}_LEVELS_ON_DEMAND"), b(self.levels_on_demand));
        push_set(&format!("{pfx}_HELD_LEVELS"), b(self.held_levels));
        if is_darner {
            push_set("DARNER_TEXTURE_CATCHUP_FULL", b(self.texture_catchup_full));
        }
        push_set(&format!("{pfx}_WAIT_RESIDENT"), &self.wait_resident);
        push_set(&format!("{pfx}_INDIRECT_MERGE"), b(self.indirect_merge));
        push_set(&format!("{pfx}_PORT_CONSTANTS"), b(self.port_constants));
        push_set(&format!("{pfx}_CARD_BUFFERS_MIN_KB"), &self.card_buffers_min_kb.to_string());
        push_set(&format!("{pfx}_ALLOCATOR_TRIM_S"), &self.allocator_trim_s.to_string());
        push_set(&format!("{pfx}_FULLSCREEN"), b(self.fullscreen));
        push_set(&format!("{pfx}_TEARING"), b(self.tearing));
        push_set(&format!("{pfx}_DLSS_PRESET"), &self.dlss_preset);
        push_set(&format!("{pfx}_FAST_CORES"), b(self.fast_cores));
        if self.skip_bink {
            push_set(&format!("{pfx}_SKIP_BINK"), "1");
        }
        if is_darner {
            // Skip blocking first-start shader preload dialog when launching Play directly from launcher.
            push_set("DARNER_FIRST_START_PRELOAD", "0");
            if preserve_shaders_on_core_change {
                push_set("DARNER_KEEP_OLD_SHADERS", "1");
                push_set("DARNER_LIBRARY_KEEP_OLD", "1");
            }
        }
        if self.mnk && !self.is_gamepad_mode() {
            push_set(&format!("{pfx}_MNK"), "1");
            push_set(&format!("{pfx}_MOUSE_CAPTURE"), b(self.mouse_capture));
            push_set(&format!("{pfx}_IME_ENGLISH"), b(self.ime_english));
        } else {
            push_set(&format!("{pfx}_MNK"), "0");
            push_set(&format!("{pfx}_MOUSE_CAPTURE"), "0");
        }

        if is_darner {
            push_set("DARNER_CONTROLS", &self.controls);
            if self.pad_prompts != "auto" && !self.pad_prompts.is_empty() {
                push_set("DARNER_PROMPTS", &self.pad_prompts);
            }
            if self.dualsense_mode != "auto" && !self.dualsense_mode.is_empty() {
                push_set("DARNER_DUALSENSE", &self.dualsense_mode);
            }
            push_set("DARNER_GENERIC_PADS", b(self.generic_pads));
            if !self.pad_buttons.trim().is_empty() {
                push_set("DARNER_PAD_BUTTONS", self.pad_buttons.trim());
            }
            push_set("DARNER_BINDINGS_ONLY", b(self.bindings_only));
            push_set("DARNER_DRIVE_SPACE_RB", b(self.drive_space_rb));
            push_set("DARNER_SUBMIT_SPLIT", &self.submit_split.to_string());
            push_set("DARNER_OFF_LINE", b(self.off_line));
            push_set("DARNER_PLACED_REUSE", b(self.placed_reuse));
            push_set("DARNER_PLACED_ORDER", b(self.placed_order));
            push_set("DARNER_PLACED_FILLS", b(self.placed_fills));
            push_set("DARNER_CARD_FORWARD", b(self.card_forward));
            push_set("DARNER_GPU_DETILE", b(self.gpu_detile));
            push_set("DARNER_UNDER_THREADS", &self.under_threads.to_string());
            push_set("DARNER_LAND_THREADS", &self.land_threads.to_string());
            push_set("DARNER_LEAVE_OUT", self.leave_out_value());
            push_set("DARNER_SCRATCH_CARD", &self.scratch_card);
            push_set("DARNER_RAM_TRIM", &self.ram_trim);
            if self.ram_trim != "0" {
                push_set("DARNER_RAM_TRIM_SLICE_MB", "8");
            }
            if let Some(mb) = self.windows_bar_mb {
                push_set("DARNER_WINDOWS_BAR_MB", &mb.to_string());
            }
            if let Some(mb) = self.memory_card_mb {
                push_set("DARNER_MEMORY_CARD_MB", &mb.to_string());
            }
            push_set("DARNER_SHARED_PRESSURE", b(self.shared_pressure));
            push_set("DARNER_STREAMLINE_PRESENT", b(self.streamline_present));
            push_set("DARNER_ASK_FAST", b(self.ask_fast));
            push_set("DARNER_ASK_LINE", b(self.ask_line));
            push_set("DARNER_SEND_ONEPASS", b(self.send_onepass));
            push_set("DARNER_PACK_SMALL", b(self.pack_small));
            push_set("DARNER_REFRESH_ADD_SIFT", b(self.refresh_add_sift));
            push_set("DARNER_PRESENT_SENT", b(self.present_sent));
            push_set("DARNER_DSTORAGE_STAGING_NEXT", b(self.dstorage_staging_next));
            push_set("DARNER_TEXTURE_QUALITY", &self.texture_quality);
            push_set("DARNER_MENU_S_RES", &self.s_res);
            push_set("DARNER_MENU_RT", &self.rt_mode);
            push_set("DARNER_AMBIENT", if self.ambient_light { "0.8" } else { "" });
            push_set("DARNER_PROBE_NEUTRAL", if self.probe_neutral { "0.3" } else { "0" });
            push_set("DARNER_AMBIENT_AIR", if self.ambient_air { "1" } else { "" });
            push_set("DARNER_MOUSE_SENS", &format!("{:.4}", self.mouse_sens));
            push_set("DARNER_WHEEL_SENS", &format!("{:.2}", self.wheel_sens));
            push_set("DARNER_MAP_DRAG_SENS", &format!("{:.2}", self.map_drag_sens));
            push_set("DARNER_MOUSE_INVERT_Y", b(self.invert_y));
            push_set("DARNER_VEHICLE_CAM_AUTOCENTER_OFF", b(self.vehicle_autocenter_off));
            push_set("DARNER_KEYBOARD_DRIVING", b(self.keyboard_driving));
            if self.zero_stutter {
                for &(k, v) in ZERO_STUTTER_KV {
                    if !self.extra.contains_key(k) {
                        push_set(k, v);
                    }
                }
            }
            if self.clean_lighting {
                for &(k, v) in CLEAN_LIGHTING_KV {
                    if !self.extra.contains_key(k) {
                        push_set(k, v);
                    }
                }
            }
        }

        // Emit custom / experimental overrides from `self.extra` so Expert flags also apply at `play` launch.
        for (k, v) in &self.extra {
            let key = k.trim();
            if !key.is_empty() && !key.contains('=') {
                push_set(key, v.trim());
            }
        }

        args
    }

    /// Builds native CLI arguments and `LARP_*` environment variables for `Extreme.exe` (`larp-1.3.0` fork).
    pub fn build_extreme_launch(
        &self,
        title_exe: &Path,
        game_dir: &Path,
        data_dir: &Path,
        cache_dir: &Path,
        controls_ini: &Path,
        preserve_shaders: bool,
        trainer_active: bool,
        preload_only: bool,
    ) -> (Vec<String>, Vec<(String, String)>) {
        let console_arg = if self.console == "series-x" { "series-x" } else { "series-s" };
        let mut args = vec![
            "run".to_owned(),
            title_exe.display().to_string(),
            "--execute".to_owned(),
            "--console".to_owned(),
            console_arg.to_owned(),
        ];

        let mut env_map: BTreeMap<String, String> = BTreeMap::new();
        let mut set_env = |k: &str, v: &str| {
            env_map.insert(k.to_owned(), v.to_owned());
        };
        let b = |v: bool| if v { "1" } else { "0" };

        set_env("LARP_GAME_DIR", &game_dir.display().to_string());
        set_env("LARP_DATA_DIR", &data_dir.display().to_string());
        set_env("LARP_CACHE_DIR", &cache_dir.display().to_string());
        set_env("LARP_CONTROLS_INI", &controls_ini.display().to_string());
        let shader_rep = game_dir.join("shader-replace");
        if shader_rep.is_dir() {
            set_env("LARP_SHADER_REPLACE", &shader_rep.display().to_string());
        }
        let dhome = crate::detect::darner_home();
        let lhome = dhome.parent().map(|p| p.join("larp"));
        // Broaden DLSS / Streamline / FSR / DittoSR discovery across Game/, darner/, and larp/.
        let dlss_candidates: Vec<std::path::PathBuf> = [
            Some(game_dir.join("streamline")),
            Some(game_dir.join("dlss")),
            Some(game_dir.join("nvidia-sdk").join("Streamline").join("bin").join("x64")),
            Some(dhome.join("nvidia-sdk").join("Streamline").join("bin").join("x64")),
            Some(dhome.join("streamline")),
            Some(dhome.join("dlss")),
            lhome.as_ref().map(|p| p.join("streamline")),
            lhome.as_ref().map(|p| p.join("dlss")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(dlss_dir) = dlss_candidates.iter().find(|d| {
            d.join("nvngx_dlss.dll").is_file()
                || d.join("nvngx_dlssg.dll").is_file()
                || d.join("sl.interposer.dll").is_file()
        }) {
            set_env("LARP_DLSS_PATH", &dlss_dir.display().to_string());
        }
        if let Some(sl_dir) = dlss_candidates.iter().find(|d| d.join("sl.interposer.dll").is_file()) {
            set_env("LARP_STREAMLINE_DIR", &sl_dir.display().to_string());
        }
        let fsr_candidates: Vec<std::path::PathBuf> = [
            Some(game_dir.join("fsr")),
            Some(game_dir.join("amd-fsr")),
            Some(game_dir.join("fidelityfx")),
            Some(dhome.join("fsr")),
            Some(dhome.join("amd-fsr")),
            Some(dhome.join("fidelityfx")),
            lhome.as_ref().map(|p| p.join("fsr")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(fsr_dir) = fsr_candidates
            .iter()
            .find(|d| d.join("amd_fidelityfx_loader_dx12.dll").is_file())
        {
            set_env("LARP_FSR_PATH", &fsr_dir.display().to_string());
        }
        let ditto_candidates: Vec<std::path::PathBuf> = [
            Some(game_dir.join("dittosr")),
            Some(dhome.join("dittosr")),
            lhome.as_ref().map(|p| p.join("dittosr")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(ditto_dir) = ditto_candidates
            .iter()
            .find(|d| d.join("amd_fidelityfx_dx12.dll").is_file())
        {
            set_env("LARP_DITTOSR_PATH", &ditto_dir.display().to_string());
        }
        if game_dir.join("SDL3.dll").is_file() {
            set_env("LARP_SDL_PATH", &game_dir.display().to_string());
        }

        // Display & presentation flags (F10-editable graphics/upscaler/FG/Reflex/textures/FPS/resolution
        // are synced via `settings.ini` instead of locking `LARP_*` env vars, so the in-game F10 menu
        // stays live-editable and FrameGen can be toggled or switched freely!).
        set_env("LARP_DISPLAY_MODE", if self.fullscreen { "borderless" } else { "windowed" });
        if !self.tearing {
            set_env("LARP_NO_TEARING", "1");
        }
        if self.skip_bink {
            set_env("LARP_SKIP_BINK", "1");
        }
        if !self.dlss_preset.is_empty() && !self.dlss_preset.eq_ignore_ascii_case("auto") {
            set_env("LARP_DLSS_PRESET", &self.dlss_preset.trim().to_ascii_uppercase());
        }
        // Only enable MFG Unlocker when DLSS Multi-Frame Generation (3x..6x) is selected;
        // MVFG/FSR/DittoSR do not use MFG Unlocker and must not trigger Streamline backend.
        let fg_is_dlss = self.fg_type.is_empty()
            || self.fg_type.eq_ignore_ascii_case("dlss")
            || self.fg_type.eq_ignore_ascii_case("auto");
        if fg_is_dlss && matches!(self.framegen.as_str(), "3" | "4" | "5" | "6") {
            set_env("LARP_MFG_UNLOCKER", "1");
        }

        // Controls (Keyboard+Mouse / Xbox Gamepad / DualSense / Generic HID)
        if !self.is_gamepad_mode() && self.mnk {
            set_env("LARP_CONTROLS", "mnk");
            set_env("LARP_MOUSE_CAMERA", "direct");
            set_env("LARP_MOUSE_CAMERA_SENS", &format!("{:.5}", self.mouse_sens.clamp(0.0001, 0.05)));
            let stick_mult = (self.mouse_sens / 0.0015).clamp(0.1, 5.0);
            set_env("LARP_MOUSE_SENS", &format!("{stick_mult:.2}"));
            set_env("LARP_WHEEL_SENS", &format!("{:.2}", self.wheel_sens));
            set_env("LARP_MAP_DRAG_SENS", &format!("{:.2}", self.map_drag_sens.clamp(0.1, 10.0)));
            set_env("LARP_MOUSE_INVERT_Y", b(self.invert_y));
            set_env("LARP_IME_DETACH", b(self.ime_english));
            set_env(
                "LARP_VEHICLE_AUTO_CENTER",
                if self.vehicle_autocenter_off { "off" } else { "auto" },
            );
            set_env("LARP_KEYBOARD_DRIVING", b(self.keyboard_driving));
            if self.flight_mouse {
                set_env("LARP_FLIGHT_MOUSE", "1");
            }
            let prompts = if self.pad_prompts == "auto" || self.pad_prompts.is_empty() {
                "keys"
            } else {
                self.pad_prompts.as_str()
            };
            set_env("LARP_PROMPTS", prompts);
        } else if self.controls == "dualsense" {
            set_env("LARP_CONTROLS", "dualsense");
            let prompts = if self.pad_prompts == "auto" || self.pad_prompts.is_empty() {
                "playstation"
            } else {
                self.pad_prompts.as_str()
            };
            set_env("LARP_PROMPTS", prompts);
            set_env("LARP_DUALSENSE", if self.dualsense_mode == "0" { "0" } else { "1" });
            set_env("LARP_DS_TRIGGERS", "1");
            set_env("LARP_DS_HAPTICS", "1");
        } else {
            set_env("LARP_CONTROLS", "pad");
            let prompts = if self.pad_prompts == "auto" || self.pad_prompts.is_empty() {
                "xbox"
            } else {
                self.pad_prompts.as_str()
            };
            set_env("LARP_PROMPTS", prompts);
            if self.dualsense_mode != "auto" && !self.dualsense_mode.is_empty() {
                set_env("LARP_DUALSENSE", &self.dualsense_mode);
            }
        }
        if !self.pad_buttons.trim().is_empty() {
            set_env("DARNER_PAD_BUTTONS", self.pad_buttons.trim());
        }

        // Anti-stutter, Extreme 1.4.0 CPU/GPU optimizations, cache & trainer
        set_env("LARP_DSTORAGE_WORKERS", &self.dstorage_workers.clamp(1, 16).to_string());
        if self.extreme_dstorage_staging_mb > 0 {
            set_env(
                "LARP_DSTORAGE_STAGING_MB",
                &self.extreme_dstorage_staging_mb.clamp(16, 512).to_string(),
            );
        }
        if self.extreme_copy_memo {
            set_env("LARP_COPY_MEMO", "1");
            set_env("LARP_TEXTURE_AT_CACHE", "1");
        }
        if self.extreme_descriptor_stripes > 0 {
            set_env(
                "LARP_DESCRIPTOR_STRIPES",
                &self.extreme_descriptor_stripes.min(2).to_string(),
            );
        }
        if self.extreme_keep_world_load {
            set_env("LARP_KEEP_WORLD_LOAD", "1");
        }
        if self.extreme_quad_prewarm {
            set_env("LARP_QUAD_PREWARM", "1");
        }
        if self.extreme_pipeline_wait_ms > 0 {
            set_env(
                "LARP_PIPELINE_WAIT_MS",
                &self.extreme_pipeline_wait_ms.min(100).to_string(),
            );
        }
        if self.extreme_host_float {
            set_env("LARP_HOST_FLOAT", "1");
        }
        if !self.extreme_dsp_reverb {
            set_env("LARP_DSP_REVERB", "0");
        }
        if self.extreme_title_memory {
            set_env("LARP_TITLE_MEMORY", "title");
        }
        if self.zero_stutter {
            set_env("LARP_FG_PACE_MADE", "1");
        } else {
            set_env("LARP_FG_PACE_MADE", "0");
            set_env("LARP_FAST_HEAP_TABLES", "0");
            set_env("LARP_OPT_COPY_BATCH", "0");
            set_env("LARP_OPT_VIEW_MIRROR", "0");
            set_env("LARP_OPT_LIST_REUSE", "0");
            set_env("LARP_OPT_RELEASE_HELD", "0");
        }
        if preserve_shaders {
            set_env("DARNER_KEEP_OLD_SHADERS", "1");
            set_env("DARNER_LIBRARY_KEEP_OLD", "1");
        }
        if trainer_active {
            set_env("LARP_TRAINER", "1");
            // Prevent the title's 30s watchdog from aborting during heavy asset/vehicle loads.
            set_env("LARP_TITLE_WATCHDOG", "0");
        }
        if preload_only {
            set_env("LARP_PRELOAD", "1");
        }

        // Map Experimental overrides (`LARP_*` directly + supported `DARNER_*` aliases).
        for (k, v) in &self.extra {
            let key = k.trim();
            let val = v.trim();
            if key.is_empty() || key.contains('=') {
                continue;
            }
            if key.starts_with("LARP_") {
                // Skip `LARP_UPSCALER` as a locking env var unless explicitly non-empty;
                // even better, `save_extreme_settings_ini` already syncs it, so only pass
                // explicit non-empty Experimental overrides (never lock `LARP_UPSCALER=off` when FG is on).
                if key == "LARP_UPSCALER" && val.eq_ignore_ascii_case("off") && self.framegen != "0" {
                    continue;
                }
                env_map.insert(key.to_owned(), val.to_owned());
            } else if key == "DARNER_VRAM_BUDGET_MB" {
                if val.parse::<u64>().is_ok_and(|mb| mb > 0) {
                    args.push("--card-budget".into());
                    args.push(val.to_owned());
                }
            } else if matches!(key, "DARNER_MFG_UNLOCKER" | "DARNER_FORCE_MFG_RTX40") && val == "1" {
                env_map.entry("LARP_MFG_UNLOCKER".into()).or_insert_with(|| "1".into());
            } else if key == "DARNER_PANEL" && val == "1" {
                env_map.entry("LARP_PERF_OVERLAY".into()).or_insert_with(|| "1".into());
            } else if key == "DARNER_STALL_REPORT" && val == "1" {
                env_map.entry("LARP_STALL_S".into()).or_insert_with(|| "0.5".into());
            } else if key == "DARNER_SHARPEN" && !val.is_empty() {
                env_map.entry("LARP_SHARPENING".into()).or_insert_with(|| val.to_owned());
            } else if let Some(suffix) = key.strip_prefix("DARNER_") {
                let mapped = format!("LARP_{suffix}");
                if matches!(
                    mapped.as_str(),
                    "LARP_HDR"
                        | "LARP_PIPELINE_WAIT_MS"
                        | "LARP_D3D12_DRED"
                        | "LARP_WHEEL_SCROLL_INVERT"
                ) {
                    env_map.entry(mapped).or_insert_with(|| val.to_owned());
                }
            }
        }

        (args, env_map.into_iter().collect())
    }

    /// Merges Launcher graphics/upscaler/FG/Reflex/texture settings into Extreme Engine's `settings.ini`,
    /// preserving all other user F10 settings (shadows, LOD, exposure, first_person, etc.) and leaving
    /// F10 live-editable without environment-variable locks.
    pub fn save_extreme_settings_ini(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let mut updates: BTreeMap<String, String> = BTreeMap::new();
        let out_res = if self.console == "series-x" { "3840x2160" } else { "1920x1080" };
        updates.insert("resolution".into(), out_res.into());
        if self.fps_limit <= 60 {
            let cap = if self.fps_limit <= 35 { "30" } else if self.fps_limit <= 48 { "40" } else { "60" };
            updates.insert("frame_rate".into(), cap.into());
        } else {
            updates.insert("frame_rate".into(), "default".into());
        }

        let fg_enabled = matches!(self.framegen.as_str(), "2" | "3" | "4" | "5" | "6");
        let explicit_upscaler = self
            .extra
            .get("LARP_UPSCALER")
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        // Frame Generation (DLSS, FSR, MVFG, DittoSR) requires the layer's upscaler dispatch
        // for depth and motion vectors. If user enabled FG while upscaler was `off`, auto-promote
        // to `default` (DLSS on RTX, FSR on AMD/Intel/GTX) so FrameGen actually runs!
        let (upscaler_val, upscaler_mode_val) = match explicit_upscaler.as_deref() {
            Some("off") if !fg_enabled => ("off", None),
            Some("dlss") => ("dlss", Some(self.extreme_upscaler_mode_name())),
            Some("fsr") => ("fsr", Some(self.extreme_upscaler_mode_name())),
            Some("dittosr") => ("dittosr", Some(self.extreme_upscaler_mode_name())),
            _ if self.dlss_mode == "off" && !fg_enabled => ("off", None),
            _ if self.dlss_mode == "off" && fg_enabled => (
                "default",
                Some(if self.console == "series-s" { "quality" } else { "native" }),
            ),
            _ => ("default", Some(self.extreme_upscaler_mode_name())),
        };
        updates.insert("upscaler".into(), upscaler_val.into());
        if let Some(mode) = upscaler_mode_val {
            updates.insert("upscaler_mode".into(), mode.into());
        }

        let fg_val = match self.framegen.as_str() {
            "2" => "2x",
            "3" => "3x",
            "4" => "4x",
            "5" => "5x",
            "6" => "6x",
            _ => "off",
        };
        updates.insert("frame_generation".into(), fg_val.into());
        let fg_gen = match self.fg_type.as_str() {
            "fsr" => "fsr",
            "mvfg" => "mvfg",
            "ditto" => "ditto",
            "dlss" => "dlss",
            _ => "default",
        };
        updates.insert("frame_generator".into(), fg_gen.into());
        if matches!(self.reflex.as_str(), "off" | "on" | "boost") {
            updates.insert("reflex".into(), self.reflex.clone());
        }
        let tex_detail = match self.texture_quality.as_str() {
            "low" => "2 levels down",
            "half" => "1 level down",
            _ => "full",
        };
        updates.insert("texture_detail".into(), tex_detail.into());
        updates.insert(
            "upscaler_sharpening".into(),
            if self.sharpening.trim().is_empty() { "off".into() } else { self.sharpening.trim().to_owned() },
        );
        updates.insert(
            "exposure".into(),
            if self.exposure.trim().is_empty() { "0.0".into() } else { self.exposure.trim().to_owned() },
        );
        updates.insert("first_person".into(), if self.first_person { "on".into() } else { "off".into() });
        updates.insert(
            "hud_placement".into(),
            if self.hud_placement.eq_ignore_ascii_case("screen edges") { "screen edges".into() } else { "centered".into() },
        );
        updates.insert(
            "hud_scale".into(),
            if self.hud_scale.trim().is_empty() { "100%".into() } else { self.hud_scale.trim().to_owned() },
        );
        updates.insert("nvapi_cvv".into(), if self.nvapi_cvv { "on".into() } else { "off".into() });
        updates.insert(
            "language".into(),
            if self.extreme_lang.trim().is_empty() || self.extreme_lang.eq_ignore_ascii_case("auto") {
                "default".into()
            } else {
                self.extreme_lang.trim().to_owned()
            },
        );

        // Merge into existing settings.ini so user-configured F10 options are preserved.
        let existing = std::fs::read_to_string(path).unwrap_or_default();
        let mut seen = std::collections::BTreeSet::new();
        let mut lines: Vec<String> = Vec::new();
        if existing.trim().is_empty() {
            lines.push(format!("# Synchronized by Extreme Launcher v{} (@lirika)", crate::updater::APP_VERSION));
        } else {
            for raw_line in existing.lines() {
                let trimmed = raw_line.trim();
                if let Some((k, _)) = trimmed.split_once('=')
                    && !trimmed.starts_with('#')
                    && !trimmed.starts_with(';')
                {
                    let key_clean = k.trim().to_ascii_lowercase();
                    if let Some(new_val) = updates.get(&key_clean) {
                        if seen.insert(key_clean.clone()) {
                            lines.push(format!("{key_clean} = {new_val}"));
                        }
                        continue;
                    }
                }
                lines.push(raw_line.trim_end_matches('\r').to_owned());
            }
        }
        for (k, v) in &updates {
            if !seen.contains(k) {
                lines.push(format!("{k} = {v}"));
            }
        }
        let mut out = lines.join("\r\n");
        out.push_str("\r\n");
        std::fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
    }

    fn extreme_upscaler_mode_name(&self) -> &'static str {
        match self.dlss_mode.as_str() {
            // Series S asserts at +0x2219650 with native (1.0 / DLAA); clamp to quality.
            "dlaa" if self.console == "series-s" => "quality",
            "dlaa" => "native",
            "quality" => "quality",
            "balanced" => "balanced",
            "ultraperformance" => "ultra performance",
            _ => "performance",
        }
    }

    /// Reverse-synchronizes live F10 edits made inside Extreme Engine (`settings.ini`) back into
    /// the Launcher's settings so in-game tweaks (FrameGen, sharpening, exposure, first-person,
    /// textures, Reflex, HUD, etc.) are never overwritten on the next launch.
    pub fn sync_from_extreme_settings_ini(&mut self, path: &Path) -> usize {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return 0;
        };
        let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        for line in clean.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
                continue;
            }
            let no_comment = t.split(';').next().unwrap_or(t).trim();
            if let Some((k, v)) = no_comment.split_once('=') {
                map.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        let mut changed = 0usize;
        fn apply_str(field: &mut String, next: &str, changed: &mut usize) {
            if field != next {
                *field = next.to_owned();
                *changed += 1;
            }
        }

        if let Some(v) = map.get("frame_generation") {
            let fg = match v.to_ascii_lowercase().as_str() {
                "2x" | "1" | "2" => "2",
                "3x" | "3" => "3",
                "4x" | "4" => "4",
                "5x" | "5" => "5",
                "6x" | "6" => "6",
                _ => "0",
            };
            apply_str(&mut self.framegen, fg, &mut changed);
        }
        if let Some(v) = map.get("frame_generator") {
            let fg_gen = match v.to_ascii_lowercase().as_str() {
                "fsr" => "fsr",
                "mvfg" => "mvfg",
                "ditto" | "dittosr" => "ditto",
                "dlss" => "dlss",
                _ => self.fg_type.as_str(),
            };
            let gen_owned = fg_gen.to_owned();
            apply_str(&mut self.fg_type, &gen_owned, &mut changed);
        }
        if let Some(v) = map.get("upscaler") {
            match v.to_ascii_lowercase().as_str() {
                "off" => {
                    apply_str(&mut self.dlss_mode, "off", &mut changed);
                    self.extra.remove("LARP_UPSCALER");
                }
                "dlss" | "fsr" | "dittosr" => {
                    let norm = v.to_ascii_lowercase();
                    if self.extra.get("LARP_UPSCALER").map(String::as_str) != Some(norm.as_str()) {
                        self.extra.insert("LARP_UPSCALER".into(), norm);
                        changed += 1;
                    }
                }
                "default" => {
                    if self.extra.remove("LARP_UPSCALER").is_some() {
                        changed += 1;
                    }
                }
                _ => {}
            }
        }
        if let Some(v) = map.get("upscaler_mode") {
            let mode = match v.to_ascii_lowercase().as_str() {
                "native" => "dlaa",
                "ultra quality" | "quality" => "quality",
                "balanced" => "balanced",
                "performance" => "performance",
                "ultra performance" => "ultraperformance",
                _ => "",
            };
            if !mode.is_empty() && self.dlss_mode != "off" {
                apply_str(&mut self.dlss_mode, mode, &mut changed);
            }
        }
        if let Some(v) = map.get("reflex") {
            let r = match v.to_ascii_lowercase().as_str() {
                "off" => "off",
                "on" => "on",
                "boost" => "boost",
                _ => "",
            };
            if !r.is_empty() {
                apply_str(&mut self.reflex, r, &mut changed);
            }
        }
        if let Some(v) = map.get("texture_detail") {
            let t = match v.to_ascii_lowercase().as_str() {
                "2 levels down" | "2" => "low",
                "1 level down" | "1" => "half",
                "full" | "0" | "default" => "",
                _ => "?",
            };
            if t != "?" {
                apply_str(&mut self.texture_quality, t, &mut changed);
            }
        }
        if let Some(v) = map.get("frame_rate") {
            let cap = match v.to_ascii_lowercase().as_str() {
                "30" => Some(30),
                "40" => Some(40),
                "60" => Some(60),
                "default" => Some(1000),
                _ => None,
            };
            if let Some(c) = cap && self.fps_limit != c {
                self.fps_limit = c;
                changed += 1;
            }
        }
        if let Some(v) = map.get("upscaler_sharpening") {
            let s = if v.eq_ignore_ascii_case("default") { "off" } else { v.as_str() };
            apply_str(&mut self.sharpening, s, &mut changed);
        }
        if let Some(v) = map.get("exposure") {
            let e = if v.eq_ignore_ascii_case("default") { "0.0" } else { v.as_str() };
            apply_str(&mut self.exposure, e, &mut changed);
        }
        if let Some(v) = map.get("first_person") {
            let fp = matches!(v.to_ascii_lowercase().as_str(), "on" | "1" | "true");
            if self.first_person != fp {
                self.first_person = fp;
                changed += 1;
            }
        }
        if let Some(v) = map.get("hud_placement") {
            let hp = if v.eq_ignore_ascii_case("screen edges") { "screen edges" } else { "centered" };
            apply_str(&mut self.hud_placement, hp, &mut changed);
        }
        if let Some(v) = map.get("hud_scale") {
            let hs = if v.eq_ignore_ascii_case("default") { "100%" } else { v.as_str() };
            apply_str(&mut self.hud_scale, hs, &mut changed);
        }
        if let Some(v) = map.get("nvapi_cvv") {
            let cvv = matches!(v.to_ascii_lowercase().as_str(), "on" | "1" | "true");
            if self.nvapi_cvv != cvv {
                self.nvapi_cvv = cvv;
                changed += 1;
            }
        }
        if let Some(v) = map.get("language") {
            let lang = if v.eq_ignore_ascii_case("default") { "auto" } else { v.as_str() };
            apply_str(&mut self.extreme_lang, lang, &mut changed);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preserves_custom_and_core_fields() {
        let mut cfg = DarnerSettings::default();
        cfg.apply_preset(ProfilePreset::MaxFps);
        cfg.extra.insert("DARNER_CUSTOM_TEST".into(), "42".into());
        let txt = cfg
            .to_kv_map()
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\r\n");
        let mut parsed = DarnerSettings::default();
        parsed.parse_text(&txt);
        assert_eq!(parsed.s_res, "540");
        assert_eq!(parsed.framegen, "2");
        assert_eq!(parsed.texture_room_pct, 82);
        assert_eq!(parsed.extra.get("DARNER_CUSTOM_TEST").map(String::as_str), Some("42"));
    }

    #[test]
    fn build_play_args_emits_darner_fast_paths() {
        let cfg = DarnerSettings::default();
        let args = cfg.build_play_args(true);
        let joined = args.join(" ");
        assert!(joined.contains("--series-s"));
        assert!(joined.contains("--reflex boost"));
        assert!(joined.contains("DARNER_ASK_FAST=1"));
        assert!(joined.contains("DARNER_DRIVE_SPACE_RB=1"));
        assert!(joined.contains("DARNER_PLACED_FILLS=1"));
        assert!(joined.contains("DARNER_CARD_FORWARD=0"));
        assert!(joined.contains("DARNER_GPU_DETILE=1"));
        assert!(joined.contains("DARNER_WAIT_RESIDENT=textures"));
        assert!(joined.contains("DARNER_LEVELS_ON_DEMAND=0"));
        assert!(joined.contains("DARNER_TEXTURE_CATCHUP_FULL=0"));
        assert!(joined.contains("DARNER_PACK_SMALL=0"));
        assert!(joined.contains("DARNER_PRESENT_SENT=0"));
        assert!(joined.contains("DARNER_SUBMIT_SPLIT=0"));
        assert!(joined.contains("DARNER_PROBE_NEUTRAL=0.3"));
        assert!(joined.contains("DARNER_RAM_TRIM=soft"));
        assert!(joined.contains("DARNER_SHARED_PRESSURE=1"));
        assert!(joined.contains("DARNER_LEAVE_OUT=731a39171b568298"));
        assert!(joined.contains("DARNER_PIPELINE_PREFETCH=1"));
        assert!(joined.contains("DARNER_TEXTURE_NO_WAIT=1"));
        assert!(joined.contains("DARNER_AMBIENT_CHROMA_SCRUB=1"));
        assert!(joined.contains("DARNER_NAN_SCRUB=1"));

        let mut custom = DarnerSettings::default();
        custom.extra.insert("DARNER_HDR".into(), "1".into());
        custom.extra.insert("DARNER_PIPELINE_WAIT_MS".into(), "8".into());
        custom.extra.insert("DARNER_BAD=KEY".into(), "skip".into());
        let c_joined = custom.build_play_args(true).join(" ");
        assert!(c_joined.contains("--set DARNER_HDR=1"));
        assert!(c_joined.contains("DARNER_PIPELINE_WAIT_MS=8"));
        assert!(!c_joined.contains("DARNER_PIPELINE_WAIT_MS=4"));
        assert!(!c_joined.contains("DARNER_BAD=KEY"));
    }

    #[test]
    fn individual_optimization_adapts_to_amd_and_low_vram_configs() {
        let amd_mid = HardwareSnapshot {
            cpu_brand: "AMD Ryzen 5 5600".into(),
            physical_cores: 6,
            logical_threads: 12,
            gpu_name: "AMD Radeon RX 6700 XT".into(),
            gpu_vendor: GpuVendor::Amd,
            gpu_vram_gb: 12.0,
            ram_total_gb: 32.0,
            ..Default::default()
        };
        let mut s_amd = DarnerSettings::default();
        let (p_amd, _) = s_amd.apply_individual_optimization(&amd_mid);
        assert_eq!(p_amd, ProfilePreset::High);
        // Extreme 1.3.0 auto-routes upscaler scale to FSR on AMD rather than forcing off.
        assert_eq!(s_amd.dlss_mode, "quality");
        assert_eq!(s_amd.reflex, "off");
        assert!(!s_amd.streamline_present);
        assert_eq!(s_amd.thin_threads, 5);

        let low_nv = HardwareSnapshot {
            cpu_brand: "Core i3-10100".into(),
            physical_cores: 4,
            logical_threads: 4,
            gpu_name: "NVIDIA GeForce GTX 1650".into(),
            gpu_vendor: GpuVendor::Nvidia,
            gpu_vram_gb: 4.0,
            ram_total_gb: 8.0,
            ..Default::default()
        };
        let mut s_low = DarnerSettings::default();
        let (p_low, _) = s_low.apply_individual_optimization(&low_nv);
        assert_eq!(p_low, ProfilePreset::Low);
        assert_eq!(s_low.dlss_mode, "performance");
        assert_eq!(s_low.texture_quality, "low");
        assert_eq!(s_low.thin_threads, 2);

        let mut ultra_on_low = DarnerSettings::default();
        let _ = ultra_on_low.apply_preset_for_hardware(ProfilePreset::Ultra, &low_nv);
        assert_eq!(ultra_on_low.dlss_mode, "quality");
        assert_eq!(ultra_on_low.texture_quality, "low");
        assert_eq!(ultra_on_low.card_buffers_min_kb, 256);

        let mut maxfps_on_amd = DarnerSettings::default();
        let _ = maxfps_on_amd.apply_preset_for_hardware(ProfilePreset::MaxFps, &amd_mid);
        assert_eq!(maxfps_on_amd.dlss_mode, "performance");
        assert_eq!(maxfps_on_amd.framegen, "2");
        assert_eq!(maxfps_on_amd.fg_type, "mvfg");
        assert!(!maxfps_on_amd.streamline_present);
    }

    #[test]
    fn rtx_8gb_constraints_and_log_calibration_work_in_both_directions() {
        let rtx_5060_laptop = HardwareSnapshot {
            cpu_brand: "13th Gen Intel(R) Core(TM) i5-13450HX".into(),
            physical_cores: 10,
            logical_threads: 16,
            gpu_name: "NVIDIA GeForce RTX 5060 Laptop GPU".into(),
            gpu_vendor: GpuVendor::Nvidia,
            gpu_vram_gb: 7.96,
            ram_total_gb: 31.61,
            ..Default::default()
        };
        let mut s = DarnerSettings::default();
        let _ = s.apply_individual_optimization(&rtx_5060_laptop);
        assert_eq!(s.texture_room_pct, 85);
        assert_eq!(s.texture_quality, "low");
        assert_eq!(s.s_res, "540");
        assert_eq!(s.dlss_mode, "balanced");
        assert_eq!(s.framegen, "0");
        assert_eq!(s.submit_split, 0);
        assert!(!s.off_line);
        assert!(s.probe_neutral);
        assert!(!s.levels_on_demand);
        assert!(!s.texture_catchup_full);
        assert!(!s.pack_small);
        assert!(!s.present_sent);
        assert!(!s.placed_reuse);
        assert!(!s.card_forward);
        assert_eq!(s.wait_resident, "textures");
        assert_eq!(s.thin_threads, 5);
        assert_eq!(s.wide_threads, 4);
        assert_eq!(s.windows_bar_mb, Some(0));
        assert_eq!(s.memory_card_mb, Some(1024));
        assert_eq!(s.scratch_card, "0");

        // MaxFPS preset explicitly chosen on 8 GB RTX 50 keeps FG 2x (safe with Low Tex + Extreme pager relief)
        let mut maxfps_8gb = DarnerSettings::default();
        let _ = maxfps_8gb.apply_preset_for_hardware(ProfilePreset::MaxFps, &rtx_5060_laptop);
        assert_eq!(maxfps_8gb.texture_quality, "low");
        assert_eq!(maxfps_8gb.framegen, "2");
        assert_eq!(maxfps_8gb.windows_bar_mb, Some(0));

        // User session regression test: i3-14100F (4C/8T) + RTX 5060 8 GB + 15.8 GB RAM
        let i3_5060_16gb = HardwareSnapshot {
            cpu_brand: "Intel(R) Core(TM) i3-14100F".into(),
            physical_cores: 4,
            logical_threads: 8,
            gpu_name: "NVIDIA GeForce RTX 5060".into(),
            gpu_vendor: GpuVendor::Nvidia,
            gpu_vram_gb: 7.96,
            ram_total_gb: 15.80,
            ..Default::default()
        };
        let mut s30 = DarnerSettings::default();
        let (p30, _) = s30.apply_individual_optimization(&i3_5060_16gb);
        assert_eq!(p30, ProfilePreset::Low);
        assert_eq!(s30.framegen, "0");
        assert_eq!(s30.s_res, "540");
        assert_eq!(s30.texture_quality, "low");
        assert!(!s30.ambient_light);
        assert!(!s30.ambient_air);
        assert!(!s30.levels_on_demand);
        assert!(!s30.fast_cores);
        assert_eq!(s30.wait_resident, "textures");
        assert_eq!(s30.thin_threads, 3);
        assert_eq!(s30.wide_threads, 2);
        assert_eq!(s30.under_threads, 3);
        assert_eq!(s30.land_threads, 2);
        assert_eq!(s30.pipeline_workers, 1);
        assert_eq!(s30.dstorage_workers, 4);
        assert_eq!(s30.extreme_pipeline_wait_ms, 16);
        assert_eq!(s30.ram_trim, "soft");
        assert_eq!(s30.windows_bar_mb, Some(256));
        assert_eq!(s30.memory_card_mb, Some(1024));
        assert!(s30.shared_pressure);
        assert_eq!(s30.scratch_card, "0");
        assert_eq!(s30.texture_room_pct, 86);

        // Migration heals broken v1.0.4-v1.0.8 settings automatically
        let mut v104 = DarnerSettings::default();
        v104.framegen = "2".into();
        v104.levels_on_demand = true;
        v104.texture_catchup_full = true;
        v104.pack_small = true;
        v104.present_sent = true;
        v104.wait_resident = "0".into();
        v104.submit_split = 2;
        v104.off_line = true;
        v104.probe_neutral = false;
        v104.texture_room_pct = 76;
        v104.migrate_from_older_schema(&i3_5060_16gb, "auto");
        assert_eq!(v104.framegen, "0");
        assert!(!v104.levels_on_demand);
        assert!(!v104.texture_catchup_full);
        assert!(!v104.pack_small);
        assert!(!v104.present_sent);
        assert_eq!(v104.wait_resident, "textures");
        assert_eq!(v104.submit_split, 0);
        assert!(!v104.off_line);
        assert!(v104.probe_neutral);
        assert_eq!(v104.ram_trim, "soft");
        assert_eq!(v104.windows_bar_mb, Some(256));
        assert_eq!(v104.texture_room_pct, 86);

        // Low FPS + VRAM exhaustion -> disables FG first, then steps down texture/res instead of starving Texture Room
        s.s_res = "720".into();
        s.dlss_mode = "dlaa".into();
        s.framegen = "2".into();
        s.texture_room_pct = 80;
        let bad_log = LogAnalysis {
            fps_samples: vec![60.0, 60.0, 14.4, 16.2, 18.0, 15.1],
            fps_entries: vec![
                (60.0, 16.7, Some(1)),
                (60.0, 16.7, Some(4)),
                (14.4, 69.6, Some(9106)),
                (16.2, 61.7, Some(9300)),
                (18.0, 55.5, Some(6500)),
                (15.1, 66.2, Some(9000)),
            ],
            no_room_count: 12,
            ..Default::default()
        };
        let res_down = s.calibrate_from_log(&bad_log, &rtx_5060_laptop);
        assert!(matches!(res_down, CalibrationResult::Adjusted(_)));
        assert_eq!(s.framegen, "0");
        assert_eq!(s.texture_room_pct, 88);
        assert_eq!(s.dlss_mode, "balanced");

        // Headroom >= 45 FPS + 0 VRAM overflow -> step quality up cleanly
        s.s_res = "540".into();
        s.texture_room_pct = 88;
        let good_log = LogAnalysis {
            fps_samples: vec![52.0, 49.5, 51.0, 48.0],
            ..Default::default()
        };
        let res_up = s.calibrate_from_log(&good_log, &rtx_5060_laptop);
        assert!(matches!(res_up, CalibrationResult::Adjusted(_)));
        assert_eq!(s.s_res, "626");

        // Menu-only session (< 4 gameplay samples) -> skipped cleanly
        let menu_only = LogAnalysis {
            fps_samples: vec![999.7, 1004.8],
            ..Default::default()
        };
        assert_eq!(s.calibrate_from_log(&menu_only, &rtx_5060_laptop), CalibrationResult::Skipped);
    }

    #[test]
    fn input_mode_switches_cleanly_between_keyboard_and_gamepads() {
        let mut cfg = DarnerSettings::default();
        assert!(!cfg.is_gamepad_mode());

        cfg.set_input_mode("gamepad");
        assert!(cfg.is_gamepad_mode());
        let args = cfg.build_play_args(true).join(" ");
        assert!(args.contains("DARNER_CONTROLS=gamepad"));
        assert!(args.contains("DARNER_MNK=0"));
        assert!(args.contains("DARNER_MOUSE_CAPTURE=0"));
        assert!(args.contains("DARNER_BINDINGS_ONLY=0"));

        // Preserved across individual optimization
        let hw = HardwareSnapshot::default();
        let _ = cfg.apply_individual_optimization(&hw);
        assert_eq!(cfg.controls, "gamepad");
        assert!(!cfg.mnk);

        cfg.set_input_mode("dualsense");
        cfg.pad_prompts = "playstation".into();
        cfg.dualsense_mode = "1".into();
        cfg.generic_pads = false;
        cfg.apply_pad_layout_preset("ps");
        assert_eq!(cfg.pad_buttons, "3,2,4,1,5,6,7,8,9,10,11,12");
        cfg.set_pad_button(0, 9);
        assert_eq!(cfg.pad_buttons, "9,2,4,1,5,6,7,8,9,10,11,12");
        cfg.set_pad_button(12, 13);
        assert_eq!(cfg.pad_buttons, "9,2,4,1,5,6,7,8,9,10,11,12,13,0,0,0");

        let ds_args = cfg.build_play_args(true).join(" ");
        assert!(ds_args.contains("DARNER_CONTROLS=dualsense"));
        assert!(ds_args.contains("DARNER_PROMPTS=playstation"));
        assert!(ds_args.contains("DARNER_DUALSENSE=1"));
        assert!(ds_args.contains("DARNER_GENERIC_PADS=0"));
        assert!(ds_args.contains("DARNER_PAD_BUTTONS=9,2,4,1,5,6,7,8,9,10,11,12,13,0,0,0"));
        assert!(ds_args.contains("DARNER_MNK=0"));

        cfg.set_input_mode("keyboard");
        assert!(!cfg.is_gamepad_mode());
        let kb_args = cfg.build_play_args(true).join(" ");
        assert!(kb_args.contains("DARNER_CONTROLS=keyboard"));
        assert!(kb_args.contains("DARNER_MNK=1"));
        assert!(kb_args.contains("DARNER_MOUSE_CAPTURE=1"));
        assert!(kb_args.contains("DARNER_BINDINGS_ONLY=1"));
    }

    #[test]
    fn play_args_adapt_to_probed_engine_capabilities_and_keep_shaders_flag() {
        let mut cfg = DarnerSettings::default();
        cfg.dlss_mode = "ultraperformance".into();
        cfg.reflex = "boost".into();
        cfg.framegen = "0".into();

        // Older darner build without --reflex or --fg-type
        let mut legacy_caps = EngineCapabilities::conservative_for(EngineKind::Darner);
        legacy_caps.supports_reflex = false;
        legacy_caps.supports_fg_type = false;
        let legacy_args = cfg.build_play_args_for_caps(true, &legacy_caps, true).join(" ");
        assert!(!legacy_args.contains("--reflex"));
        assert!(!legacy_args.contains("--fg-type"));
        assert!(legacy_args.contains("--no-framegen-ready"));
        assert!(legacy_args.contains("DARNER_KEEP_OLD_SHADERS=1"));
        assert!(legacy_args.contains("DARNER_LIBRARY_KEEP_OLD=1"));

        // Victory core without ultraperformance or --reflex
        let vic_caps = EngineCapabilities::conservative_for(EngineKind::Victory);
        let vic_args = cfg.build_play_args_for_caps(false, &vic_caps, false).join(" ");
        assert!(!vic_args.contains("--reflex"));
        assert!(vic_args.contains("--dlss performance"));
        assert!(vic_args.contains("VICTORY_THIN_THREADS="));
    }

    #[test]
    fn build_extreme_launch_supports_all_control_modes_and_trainer() {
        let mut cfg = DarnerSettings::default();
        let game = Path::new(r"C:\GTA6\Game");
        let title = Path::new(r"C:\GTA6\Game\game_scarlett_master.exe");
        let data = Path::new(r"C:\Data");
        let cache = Path::new(r"C:\CacheExtreme");
        let ini = Path::new(r"C:\controls.ini");

        // 1. Keyboard + Mouse + 1.3.0 parity flags & DARNER_* mapping
        cfg.set_input_mode("keyboard");
        cfg.skip_bink = true;
        cfg.tearing = false;
        cfg.dlss_preset = "K".into();
        cfg.framegen = "4".into();
        cfg.extra.insert("DARNER_VRAM_BUDGET_MB".into(), "6400".into());
        cfg.extra.insert("DARNER_PANEL".into(), "1".into());
        cfg.extra.insert("DARNER_STALL_REPORT".into(), "1".into());
        cfg.extra.insert("DARNER_SHARPEN".into(), "0.20".into());
        let (args, envs) = cfg.build_extreme_launch(title, game, data, cache, ini, true, true, false);
        assert_eq!(args[0], "run");
        assert!(args.contains(&"--execute".to_owned()));
        assert!(args.contains(&"series-s".to_owned()));
        assert!(args.windows(2).any(|w| w == ["--card-budget", "6400"]));
        let map: std::collections::BTreeMap<String, String> = envs.into_iter().collect();
        assert_eq!(map.get("LARP_CONTROLS").map(String::as_str), Some("mnk"));
        assert_eq!(map.get("LARP_MOUSE_CAMERA").map(String::as_str), Some("direct"));
        assert_eq!(map.get("LARP_MOUSE_CAMERA_SENS").map(String::as_str), Some("0.00150"));
        assert_eq!(map.get("LARP_MOUSE_SENS").map(String::as_str), Some("1.00"));
        assert_eq!(map.get("LARP_MAP_DRAG_SENS").map(String::as_str), Some("1.00"));
        assert_eq!(map.get("LARP_IME_DETACH").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_KEYBOARD_DRIVING").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_VEHICLE_AUTO_CENTER").map(String::as_str), Some("off"));
        assert!(!map.contains_key("LARP_LANGUAGE"), "language synced via settings.ini so F10 stays live");
        assert_eq!(map.get("LARP_COPY_MEMO").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_DESCRIPTOR_STRIPES").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_KEEP_WORLD_LOAD").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_SKIP_BINK").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_NO_TEARING").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_DLSS_PRESET").map(String::as_str), Some("K"));
        assert_eq!(map.get("LARP_MFG_UNLOCKER").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_PERF_OVERLAY").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_STALL_S").map(String::as_str), Some("0.5"));
        assert_eq!(map.get("LARP_SHARPENING").map(String::as_str), Some("0.20"));
        assert!(!map.contains_key("LARP_PIPELINE_WORKERS"));
        assert_eq!(map.get("LARP_PROMPTS").map(String::as_str), Some("keys"));
        assert_eq!(map.get("LARP_PIPELINE_WAIT_MS").map(String::as_str), Some("16"));
        assert!(!map.contains_key("LARP_KEPT_MIPS_MB"));
        assert!(!map.contains_key("LARP_FG_BACKEND"));
        assert_eq!(map.get("LARP_FG_PACE_MADE").map(String::as_str), Some("1"));
        assert_eq!(map.get("LARP_TRAINER").map(String::as_str), Some("1"));

        // Explicit Experimental overrides still pass through cleanly.
        cfg.extra.insert("LARP_PIPELINE_WAIT_MS".into(), "8".into());
        cfg.extra.insert("LARP_QUAD_VARIANT_WAIT".into(), "1".into());
        cfg.extra.insert("LARP_FG_BACKEND".into(), "streamline".into());
        let (_, envs_ov) = cfg.build_extreme_launch(title, game, data, cache, ini, true, false, false);
        let map_ov: std::collections::BTreeMap<String, String> = envs_ov.into_iter().collect();
        assert_eq!(map_ov.get("LARP_PIPELINE_WAIT_MS").map(String::as_str), Some("8"));
        assert_eq!(map_ov.get("LARP_QUAD_VARIANT_WAIT").map(String::as_str), Some("1"));
        assert_eq!(map_ov.get("LARP_FG_BACKEND").map(String::as_str), Some("streamline"));

        // Verify auto_center = "auto" (never legacy "driving") when autocenter_off is false
        cfg.vehicle_autocenter_off = false;
        let (_, envs_ac) = cfg.build_extreme_launch(title, game, data, cache, ini, false, false, false);
        let map_ac: std::collections::BTreeMap<String, String> = envs_ac.into_iter().collect();
        assert_eq!(map_ac.get("LARP_VEHICLE_AUTO_CENTER").map(String::as_str), Some("auto"));

        // 2. Xbox Gamepad
        cfg.set_input_mode("gamepad");
        let (_, envs_pad) = cfg.build_extreme_launch(title, game, data, cache, ini, false, false, false);
        let map_pad: std::collections::BTreeMap<String, String> = envs_pad.into_iter().collect();
        assert_eq!(map_pad.get("LARP_CONTROLS").map(String::as_str), Some("pad"));
        assert_eq!(map_pad.get("LARP_PROMPTS").map(String::as_str), Some("xbox"));

        // 3. DualSense + Preload + 6x MFG
        cfg.set_input_mode("dualsense");
        cfg.framegen = "6".into();
        let (_, envs_ds) = cfg.build_extreme_launch(title, game, data, cache, ini, false, false, true);
        let map_ds: std::collections::BTreeMap<String, String> = envs_ds.into_iter().collect();
        assert_eq!(map_ds.get("LARP_CONTROLS").map(String::as_str), Some("dualsense"));
        assert_eq!(map_ds.get("LARP_PROMPTS").map(String::as_str), Some("playstation"));
        assert_eq!(map_ds.get("LARP_DS_TRIGGERS").map(String::as_str), Some("1"));
        assert_eq!(map_ds.get("LARP_DS_HAPTICS").map(String::as_str), Some("1"));
        assert!(!map_ds.contains_key("LARP_DS_TRIGGER_RUMBLE"));
        // F10-editable FrameGen / upscaler settings are synced via settings.ini, not locked by env vars.
        assert!(!map_ds.contains_key("LARP_FRAME_GENERATION"));
        assert!(!map_ds.contains_key("LARP_FRAME_GENERATOR"));
        assert!(!map_ds.contains_key("LARP_UPSCALER"));
        assert_eq!(map_ds.get("LARP_MFG_UNLOCKER").map(String::as_str), Some("1"));
        assert_eq!(map_ds.get("LARP_PRELOAD").map(String::as_str), Some("1"));

        // MVFG 6x must NOT enable LARP_MFG_UNLOCKER (which only applies to NVIDIA DLSS-G).
        cfg.fg_type = "mvfg".into();
        let (_, envs_mvfg) = cfg.build_extreme_launch(title, game, data, cache, ini, false, false, false);
        let map_mvfg: std::collections::BTreeMap<String, String> = envs_mvfg.into_iter().collect();
        assert!(!map_mvfg.contains_key("LARP_MFG_UNLOCKER"));
    }

    #[test]
    fn save_extreme_settings_ini_merges_and_auto_enables_upscaler_for_fg() {
        let tmp = std::env::temp_dir().join("extreme_settings_merge_test.ini");
        let _ = std::fs::remove_file(&tmp);
        std::fs::write(&tmp, "# User F10 config\r\ncustom_f10_flag = keep_me\r\ndisplay_monitor = 2\r\nframe_generation = off\r\n").unwrap();

        let mut cfg = DarnerSettings::default();
        cfg.console = "series-s".into();
        cfg.dlss_mode = "off".into();
        cfg.framegen = "4".into();
        cfg.fg_type = "mvfg".into();
        cfg.fps_limit = 1000;
        cfg.first_person = true;
        cfg.exposure = "+0.5".into();
        cfg.sharpening = "0.3".into();
        cfg.save_extreme_settings_ini(&tmp).unwrap();

        let text = std::fs::read_to_string(&tmp).unwrap();
        assert!(text.contains("custom_f10_flag = keep_me"), "must preserve unmanaged F10 keys");
        assert!(text.contains("display_monitor = 2"), "must preserve unmanaged F10 keys");
        assert!(text.contains("first_person = on"));
        assert!(text.contains("exposure = +0.5"));
        assert!(text.contains("upscaler_sharpening = 0.3"));
        assert!(text.contains("frame_generation = 4x"));
        assert!(text.contains("frame_generator = mvfg"));
        assert!(text.contains("upscaler = default"), "FG requires upscaler dispatch for depth/MVs");
        assert!(text.contains("upscaler_mode = quality"));
        assert!(text.contains("frame_rate = default"));

        // Reverse sync: user edits inside F10 (exposure, first_person, framegen 3x, sharpening 0.4, hud_scale 75%)
        std::fs::write(
            &tmp,
            "frame_generation = 3x\r\nframe_generator = dlss\r\nupscaler_sharpening = 0.4\r\nexposure = -0.5\r\nfirst_person = off\r\nhud_scale = 75%\r\nreflex = on\r\n",
        )
        .unwrap();
        let synced = cfg.sync_from_extreme_settings_ini(&tmp);
        assert!(synced >= 7);
        assert_eq!(cfg.framegen, "3");
        assert_eq!(cfg.fg_type, "dlss");
        assert_eq!(cfg.sharpening, "0.4");
        assert_eq!(cfg.exposure, "-0.5");
        assert!(!cfg.first_person);
        assert_eq!(cfg.hud_scale, "75%");
        assert_eq!(cfg.reflex, "on");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn rtx_4060_8gb_auto_profile_heals_full_textures_and_fg_back_to_safe_defaults() {
        let rtx_4060 = HardwareSnapshot {
            cpu_brand: "13th Gen Intel(R) Core(TM) i5-13400F".into(),
            physical_cores: 10,
            logical_threads: 16,
            gpu_name: "NVIDIA GeForce RTX 4060".into(),
            gpu_vendor: GpuVendor::Nvidia,
            gpu_vram_gb: 8.00,
            ram_total_gb: 31.80,
            ..Default::default()
        };
        let mut s = DarnerSettings::default();
        s.texture_quality = String::new(); // "full" leaked from settings.ini / old config
        s.framegen = "2".into();
        s.console = "series-x".into();
        s.s_res = "720".into();

        assert!(s.enforce_profile_hardware_safety(&rtx_4060, "auto"));
        assert_eq!(s.texture_quality, "low");
        assert_eq!(s.framegen, "0");
        assert_eq!(s.console, "series-s");
        assert_eq!(s.s_res, "540");

        // On explicit MaxFPS with 8 GB VRAM, 3x..6x MFG + full textures are clamped cleanly to 2x + low.
        let mut maxfps = DarnerSettings::default();
        maxfps.texture_quality = String::new();
        maxfps.framegen = "4".into();
        assert!(maxfps.enforce_profile_hardware_safety(&rtx_4060, "maxfps"));
        assert_eq!(maxfps.texture_quality, "low");
        assert_eq!(maxfps.framegen, "2");
    }
}
