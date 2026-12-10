use crate::config::DarnerSettings;
use crate::detect::{CacheStats, LauncherConfig};
use crate::hardware::HardwareSnapshot;
use crate::logs::LogAnalysis;
use crate::saves::SaveOverview;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticAction {
    SwitchToLowTextures,
    DisableFrameGen,
    RunSmartPagefile,
    RunPreloadUsed,
    DownloadDlssSdk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticHint {
    pub severity: DiagnosticSeverity,
    pub title: String,
    pub detail: String,
    pub action: Option<DiagnosticAction>,
}

/// Scans session/game log text line-by-line and returns concrete, human-readable Russian diagnoses.
pub fn diagnose_log_text(text: &str) -> Vec<DiagnosticHint> {
    let lines: Vec<String> = text.lines().map(|l| l.to_ascii_lowercase()).collect();
    let has_line = |pred: &dyn Fn(&str) -> bool| lines.iter().any(|l| pred(l));

    let mut hints = Vec::new();

    if has_line(&|l| l.contains("unexpected argument '--reflex'") || l.contains("unexpected argument '--")) {
        hints.push(DiagnosticHint {
            severity: DiagnosticSeverity::Critical,
            title: "Старая/несовместимая сборка ядра для CLI-флага".into(),
            detail: "Выбранный exe ядра не поддерживает один из аргументов запуска (например, --reflex). Лаунчер теперь автоматически проверяет --help ядра и пропускает неподдерживаемые флаги.".into(),
            action: None,
        });
    }

    if has_line(&|l| l.contains("0x8007000e") || l.contains("failed to allocate") || l.contains("недостаточно ресурсов памяти")) {
        hints.push(DiagnosticHint {
            severity: DiagnosticSeverity::Critical,
            title: "Нехватка памяти / файла подкачки (0x8007000E)".into(),
            detail: "Windows или видеодрайвер исчерпали commit/VRAM. Включите «Умный файл подкачки 24 ГБ» во вкладке «Оптимизация и кэш», поставьте Low-текстуры и отключите FrameGen.".into(),
            action: Some(DiagnosticAction::RunSmartPagefile),
        });
    }

    if has_line(&|l| l.contains("no room, new textures wait")) {
        hints.push(DiagnosticHint {
            severity: DiagnosticSeverity::Warning,
            title: "Очередь текстур упёрлась в лимит VRAM (no room)".into(),
            detail: "Нехватка видеопамяти вызывает фризы и мерцание. Снизьте качество текстур до Low и выключите FrameGen на картах 8 ГБ.".into(),
            action: Some(DiagnosticAction::SwitchToLowTextures),
        });
    }

    if has_line(&|l| l.contains("shader does not translate") || l.contains("no wave32 lowering")) {
        hints.push(DiagnosticHint {
            severity: DiagnosticSeverity::Info,
            title: "Штатные предупреждения трансляции отдельных шейдеров Xbox".into(),
            detail: "Единичные compute-шейдеры консоли не транслируются 1-в-1 (например dbdbf36298727135). Это не вирус и не поломка ПК — такие отрисовки ядро безопасно пропускает.".into(),
            action: None,
        });
    }

    let streamline_ok = has_line(&|l| {
        l.contains("streamline loaded")
            || l.contains("upscalings by dlss")
            || l.contains("dlss: ngx core")
    });
    if !streamline_ok
        && has_line(&|l| {
            !l.contains("0.00 failed")
                && ((l.contains("streamline")
                    && (l.contains("not found") || l.contains("failed") || l.contains("error")))
                    || l.contains("dlss dlls not found")
                    || l.contains("neither dlss, fsr nor dittosr is there"))
        })
    {
        hints.push(DiagnosticHint {
            severity: DiagnosticSeverity::Warning,
            title: "Не найдены или повреждены файлы DLSS / FSR / Streamline".into(),
            detail: "Установите DLSS SDK или FSR SDK во вкладке «Оптимизация и кэш» (без апскейлера генерация кадров не получает векторы движения).".into(),
            action: Some(DiagnosticAction::DownloadDlssSdk),
        });
    }

    if has_line(&|l| {
        l.contains("presentcommon")
            || (l.contains("framegen") && l.contains("out of memory"))
            || (l.contains("frame generation") && l.contains("given up for the rest of the run"))
            || l.contains("slsettagforframe:")
    }) {
        hints.push(DiagnosticHint {
            severity: DiagnosticSeverity::Warning,
            title: "Сбой или нехватка памяти для FrameGen".into(),
            detail: "Попробуйте переключить генератор кадров на MVFG или отключить FrameGen (в игре по F10 или в лаунчере).".into(),
            action: Some(DiagnosticAction::DisableFrameGen),
        });
    }

    if has_line(&|l| l.contains("needs_pipelines") || (l.contains("preload") && l.contains("cache_empty"))) {
        hints.push(DiagnosticHint {
            severity: DiagnosticSeverity::Warning,
            title: "Требуется прогрев кэша пайплайнов".into(),
            detail: "Выполните «Прогреть кэш» один раз — далее прогрев автоматически сохранится даже при обновлении сборки или ядра.".into(),
            action: Some(DiagnosticAction::RunPreloadUsed),
        });
    }

    hints
}

/// Diagnoses an entire parsed [`LogAnalysis`] (preserving header `Streamline loaded` + warnings/errors + tail).
pub fn diagnose_analysis(a: &LogAnalysis) -> Vec<DiagnosticHint> {
    let mut buf = String::new();
    if !a.streamline_line.is_empty() {
        buf.push_str(&a.streamline_line);
        buf.push('\n');
    }
    for line in a.error_lines.iter().chain(a.warn_lines.iter()).chain(a.last_lines.iter()) {
        buf.push_str(line);
        buf.push('\n');
    }
    diagnose_log_text(&buf)
}

/// Builds a compact sanitized text bundle so users can copy one clean support report into Telegram.
pub fn build_support_report(
    version: &str,
    hw: &HardwareSnapshot,
    cache: &CacheStats,
    saves: &SaveOverview,
    lcfg: &LauncherConfig,
    darner: &DarnerSettings,
    log_tail: &[String],
) -> String {
    let mut out = String::new();
    out.push_str(&format!("=== LauncherGTAVI v{version} Support Bundle ===\n"));
    out.push_str(&format!("CPU: {} ({}C / {}T)\n", hw.cpu_brand, hw.physical_cores, hw.logical_threads));
    out.push_str(&format!("GPU: {} ({:?}, {:.2} GB VRAM)\n", hw.gpu_name, hw.gpu_vendor, hw.gpu_vram_gb));
    out.push_str(&format!(
        "RAM: {:.1}/{:.1} GB | Swap: {:.1}/{:.1} GB | Admin: {}\n",
        hw.ram_used_gb, hw.ram_total_gb, hw.swap_used_gb, hw.swap_total_gb, hw.is_admin
    ));
    out.push_str(&format!(
        "Profile: {} | Engine: {:?} | Input: {} | Console: {} | Scene: {}p | Res: {} | DLSS: {} | FG: {} | Tex: {} | BAR: {:?} MB\n",
        lcfg.selected_profile,
        lcfg.preferred_engine.as_deref().unwrap_or("darner"),
        darner.input_mode_id(),
        darner.console,
        darner.s_res,
        darner.res,
        darner.dlss_mode,
        darner.framegen,
        if darner.texture_quality.is_empty() { "full" } else { &darner.texture_quality },
        darner.windows_bar_mb
    ));
    out.push_str(&format!(
        "Cache: shaders={} ({:.1} MB) | lib={:.1} MB | warmed={} | DLSS={} FSR={}\n",
        cache.shader_files,
        cache.shader_bytes as f64 / (1024.0 * 1024.0),
        cache.library_bytes as f64 / (1024.0 * 1024.0),
        cache.current_exe_warmed,
        cache.dlss_ready,
        cache.fsr_ready
    ));
    out.push_str(&format!(
        "Saves: dir={} | containers={} | size={:.1} MB | backups={}\n",
        saves.data_root.display(),
        saves.container_count,
        saves.total_bytes as f64 / (1024.0 * 1024.0),
        saves.backup_count
    ));
    if !log_tail.is_empty() {
        out.push_str("\n--- Last log lines ---\n");
        for line in log_tail.iter().rev().take(25).collect::<Vec<_>>().into_iter().rev() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_reflex_oom_and_vram_errors() {
        let log = "error: unexpected argument '--reflex' found\nWARN: hr=0x8007000e Недостаточно ресурсов памяти\nWARN: no room, new textures wait";
        let hints = diagnose_log_text(log);
        assert!(hints.iter().any(|h| h.title.contains("CLI-флага")));
        assert!(hints.iter().any(|h| h.action == Some(DiagnosticAction::RunSmartPagefile)));
        assert!(hints.iter().any(|h| h.action == Some(DiagnosticAction::SwitchToLowTextures)));
    }

    #[test]
    fn does_not_false_trigger_dlss_error_across_unrelated_lines() {
        let log = "INFO darner_gpu::streamline: Streamline loaded (manual hooking, no downloads)\nWARN darner_gpu::pipeline: shader error=unrelated\nINFO darner_gpu::streamline: DLSS per frame: 0.95 upscalings by DLSS, 0.00 failed";
        let hints = diagnose_log_text(log);
        assert!(!hints.iter().any(|h| h.action == Some(DiagnosticAction::DownloadDlssSdk)));
    }
}
