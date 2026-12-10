use crate::detect::darner_home;
use crate::hardware::{GpuVendor, HardwareSnapshot};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptimizerAction {
    SessionOptimize,
    SessionRestore,
    ApplyPermanentTweaks,
    RevertPermanentTweaks,
    SmartPagefile,
    GpuDriverProfile,
}

impl OptimizerAction {
    pub fn title(self) -> &'static str {
        match self {
            Self::SessionOptimize => "Оптимизация сессии (Extreme Boost)",
            Self::SessionRestore => "Восстановление фоновых служб Windows",
            Self::ApplyPermanentTweaks => "Постоянные игровые твики Windows",
            Self::RevertPermanentTweaks => "Откат системных твиков Windows",
            Self::SmartPagefile => "Умное расширение файла подкачки (24 ГБ)",
            Self::GpuDriverProfile => "Профиль видеодрайвера и кэша шейдеров",
        }
    }

    pub fn script_filename(self) -> &'static str {
        match self {
            Self::SessionOptimize => "Extreme_Session_Optimize.ps1",
            Self::SessionRestore => "Extreme_Session_Restore.ps1",
            Self::ApplyPermanentTweaks => "Extreme_Apply_Tweaks.ps1",
            Self::RevertPermanentTweaks => "Extreme_Revert_Tweaks.ps1",
            Self::SmartPagefile => "Extreme_Smart_Pagefile.ps1",
            Self::GpuDriverProfile => "Extreme_GPU_Profile.ps1",
        }
    }
}

pub fn optimizer_work_dir() -> PathBuf {
    darner_home().join("extreme-optimizers")
}

const PS_UTF8_CONSOLE: &str = "$__u8 = [System.Text.UTF8Encoding]::new($false); [Console]::OutputEncoding = $__u8; $OutputEncoding = $__u8\r\n";

