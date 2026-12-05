use crate::hardware::{GpuVendor, HardwareSnapshot, parse_rtx_series};
use crate::logs::LogAnalysis;
use std::collections::BTreeMap;
use std::path::Path;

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
    pub wait_resident: bool,
    pub indirect_merge: bool,
    pub port_constants: bool,
    pub card_buffers_min_kb: u32,
    pub allocator_trim_s: u32,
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
            texture_catchup_full: true,
            scratch_card: "force".into(),
            thin_threads: 4,
            wide_threads: 4,
            pipeline_workers: 3,
            dstorage_workers: 3,
            under_threads: 6,
            land_threads: 6,
            dstorage_staging_next: true,
            fast_cores: true,
            submit_split: 0,
            off_line: false,
            placed_reuse: true,
            placed_order: true,
            placed_fills: true,
            card_forward: true,
            gpu_detile: true,
            wait_resident: false,
            indirect_merge: true,
            port_constants: true,
            card_buffers_min_kb: 256,
            allocator_trim_s: 20,
            ask_fast: true,
            ask_line: true,
            send_onepass: true,
            pack_small: true,
            refresh_add_sift: true,
            present_sent: true,
            fullscreen: true,
            tearing: true,
            streamline_present: true,
            skip_bink: false,
            face_mesh_fix: true,
            ambient_light: true,
            probe_neutral: true,
            ambient_air: true,
            controls: "keyboard".into(),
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
            extra: BTreeMap::new(),
        };
        s.apply_preset(ProfilePreset::Auto);
        s
    }
}

impl DarnerSettings {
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
        self.fps_limit = 60;
        self.dlss_preset = "auto".into();
        self.fg_type = "dlss".into();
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