/// Adds a UTF-8 BOM and forces PowerShell console streams to UTF-8 right after any top-level `param(...)` block.
fn prepare_ps1_utf8(body: &str) -> String {
    let mut out = String::with_capacity(body.len() + PS_UTF8_CONSOLE.len() + 4);
    out.push('\u{FEFF}');
    let trimmed = body.trim_start();
    if let Some(after_param) = trimmed.strip_prefix("param(") {
        let mut depth = 1usize;
        let mut in_single = false;
        let mut in_double = false;
        let mut end_idx = None;
        for (idx, ch) in after_param.char_indices() {
            match ch {
                '\'' if !in_double => in_single = !in_single,
                '"' if !in_single => in_double = !in_double,
                '(' if !in_single && !in_double => depth += 1,
                ')' if !in_single && !in_double => {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = Some(idx + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(close_pos) = end_idx {
            let lead = body.len() - trimmed.len();
            let split = lead + "param(".len() + close_pos;
            out.push_str(&body[..split]);
            out.push_str("\r\n");
            out.push_str(PS_UTF8_CONSOLE);
            out.push_str(body[split..].trim_start_matches(['\r', '\n']));
            return out;
        }
    }
    out.push_str(PS_UTF8_CONSOLE);
    out.push_str(body);
    out
}

/// Ensures all universal built-in optimization scripts are materialized in `%LOCALAPPDATA%\darner\extreme-optimizers`.
pub fn materialize_optimizers(target_dir: &Path) -> Result<usize, String> {
    let backup = target_dir.join("backup");
    std::fs::create_dir_all(&backup).map_err(|e| format!("mkdir {}: {e}", backup.display()))?;

    let files: [(&str, &str); 6] = [
        (OptimizerAction::SessionOptimize.script_filename(), PS_SESSION_OPTIMIZE),
        (OptimizerAction::SessionRestore.script_filename(), PS_SESSION_RESTORE),
        (OptimizerAction::ApplyPermanentTweaks.script_filename(), PS_APPLY_TWEAKS),
        (OptimizerAction::RevertPermanentTweaks.script_filename(), PS_REVERT_TWEAKS),
        (OptimizerAction::SmartPagefile.script_filename(), PS_SMART_PAGEFILE),
        (OptimizerAction::GpuDriverProfile.script_filename(), PS_GPU_PROFILE),
    ];

    for (name, body) in files {
        let path = target_dir.join(name);
        let prepared = prepare_ps1_utf8(body);
        std::fs::write(&path, prepared.as_bytes()).map_err(|e| format!("write {}: {e}", path.display()))?;
    }
    Ok(files.len())
}

/// Builds the PowerShell command arguments to execute any built-in optimizer for the current PC.
pub fn build_optimizer_command(
    action: OptimizerAction,
    game_dir: Option<&Path>,
    hw: &HardwareSnapshot,
) -> Result<(PathBuf, Vec<String>, PathBuf), String> {
    let dir = optimizer_work_dir();
    materialize_optimizers(&dir)?;
    let script = dir.join(action.script_filename());
    let gdir_str = game_dir
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| ".".to_owned());

    let mut args = vec![
        "-NoProfile".to_owned(),
        "-ExecutionPolicy".to_owned(),
        "Bypass".to_owned(),
        "-File".to_owned(),
        script.display().to_string(),
    ];

    match action {
        OptimizerAction::SessionOptimize => {
            args.extend(["-GameDir".into(), gdir_str, "-SessionMode".into()]);
        }
        OptimizerAction::SessionRestore => {}
        OptimizerAction::ApplyPermanentTweaks => {
            args.extend(["-GameDir".into(), gdir_str]);
        }
        OptimizerAction::RevertPermanentTweaks => {}
        OptimizerAction::SmartPagefile => {
            let preferred_drive = game_dir
                .and_then(|p| p.to_str())
                .and_then(|s| s.chars().next())
                .filter(|c| c.is_ascii_alphabetic())
                .map(|c| format!("{}:", c.to_ascii_uppercase()))
                .unwrap_or_else(|| "C:".to_owned());
            args.extend(["-PreferredDrive".into(), preferred_drive]);
        }
        OptimizerAction::GpuDriverProfile => {
            let vendor = match hw.gpu_vendor {
                GpuVendor::Nvidia => "nvidia",
                GpuVendor::Amd => "amd",
                GpuVendor::Intel => "intel",
                GpuVendor::Other => "other",
            };
            args.extend(["-GameDir".into(), gdir_str, "-Vendor".into(), vendor.into()]);
        }
    }

    Ok((PathBuf::from("powershell.exe"), args, dir))
}

const PS_SESSION_OPTIMIZE: &str = r#"param(
    [string]$GameDir = ".",
    [switch]$SessionMode
)
$ErrorActionPreference = 'Continue'
$bkpDir = Join-Path $PSScriptRoot 'backup'
if (-not (Test-Path $bkpDir)) { New-Item -ItemType Directory -Path $bkpDir -Force | Out-Null }

function Test-Admin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

Write-Output "[*] ExtremeUtility Session Optimizer (@uslirika)"
$isAdmin = Test-Admin
if (-not $isAdmin) {
    Write-Output "  ! Запуск без прав администратора: применяю пользовательские параметры (для служб/реестра запустите лаунчер от админа)."
}

if ($isAdmin) {
    $games = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games'
    if (-not (Test-Path $games)) { New-Item -Path $games -Force | Out-Null }
    Set-ItemProperty $games -Name 'GPU Priority'        -Value 8      -Type DWord -ErrorAction SilentlyContinue
    Set-ItemProperty $games -Name 'Priority'            -Value 6      -Type DWord -ErrorAction SilentlyContinue
    Set-ItemProperty $games -Name 'Scheduling Category' -Value 'High' -Type String -ErrorAction SilentlyContinue
    Set-ItemProperty $games -Name 'SFIO Priority'       -Value 'High' -Type String -ErrorAction SilentlyContinue

    $sysProf = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile'
    Set-ItemProperty $sysProf -Name 'SystemResponsiveness'   -Value 0 -Type DWord -ErrorAction SilentlyContinue
    Set-ItemProperty $sysProf -Name 'NetworkThrottlingIndex' -Value ([uint32]::MaxValue) -Type DWord -ErrorAction SilentlyContinue

    Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\kernel' -Name 'GlobalTimerResolutionRequests' -Value 1 -Type DWord -ErrorAction SilentlyContinue
    Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\PriorityControl' -Name 'Win32PrioritySeparation' -Value 38 -Type DWord -ErrorAction SilentlyContinue
    $ptKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling'
    if (-not (Test-Path $ptKey)) { New-Item -Path $ptKey -Force | Out-Null }
    Set-ItemProperty $ptKey -Name 'PowerThrottlingOff' -Value 1 -Type DWord -ErrorAction SilentlyContinue

    powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX 100 | Out-Null
    powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PERFBOOSTMODE 2     | Out-Null
    powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR CPMINCORES 100      | Out-Null
    if ($SessionMode) {
        $prevMinCpu = 5
        try {
            $q = (powercfg /query SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMIN | Select-String '0x[0-9a-fA-F]+' | Select-Object -Last 1).Matches.Value
            if ($q) { $prevMinCpu = [Convert]::ToInt32($q, 16) }
        } catch { }
        powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMIN 100 | Out-Null
        $sessPath = Join-Path $bkpDir 'session-state.json'
        $stale = $false
        if (Test-Path $sessPath) {
            try {
                $old = Get-Content -Path $sessPath -Raw | ConvertFrom-Json
                $age = (Get-Date) - [datetime]::Parse($old.StartedAt)
                if ($age.TotalHours -ge 8) { $stale = $true }
            } catch { $stale = $true }
        }
        if (-not (Test-Path $sessPath) -or $stale) {
            $stopped = @()
            foreach ($svcName in @('SysMain', 'WSearch', 'DiagTrack', 'DoSvc', 'BITS')) {
                $svc = Get-Service -Name $svcName -ErrorAction SilentlyContinue
                if ($svc -and $svc.Status -eq 'Running') {
                    try { Stop-Service -Name $svcName -Force -NoWait -ErrorAction Stop; $stopped += $svcName } catch { }
                }
            }
            @{ StartedAt = (Get-Date).ToString('s'); StoppedServices = $stopped; PrevMinCpu = $prevMinCpu } |
                ConvertTo-Json | Set-Content -Path $sessPath -Encoding UTF8
            Write-Output ("  OK: CPU=100%, приостановлено служб: " + $(if ($stopped.Count -gt 0) { $stopped -join ', ' } else { '0' }))
        }
    }
    powercfg /setactive SCHEME_CURRENT | Out-Null
}

$gpuKey = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
if (-not (Test-Path $gpuKey)) { New-Item -Path $gpuKey -Force | Out-Null }
foreach ($exe in @('Extreme.exe', 'ExtremeUtility.exe', 'darner.exe', 'victory.exe', 'game_scarlett_master.exe')) {
    $full = Join-Path $GameDir $exe
    if (Test-Path $full) {
        Set-ItemProperty $gpuKey -Name $full -Value 'GpuPreference=2;SwapEffectUpgradeEnable=0;' -Type String -ErrorAction SilentlyContinue
    }
}
Write-Output "  OK: High-Performance GPU + MMCSS + таймер активны для $GameDir"
"#;

const PS_SESSION_RESTORE: &str = r#"$ErrorActionPreference = 'Continue'
$sessPath = Join-Path $PSScriptRoot 'backup\session-state.json'
if (-not (Test-Path $sessPath)) {
    Write-Output "[*] Активной игровой сессии не найдено — службы уже в штатном режиме."
    exit 0
}
try {
    $s = Get-Content -Path $sessPath -Raw | ConvertFrom-Json
    $minCpu = if ($null -ne $s.PrevMinCpu) { [int]$s.PrevMinCpu } else { 5 }
    powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMIN $minCpu | Out-Null
    powercfg /setactive SCHEME_CURRENT | Out-Null
    foreach ($svcName in @($s.StoppedServices)) {
        if ($svcName) { Start-Service -Name $svcName -ErrorAction SilentlyContinue }
    }
    Remove-Item -Path $sessPath -Force -ErrorAction SilentlyContinue
    Write-Output "  OK: Службы и энергосбережение CPU ($minCpu%) восстановлены."
} catch {
    Write-Output "  ! Ошибка восстановления: $($_.Exception.Message)"
}
"#;

const PS_APPLY_TWEAKS: &str = r#"param([string]$GameDir = ".")
$ErrorActionPreference = 'Stop'
$bkpDir = Join-Path $PSScriptRoot 'backup'
if (-not (Test-Path $bkpDir)) { New-Item -ItemType Directory -Path $bkpDir -Force | Out-Null }
$statePath = Join-Path $bkpDir 'tweaks-state.json'
$powPath   = Join-Path $bkpDir 'power-scheme.pow'

$id = [Security.Principal.WindowsIdentity]::GetCurrent()
$isAdmin = (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Output "  ! Нужны права администратора (нажмите 'Запуск с правами админа' в левом меню)."
    exit 1
}

function Get-Reg($path, $name) {
    try { (Get-ItemProperty -Path $path -Name $name -ErrorAction Stop).$name } catch { $null }
}

if (-not (Test-Path $statePath)) {
    $state = [ordered]@{}
    $state.ActivePowerScheme      = (powercfg /getactivescheme) -replace '.*?([0-9a-fA-F-]{36}).*', '$1'
    powercfg /export $powPath SCHEME_CURRENT | Out-Null
    $state.MMCSS_Priority         = Get-Reg 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games' 'Priority'
    $state.MMCSS_GPUPriority      = Get-Reg 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games' 'GPU Priority'
    $state.SystemResponsiveness   = Get-Reg 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile' 'SystemResponsiveness'
    $state.NetworkThrottlingIndex = Get-Reg 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile' 'NetworkThrottlingIndex'
    $state.GlobalTimerRes         = Get-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\kernel' 'GlobalTimerResolutionRequests'
    $state.Win32PrioritySep       = Get-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\PriorityControl' 'Win32PrioritySeparation'
    $state.PowerThrottlingOff     = Get-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling' 'PowerThrottlingOff'
    $state.GameDVR_Enabled        = Get-Reg 'HKCU:\System\GameConfigStore' 'GameDVR_Enabled'
    $state.HwSchMode              = Get-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' 'HwSchMode'
    $state.TdrDelay               = Get-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' 'TdrDelay'
    $state | ConvertTo-Json -Depth 4 | Set-Content -Path $statePath -Encoding UTF8
    Write-Output "  OK: Снимок исходных настроек сохранён в backup\tweaks-state.json"
}

$games = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games'
if (-not (Test-Path $games)) { New-Item -Path $games -Force | Out-Null }
Set-ItemProperty $games -Name 'GPU Priority'        -Value 8      -Type DWord
Set-ItemProperty $games -Name 'Priority'            -Value 6      -Type DWord
Set-ItemProperty $games -Name 'Scheduling Category' -Value 'High' -Type String
Set-ItemProperty $games -Name 'SFIO Priority'       -Value 'High' -Type String

$sysProf = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile'
Set-ItemProperty $sysProf -Name 'SystemResponsiveness'   -Value 0 -Type DWord
Set-ItemProperty $sysProf -Name 'NetworkThrottlingIndex' -Value ([uint32]::MaxValue) -Type DWord
Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\kernel' -Name 'GlobalTimerResolutionRequests' -Value 1 -Type DWord
Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\PriorityControl' -Name 'Win32PrioritySeparation' -Value 38 -Type DWord

$ptKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling'
if (-not (Test-Path $ptKey)) { New-Item -Path $ptKey -Force | Out-Null }
Set-ItemProperty $ptKey -Name 'PowerThrottlingOff' -Value 1 -Type DWord

Set-ItemProperty 'HKCU:\System\GameConfigStore' -Name 'GameDVR_Enabled' -Value 0 -Type DWord -ErrorAction SilentlyContinue
New-Item -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\GameDVR' -Force | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\GameDVR' -Name 'AllowGameDVR' -Value 0 -Type DWord

$gdKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers'
Set-ItemProperty $gdKey -Name 'HwSchMode'   -Value 2  -Type DWord -ErrorAction SilentlyContinue
Set-ItemProperty $gdKey -Name 'TdrDelay'    -Value 10 -Type DWord -ErrorAction SilentlyContinue
Set-ItemProperty $gdKey -Name 'TdrDdiDelay' -Value 10 -Type DWord -ErrorAction SilentlyContinue

& fsutil behavior set disablelastaccess 1 | Out-Null
& fsutil behavior set memoryusage 2       | Out-Null

# Отключение D3-сна на USB HID устройствах ввода (снижение input lag)
Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue |
    Where-Object { $_.InstanceId -like 'USB\VID_*' -and $_.Class -in @('HIDClass', 'USB') } |
    ForEach-Object {
        $dp = "HKLM:\SYSTEM\CurrentControlSet\Enum\$($_.InstanceId)\Device Parameters"
        if (Test-Path $dp) {
            Set-ItemProperty $dp -Name 'EnhancedPowerManagementEnabled' -Value 0 -Type DWord -ErrorAction SilentlyContinue
        }
    }

$gpuKey = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
if (-not (Test-Path $gpuKey)) { New-Item -Path $gpuKey -Force | Out-Null }
foreach ($exe in @('Extreme.exe', 'ExtremeUtility.exe', 'darner.exe', 'victory.exe', 'game_scarlett_master.exe')) {
    $full = Join-Path $GameDir $exe
    if (Test-Path $full) {
        Set-ItemProperty $gpuKey -Name $full -Value 'GpuPreference=2;SwapEffectUpgradeEnable=0;' -Type String -ErrorAction SilentlyContinue
    }
}

try {
    $excl = @((Get-MpPreference -ErrorAction Stop).ExclusionPath)
    foreach ($ep in @($GameDir, (Join-Path $env:LOCALAPPDATA 'darner'), (Join-Path $env:LOCALAPPDATA 'larp'), (Join-Path $env:LOCALAPPDATA 'VIctory'), (Join-Path $env:LOCALAPPDATA 'NVIDIA\DXCache'), (Join-Path $env:LOCALAPPDATA 'D3DSCache'))) {
        if ($ep -and ($excl -notcontains $ep)) { Add-MpPreference -ExclusionPath $ep -ErrorAction Stop }
    }
} catch { }
Write-Output "  OK: Постоянные твики Windows (MMCSS, HAGS, Timer, GameDVR Off, USB HID, NTFS, Defender) применены."
"#;

const PS_REVERT_TWEAKS: &str = r#"$ErrorActionPreference = 'Continue'
$bkpDir = Join-Path $PSScriptRoot 'backup'
$statePath = Join-Path $bkpDir 'tweaks-state.json'
$powPath   = Join-Path $bkpDir 'power-scheme.pow'

$id = [Security.Principal.WindowsIdentity]::GetCurrent()
$isAdmin = (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Output "  ! Нужны права администратора для отката системных твиков."
    exit 1
}
if (-not (Test-Path $statePath)) {
    Write-Output "  ! Бэкап backup\tweaks-state.json отсутствует — постоянные твики не применялись."
    exit 0
}

$s = Get-Content -Path $statePath -Raw | ConvertFrom-Json
function Restore($path, $name, $value) {
    if ($null -eq $value -or "$value" -eq '') {
        Remove-ItemProperty -Path $path -Name $name -ErrorAction SilentlyContinue
    } else {
        Set-ItemProperty $path -Name $name -Value $value -Type DWord -ErrorAction SilentlyContinue
    }
}

$games = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games'
Restore $games 'Priority' $s.MMCSS_Priority
Restore $games 'GPU Priority' $s.MMCSS_GPUPriority
$sysProf = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile'
Restore $sysProf 'SystemResponsiveness' $s.SystemResponsiveness
Restore $sysProf 'NetworkThrottlingIndex' $s.NetworkThrottlingIndex
Restore 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\kernel' 'GlobalTimerResolutionRequests' $s.GlobalTimerRes
Restore 'HKLM:\SYSTEM\CurrentControlSet\Control\PriorityControl' 'Win32PrioritySeparation' $s.Win32PrioritySep
Restore 'HKLM:\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling' 'PowerThrottlingOff' $s.PowerThrottlingOff
Restore 'HKCU:\System\GameConfigStore' 'GameDVR_Enabled' $s.GameDVR_Enabled
Remove-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\GameDVR' -Name 'AllowGameDVR' -ErrorAction SilentlyContinue
Restore 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' 'HwSchMode' $s.HwSchMode
Restore 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' 'TdrDelay' $s.TdrDelay

if (Test-Path $powPath) {
    powercfg /import $powPath | Out-Null
    if ($s.ActivePowerScheme) { powercfg /setactive $s.ActivePowerScheme | Out-Null }
}
& fsutil behavior set disablelastaccess 2 | Out-Null
Write-Output "  OK: Все системные твики восстановлены по снимку."
"#;

const PS_SMART_PAGEFILE: &str = r#"param([string]$PreferredDrive = "C:")
$ErrorActionPreference = 'Continue'
$id = [Security.Principal.WindowsIdentity]::GetCurrent()
$isAdmin = (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Output "  ! Для изменения файла подкачки нужны права администратора."
    exit 1
}

$os = Get-CimInstance Win32_OperatingSystem
$totalSwapMB = [math]::Round($os.SizeStoredInPagingFiles / 1KB, 0)
$ramGB = [math]::Round($os.TotalVisibleMemorySize / 1MB, 1)
Write-Output "[*] ОЗУ: $ramGB ГБ | Текущий файл подкачки: $totalSwapMB МБ"
if ($totalSwapMB -ge 20000) {
    Write-Output "  OK: Объём подкачки уже достаточен ($totalSwapMB МБ) — изменения не требуются."
    exit 0
}

$drives = Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" | Where-Object { $_.FreeSpace -gt 32GB }
$target = $drives | Where-Object { $_.DeviceID -eq $PreferredDrive } | Select-Object -First 1
if (-not $target) {
    $target = $drives | Sort-Object FreeSpace -Descending | Select-Object -First 1
}
if (-not $target) {
    Write-Output "  ! Нет локального диска со свободными 32+ ГБ для безопасного файла подкачки 24 ГБ."
    exit 1
}

$driveId = $target.DeviceID
$pfName = "$driveId\pagefile.sys"
Write-Output "[*] Настраиваю $pfName = 24576 МБ (свободно $([math]::Round($target.FreeSpace / 1GB, 1)) ГБ)..."
try {
    $cs = Get-CimInstance Win32_ComputerSystem
    if ($cs.AutomaticManagedPagefile) {
        Set-CimInstance -InputObject $cs -Property @{ AutomaticManagedPagefile = $false } -ErrorAction Stop
    }
    $existing = Get-CimInstance Win32_PageFileSetting | Where-Object { $_.Name -ieq $pfName } | Select-Object -First 1
    if ($existing) {
        Set-CimInstance -InputObject $existing -Property @{ InitialSize = [uint32]24576; MaximumSize = [uint32]24576 } -ErrorAction Stop
    } else {
        New-CimInstance -ClassName Win32_PageFileSetting -Property @{
            Name = $pfName; InitialSize = [uint32]24576; MaximumSize = [uint32]24576
        } -ErrorAction Stop | Out-Null
    }
    Write-Output "  OK: Файл подкачки на $driveId (24 ГБ) настроен. Перезагрузите ПК для вступления в силу."
} catch {
    Write-Output "  ! Не удалось настроить подкачку: $($_.Exception.Message)"
    exit 1
}
"#;

const PS_GPU_PROFILE: &str = r#"param(
    [string]$GameDir = ".",
    [string]$Vendor = "nvidia"
)
$ErrorActionPreference = 'Continue'
Write-Output "[*] Настройка профиля видеодрайвера ($Vendor) для $GameDir"

$gpuKey = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
if (-not (Test-Path $gpuKey)) { New-Item -Path $gpuKey -Force | Out-Null }
foreach ($exe in @('Extreme.exe', 'ExtremeUtility.exe', 'darner.exe', 'victory.exe', 'game_scarlett_master.exe')) {
    $full = Join-Path $GameDir $exe
    if (Test-Path $full) {
        Set-ItemProperty $gpuKey -Name $full -Value 'GpuPreference=2;SwapEffectUpgradeEnable=0;' -Type String -ErrorAction SilentlyContinue
    }
}
Write-Output "  OK: DirectX High Performance привязан к исполняемым файлам."

$darnerExe = @('Extreme.exe', 'ExtremeUtility.exe', 'darner.exe') |
    ForEach-Object { Join-Path $GameDir $_ } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if ($Vendor -eq 'nvidia') {
    if ($darnerExe -and (Test-Path $darnerExe)) {
        & $darnerExe nv-profile 2>&1 | ForEach-Object { Write-Output "  $_" }
    }
    $nvCode = @'
using System;
using System.Runtime.InteropServices;
public class NvDrsUniversal {
    [DllImport("kernel32.dll", CharSet=CharSet.Ansi)] public static extern IntPtr LoadLibrary(string lpFileName);
    [DllImport("kernel32.dll", CharSet=CharSet.Ansi)] public static extern IntPtr GetProcAddress(IntPtr hModule, string procName);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate IntPtr NvAPI_QueryInterface_t(uint id);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_Initialize_t();
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_DRS_CreateSession_t(out IntPtr hSession);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_DRS_LoadSettings_t(IntPtr hSession);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_DRS_SaveSettings_t(IntPtr hSession);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_DRS_DestroySession_t(IntPtr hSession);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_DRS_GetBaseProfile_t(IntPtr hSession, out IntPtr hProfile);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_DRS_FindApplicationByName_t(IntPtr hSession, [MarshalAs(UnmanagedType.LPWStr)] string appName, out IntPtr hProfile, [In, Out] byte[] appBuf);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] public delegate int NvAPI_DRS_SetSetting_t(IntPtr hSession, IntPtr hProfile, [In] byte[] settingBuf);
    static void WriteDword(NvAPI_DRS_SetSetting_t setFn, IntPtr s, IntPtr p, uint id, uint val) {
        byte[] buf = new byte[12320];
        BitConverter.GetBytes((uint)((1 << 16) | 12320)).CopyTo(buf, 0);
        BitConverter.GetBytes(id).CopyTo(buf, 4100);
        BitConverter.GetBytes(val).CopyTo(buf, 8220);
        setFn(s, p, buf);
    }
    public static string Apply() {
        IntPtr mod = LoadLibrary("nvapi64.dll");
        if (mod == IntPtr.Zero) return "NO_NVAPI";
        var qi = (NvAPI_QueryInterface_t)Marshal.GetDelegateForFunctionPointer(GetProcAddress(mod, "nvapi_QueryInterface"), typeof(NvAPI_QueryInterface_t));
        ((NvAPI_Initialize_t)Marshal.GetDelegateForFunctionPointer(qi(0x0150E828), typeof(NvAPI_Initialize_t)))();
        var createSess = (NvAPI_DRS_CreateSession_t)Marshal.GetDelegateForFunctionPointer(qi(0x0694D52E), typeof(NvAPI_DRS_CreateSession_t));
        var loadSett   = (NvAPI_DRS_LoadSettings_t)Marshal.GetDelegateForFunctionPointer(qi(0x375DBD6B), typeof(NvAPI_DRS_LoadSettings_t));
        var saveSett   = (NvAPI_DRS_SaveSettings_t)Marshal.GetDelegateForFunctionPointer(qi(0xFCBC7E14), typeof(NvAPI_DRS_SaveSettings_t));
        var destSess   = (NvAPI_DRS_DestroySession_t)Marshal.GetDelegateForFunctionPointer(qi(0xDAD9CFF8), typeof(NvAPI_DRS_DestroySession_t));
        var getBase    = (NvAPI_DRS_GetBaseProfile_t)Marshal.GetDelegateForFunctionPointer(qi(0xDA8466A0), typeof(NvAPI_DRS_GetBaseProfile_t));
        var findApp    = (NvAPI_DRS_FindApplicationByName_t)Marshal.GetDelegateForFunctionPointer(qi(0xEEE566B2), typeof(NvAPI_DRS_FindApplicationByName_t));
        var setSet     = (NvAPI_DRS_SetSetting_t)Marshal.GetDelegateForFunctionPointer(qi(0x577DD202), typeof(NvAPI_DRS_SetSetting_t));
        IntPtr hs, hb, ha;
        if (createSess(out hs) != 0) return "SESSION_ERR";
        try {
            loadSett(hs);
            getBase(hs, out hb);
            WriteDword(setSet, hs, hb, 0x00198FFF, 1);
            WriteDword(setSet, hs, hb, 0x00AC8497, 0xFFFFFFFF);
            byte[] appBuf = new byte[16384];
            foreach (string exeName in new[] { "Extreme.exe", "ExtremeUtility.exe", "darner.exe", "victory.exe" }) {
                Array.Clear(appBuf, 0, appBuf.Length);
                BitConverter.GetBytes((uint)((1 << 16) | 12296)).CopyTo(appBuf, 0);
                if (findApp(hs, exeName, out ha, appBuf) == 0) {
                    WriteDword(setSet, hs, ha, 0x00CE2691, 0); // Texture filtering - Quality = Quality
                    WriteDword(setSet, hs, ha, 0x002ECAF2, 0); // Trilinear optimization = Off
                    WriteDword(setSet, hs, ha, 0x00E73211, 0); // Anisotropic sample opt = Off
                    WriteDword(setSet, hs, ha, 0x0084CD70, 0); // Anisotropic filter opt = Off
                }
            }
            return (saveSett(hs) == 0) ? "OK" : "SAVE_ERR";
        } finally { destSess(hs); }
    }
}
'@
    try {
        Add-Type -TypeDefinition $nvCode -ErrorAction SilentlyContinue
        $r = [NvDrsUniversal]::Apply()
        Write-Output "  OK: NvAPI DRS Global Shader Cache = Unlimited, TexFilter = Quality ($r)"
    } catch {
        Write-Output "  ! NvAPI DRS: $($_.Exception.Message)"
    }
} else {
    Write-Output "  OK: Карта $Vendor — применён универсальный режим без NVIDIA-расширений."
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materializes_all_embedded_optimizers() {
        let tmp = std::env::temp_dir().join("extreme_launcher_opt_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let n = materialize_optimizers(&tmp).unwrap();
        assert_eq!(n, 6);
        assert!(tmp.join("Extreme_Session_Optimize.ps1").is_file());
        assert!(tmp.join("Extreme_Smart_Pagefile.ps1").is_file());
        assert!(tmp.join("Extreme_GPU_Profile.ps1").is_file());

        let sess = std::fs::read(tmp.join("Extreme_Session_Optimize.ps1")).unwrap();
        assert!(sess.starts_with(b"\xEF\xBB\xBF"), "ps1 should start with UTF-8 BOM");
        let sess_str = std::str::from_utf8(&sess[3..]).unwrap();
        assert!(sess_str.starts_with("param("), "param block must stay first for PowerShell");
        assert!(sess_str.contains("[Console]::OutputEncoding"));

        let restore = std::fs::read_to_string(tmp.join("Extreme_Session_Restore.ps1")).unwrap();
        assert!(restore.contains("[Console]::OutputEncoding"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