        // 1. Scale CPU thread workers safely to any core/thread count (avoid P-core thrashing on 12-16T hybrid CPUs)
        let worker_cap = if threads <= 4 {
            2
        } else if threads <= 8 {
            4
        } else if threads <= 16 {
            6
        } else {
            8
        };
        self.thin_threads = worker_cap;
        self.wide_threads = worker_cap.min(4);
        self.dstorage_workers = if threads <= 4 { 2 } else { 3 };
        self.under_threads = if threads <= 4 { 4 } else if threads <= 16 { 6 } else { 8 };
        self.land_threads = if threads <= 4 { 2 } else if threads <= 8 { 4 } else if threads <= 16 { 6 } else { 8 };
        self.pipeline_workers = match threads {
            0..=4 => 1,
            5..=8 => 2,
            9..=16 => 3,
            _ => 4,
        };
        self.placed_order = true;
        self.placed_fills = true;
        self.card_forward = true;
        self.gpu_detile = true;
        self.held_levels = true;
        // DARNER_LEVELS_ON_DEMAND=1 breaks foliage and disables held_only()/small_when_full() in Darner.
        self.levels_on_demand = false;
        self.texture_catchup_full = true;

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
            // RTX 20/30 lack hardware DLSS FG (MFGUnlocker steals ~1 GB VRAM); <9.5 GB starves textures under FG.
            if !supports_dlss_fg || (vram > 0.0 && vram < 9.5) {
                self.framegen = "0".into();
            }
        } else if is_nvidia {
            // Non-RTX NVIDIA (e.g. GTX 10/16 series): keep Reflex/Present, avoid Tensor DLSS/DLSS-FG
            self.reflex = "on".into();
            self.streamline_present = true;
            self.dlss_mode = "off".into();
            self.framegen = "0".into();
        } else {
            // AMD Radeon / Intel Arc: disable NVIDIA-only Reflex/DLSS/Streamline overhead
            self.reflex = "off".into();
            self.streamline_present = false;
            self.dlss_mode = "off".into();
            self.framegen = "0".into();
        }

        // 3. Cap 16 GB RAM PCs (Windows reports ~15.7-16.0 GB) to avoid 40+ GB pagefile thrashing
        let is_low_ram = ram > 0.0 && ram <= 16.5;
        if is_low_ram {
            self.console = "series-s".into();
            self.res = "1080to1440".into();
            if self.s_res != "360" && self.s_res != "540" {
                self.s_res = "540".into();
            }
            self.texture_quality = "low".into();
            self.ambient_light = false;
            self.ambient_air = false;
            self.framegen = "0".into();
            self.pipeline_workers = self.pipeline_workers.min(2);
            self.allocator_trim_s = if ram < 14.0 { 15 } else { 20 };
            if is_rtx && matches!(self.dlss_mode.as_str(), "quality" | "dlaa") {
                self.dlss_mode = "balanced".into();
            }
        } else if ram > 0.0 {
            self.allocator_trim_s = if ram < 24.0 { 20 } else { 30 };
        }

        // 4. Guard GPU memory pool & texture room against real DXGI VRAM ceilings without starving textures
        let fg_active = self.framegen != "0";
        if vram > 0.0 && vram < 5.5 {
            self.texture_quality = "low".into();
            self.card_buffers_min_kb = 256;
            self.texture_room_pct = self.texture_room_pct.clamp(80, 84);
        } else if vram > 0.0 && vram < 7.5 {
            if self.texture_quality.is_empty() || self.texture_quality == "medium" {
                self.texture_quality = "half".into();
            }
            self.card_buffers_min_kb = 256;
            self.texture_room_pct = self.texture_room_pct.clamp(82, 86);
        } else if vram > 0.0 && vram < 9.5 {
            // 8 GB VRAM cards (real Windows DXGI budget on laptops/desktops is ~6.2-6.5 GB)
            if self.texture_quality.is_empty() || self.texture_quality == "medium" {
                self.texture_quality = "low".into();
            }
            if self.console == "series-x" {
                self.console = "series-s".into();
            }
            if self.res == "1440" || self.res == "4k" {
                self.res = "1080to1440".into();
            }
            self.card_buffers_min_kb = 256;
            self.texture_room_pct = if fg_active {
                self.texture_room_pct.min(82)
            } else {
                self.texture_room_pct.clamp(86, 90)
            };
        } else if vram >= 11.5 {
            self.card_buffers_min_kb = 1024;
            self.texture_room_pct = if fg_active {
                self.texture_room_pct.clamp(84, 88)
            } else {
                self.texture_room_pct.clamp(88, 92)
            };
        } else {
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
            self.texture_room_pct = if vram > 0.0 && vram < 7.5 { 84 } else { 88 };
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
            // Laptop/desktop 8 GB cards (6.2-6.5 GB DXGI budget) overflow VRAM with half textures; default to low.
            self.texture_quality = "low".into();
            self.texture_room_pct = 88;
            self.s_res = "626".into();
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

        // Universal low-latency bus & keyboard optimizations (SUBMIT_SPLIT=0 prevents distant tree/texture flicker)
        self.dstorage_staging_next = true;
        self.fast_cores = true;
        self.submit_split = 0;
        self.off_line = false;
        self.placed_reuse = true;
        self.wait_resident = false;
        self.indirect_merge = true;
        self.port_constants = true;
        self.scratch_card = "force".into();
        self.ask_fast = true;
        self.ask_line = true;
        self.send_onepass = true;
        self.pack_small = true;
        self.refresh_add_sift = true;
        self.present_sent = true;
        self.fullscreen = true;
        self.tearing = true;
        self.mnk = true;
        self.controls = "keyboard".into();
        self.mouse_capture = true;
        self.ime_english = true;
        self.bindings_only = true;
        self.drive_space_rb = true;
        self.levels_on_demand = false;
        self.texture_catchup_full = true;
        self.probe_neutral = true;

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

    /// Migrates saved settings from launcher v1.0.5 or earlier so flicker/VRAM issues
    /// (SUBMIT_SPLIT=2, missing DARNER_PROBE_NEUTRAL, LEVELS_ON_DEMAND=1, unsafe FG, half tex on 8 GB) are healed.
    pub fn migrate_from_older_schema(&mut self, hw: &HardwareSnapshot, selected_profile: &str) {
        self.levels_on_demand = false;
        self.texture_catchup_full = true;
        self.submit_split = 0;
        self.off_line = false;
        self.probe_neutral = true;
        self.allocator_trim_s = if hw.ram_total_gb > 0.0 && hw.ram_total_gb <= 16.5 { 15 } else { 20 };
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
        let starved_room = self.framegen == "0" && self.texture_room_pct < 84;
        if unsafe_fg || starved_room || (ram > 0.0 && ram <= 16.5) {
            self.apply_hardware_constraints(hw);
        }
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
        self.wait_resident = flag("DARNER_WAIT_RESIDENT", self.wait_resident);
        self.indirect_merge = flag("DARNER_INDIRECT_MERGE", self.indirect_merge);
        self.port_constants = flag("DARNER_PORT_CONSTANTS", self.port_constants);
        if let Some(v) = get("DARNER_CARD_BUFFERS_MIN_KB").and_then(|n| n.parse().ok()) { self.card_buffers_min_kb = v; }
        if let Some(v) = get("DARNER_ALLOCATOR_TRIM_S").and_then(|n| n.parse().ok()) { self.allocator_trim_s = v; }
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
        self.mnk = flag("DARNER_MNK", self.mnk);
        self.mouse_capture = flag("DARNER_MOUSE_CAPTURE", self.mouse_capture);
        self.ime_english = flag("DARNER_IME_ENGLISH", self.ime_english);
        self.bindings_only = flag("DARNER_BINDINGS_ONLY", self.bindings_only);
        self.drive_space_rb = flag("DARNER_DRIVE_SPACE_RB", self.drive_space_rb);
        if let Some(v) = get("DARNER_MOUSE_SENS").and_then(|n| n.parse().ok()) { self.mouse_sens = v; }
        if let Some(v) = get("DARNER_WHEEL_SENS").and_then(|n| n.parse().ok()) { self.wheel_sens = v; }
        if let Some(v) = get("DARNER_MAP_DRAG_SENS").and_then(|n| n.parse().ok()) { self.map_drag_sens = v; }
        self.invert_y = flag("DARNER_MOUSE_INVERT_Y", self.invert_y);
        self.vehicle_autocenter_off = flag("DARNER_VEHICLE_CAM_AUTOCENTER_OFF", self.vehicle_autocenter_off);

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
            "DARNER_ALLOCATOR_TRIM_S", "DARNER_ASK_FAST", "DARNER_ASK_LINE", "DARNER_SEND_ONEPASS",
            "DARNER_PACK_SMALL", "DARNER_REFRESH_ADD_SIFT", "DARNER_PRESENT_SENT",
            "DARNER_FULLSCREEN", "DARNER_TEARING", "DARNER_STREAMLINE_PRESENT", "DARNER_SKIP_BINK", "DARNER_LEAVE_OUT",
            "DARNER_AMBIENT", "DARNER_PROBE_NEUTRAL", "DARNER_AMBIENT_AIR", "DARNER_CONTROLS", "DARNER_MNK",
            "DARNER_MOUSE_CAPTURE", "DARNER_IME_ENGLISH", "DARNER_BINDINGS_ONLY", "DARNER_DRIVE_SPACE_RB",
            "DARNER_MOUSE_SENS", "DARNER_WHEEL_SENS", "DARNER_MAP_DRAG_SENS",
            "DARNER_MOUSE_INVERT_Y", "DARNER_VEHICLE_CAM_AUTOCENTER_OFF",
        ];
        self.extra.clear();
        for (k, v) in map {
            if !known.contains(&k.as_str()) {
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
        m.insert("DARNER_WAIT_RESIDENT".into(), b(self.wait_resident));
        m.insert("DARNER_INDIRECT_MERGE".into(), b(self.indirect_merge));
        m.insert("DARNER_PORT_CONSTANTS".into(), b(self.port_constants));
        m.insert("DARNER_CARD_BUFFERS_MIN_KB".into(), self.card_buffers_min_kb.to_string());
        m.insert("DARNER_ALLOCATOR_TRIM_S".into(), self.allocator_trim_s.to_string());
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

    /// Builds exact CLI arguments for `darner.exe play ...` (or `victory.exe play ...`).
    pub fn build_play_args(&self, is_darner: bool) -> Vec<String> {
        let mut args = vec!["play".to_owned()];
        if self.console == "series-s" {
            args.push("--series-s".into());
        }
        args.extend(["--res".into(), self.res.clone()]);
        args.extend(["--dlss".into(), self.dlss_mode.clone()]);
        args.extend(["--fps".into(), self.fps_limit.to_string()]);

        if is_darner {
            if matches!(self.framegen.as_str(), "2" | "3" | "4" | "5" | "6") {
                args.extend(["--fg-type".into(), self.fg_type.clone(), "--framegen".into(), self.framegen.clone()]);
            } else {
                args.push("--no-framegen-ready".into());
            }
            if matches!(self.reflex.as_str(), "on" | "boost") {
                args.extend(["--reflex".into(), self.reflex.clone()]);
            }
        }

        let pfx = if is_darner { "DARNER" } else { "VICTORY" };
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
        push_set(&format!("{pfx}_WAIT_RESIDENT"), b(self.wait_resident));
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
        }
        if self.mnk {
            push_set(&format!("{pfx}_MNK"), "1");
            push_set(&format!("{pfx}_MOUSE_CAPTURE"), b(self.mouse_capture));
            push_set(&format!("{pfx}_IME_ENGLISH"), b(self.ime_english));
        } else {
            push_set(&format!("{pfx}_MNK"), "0");
        }

        if is_darner {
            push_set("DARNER_CONTROLS", &self.controls);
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
        }

        args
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
        assert!(joined.contains("DARNER_CARD_FORWARD=1"));
        assert!(joined.contains("DARNER_GPU_DETILE=1"));
        assert!(joined.contains("DARNER_LEVELS_ON_DEMAND=0"));
        assert!(joined.contains("DARNER_TEXTURE_CATCHUP_FULL=1"));
        assert!(joined.contains("DARNER_SUBMIT_SPLIT=0"));
        assert!(joined.contains("DARNER_PROBE_NEUTRAL=0.3"));
        assert!(joined.contains("DARNER_LEAVE_OUT=731a39171b568298"));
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
        assert_eq!(s_amd.dlss_mode, "off");
        assert_eq!(s_amd.reflex, "off");
        assert!(!s_amd.streamline_present);
        assert_eq!(s_amd.thin_threads, 6);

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
        assert_eq!(s_low.dlss_mode, "off");
        assert_eq!(s_low.texture_quality, "low");
        assert_eq!(s_low.thin_threads, 2);

        let mut ultra_on_low = DarnerSettings::default();
        let _ = ultra_on_low.apply_preset_for_hardware(ProfilePreset::Ultra, &low_nv);
        assert_eq!(ultra_on_low.dlss_mode, "off");
        assert_eq!(ultra_on_low.texture_quality, "low");
        assert_eq!(ultra_on_low.card_buffers_min_kb, 256);

        let mut maxfps_on_amd = DarnerSettings::default();
        let _ = maxfps_on_amd.apply_preset_for_hardware(ProfilePreset::MaxFps, &amd_mid);
        assert_eq!(maxfps_on_amd.dlss_mode, "off");
        assert_eq!(maxfps_on_amd.framegen, "0");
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
        assert_eq!(s.texture_room_pct, 88);
        assert_eq!(s.texture_quality, "low");
        assert_eq!(s.s_res, "626");
        assert_eq!(s.dlss_mode, "balanced");
        assert_eq!(s.framegen, "0");
        assert_eq!(s.submit_split, 0);
        assert!(!s.off_line);
        assert!(s.probe_neutral);
        assert!(!s.levels_on_demand);
        assert!(s.texture_catchup_full);
        assert_eq!(s.thin_threads, 6);
        assert_eq!(s.wide_threads, 4);

        // Devil Brown regression test: RTX 3060 Ti 8 GB + 15.75 GB RAM
        let rtx_3060ti_16gb = HardwareSnapshot {
            cpu_brand: "12th Gen Intel(R) Core(TM) i5-12400".into(),
            physical_cores: 6,
            logical_threads: 12,
            gpu_name: "NVIDIA GeForce RTX 3060 Ti".into(),
            gpu_vendor: GpuVendor::Nvidia,
            gpu_vram_gb: 8.00,
            ram_total_gb: 15.75,
            ..Default::default()
        };
        let mut s30 = DarnerSettings::default();
        let (p30, _) = s30.apply_individual_optimization(&rtx_3060ti_16gb);
        assert_eq!(p30, ProfilePreset::Low);
        assert_eq!(s30.framegen, "0");
        assert_eq!(s30.s_res, "540");
        assert_eq!(s30.texture_quality, "low");
        assert!(!s30.ambient_light);
        assert!(!s30.ambient_air);
        assert!(!s30.levels_on_demand);
        assert_eq!(s30.texture_room_pct, 88);

        // Migration heals broken v1.0.4/v1.0.5 settings automatically
        let mut v104 = DarnerSettings::default();
        v104.framegen = "2".into();
        v104.levels_on_demand = true;
        v104.submit_split = 2;
        v104.off_line = true;
        v104.probe_neutral = false;
        v104.texture_room_pct = 76;
        v104.migrate_from_older_schema(&rtx_3060ti_16gb, "auto");
        assert_eq!(v104.framegen, "0");
        assert!(!v104.levels_on_demand);
        assert_eq!(v104.submit_split, 0);
        assert!(!v104.off_line);
        assert!(v104.probe_neutral);
        assert_eq!(v104.texture_room_pct, 88);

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
}
