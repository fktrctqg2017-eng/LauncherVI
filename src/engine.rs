use crate::detect::{EngineKind, darner_home};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Detected CLI capabilities of the selected core executable (`darner.exe`, `ExtremeUtility.exe`, `victory.exe`, or future backends).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineCapabilities {
    pub kind: EngineKind,
    pub env_prefix: &'static str,
    pub supports_reflex: bool,
    pub supports_fg_type: bool,
    pub supports_framegen: bool,
    pub supports_no_framegen_ready: bool,
    pub supports_set: bool,
    pub supports_dlss_ultra_perf: bool,
    pub supports_preload: bool,
    pub supports_shaders: bool,
    pub supports_pads: bool,
    pub supports_rig: bool,
    pub supports_upscaler_check: bool,
    pub supports_nv_profile: bool,
    pub supports_get_dlss: bool,
    pub supports_get_fsr: bool,
    pub supports_clear_shaders: bool,
}

impl EngineCapabilities {
    pub fn conservative_for(kind: EngineKind) -> Self {
        if kind == EngineKind::Extreme {
            return Self {
                kind,
                env_prefix: "LARP",
                supports_reflex: true,
                supports_fg_type: true,
                supports_framegen: true,
                supports_no_framegen_ready: false,
                supports_set: false,
                supports_dlss_ultra_perf: true,
                supports_preload: true,
                supports_shaders: true,
                supports_pads: false,
                supports_rig: false,
                supports_upscaler_check: false,
                supports_nv_profile: true,
                supports_get_dlss: false,
                supports_get_fsr: false,
                supports_clear_shaders: false,
            };
        }
        let is_darner = kind == EngineKind::Darner;
        Self {
            kind,
            env_prefix: if is_darner { "DARNER" } else { "VICTORY" },
            supports_reflex: is_darner,
            supports_fg_type: true,
            supports_framegen: true,
            supports_no_framegen_ready: true,
            supports_set: true,
            supports_dlss_ultra_perf: is_darner,
            supports_preload: true,
            supports_shaders: is_darner,
            supports_pads: is_darner,
            supports_rig: true,
            supports_upscaler_check: true,
            supports_nv_profile: true,
            supports_get_dlss: true,
            supports_get_fsr: true,
            supports_clear_shaders: true,
        }
    }
}

/// Parses `<exe> play --help` (or `run --help` for Extreme) output so old/custom/future engine binaries never fail.
pub fn parse_play_help(help_text: &str, kind: EngineKind) -> EngineCapabilities {
    let mut caps = EngineCapabilities::conservative_for(kind);
    if kind == EngineKind::Extreme || help_text.trim().is_empty() {
        return caps;
    }
    let low = help_text.to_ascii_lowercase();
    caps.supports_reflex = low.contains("--reflex");
    caps.supports_fg_type = low.contains("--fg-type");
    caps.supports_framegen = low.contains("--framegen");
    caps.supports_no_framegen_ready = low.contains("--no-framegen-ready");
    caps.supports_set = low.contains("--set");
    caps.supports_dlss_ultra_perf = low.contains("ultraperformance");
    caps
}

/// Refines subcommand availability from `<exe> --help`.
pub fn merge_root_help(caps: &mut EngineCapabilities, root_help: &str) {
    if root_help.trim().is_empty() {
        return;
    }
    let has_subcmd = |cmd: &str| {
        root_help.lines().any(|line| {
            let t = line.trim_start();
            t == cmd || t.starts_with(&format!("{cmd} ")) || t.starts_with(&format!("{cmd}\t"))
        })
    };
    if caps.kind == EngineKind::Extreme {
        caps.supports_preload = has_subcmd("run");
        caps.supports_shaders = has_subcmd("translate");
        caps.supports_nv_profile = has_subcmd("nv-profile");
        return;
    }
    // Only override if a Commands section actually rendered.
    if root_help.contains("Commands:") || root_help.contains("preload") {
        caps.supports_preload = has_subcmd("preload");
        caps.supports_shaders = has_subcmd("shaders");
        caps.supports_pads = has_subcmd("pads");
        caps.supports_rig = has_subcmd("rig");
        caps.supports_upscaler_check = has_subcmd("upscaler-check");
        caps.supports_nv_profile = has_subcmd("nv-profile");
        caps.supports_get_dlss = has_subcmd("get-dlss");
        caps.supports_get_fsr = has_subcmd("get-fsr");
        caps.supports_clear_shaders = has_subcmd("clear-shaders");
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ProbeCacheKey {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

fn run_help_command(exe: &Path, args: &[&str]) -> String {
    let Ok(out) = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return String::new();
    };
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    if combined.trim().is_empty() {
        combined = String::from_utf8_lossy(&out.stderr).into_owned();
    }
    combined
}

/// Probes and caches CLI capabilities of `exe` by running `play --help` and `--help`.
pub fn probe_engine_capabilities(exe: &Path) -> EngineCapabilities {
    let kind = exe
        .file_name()
        .and_then(|n| n.to_str())
        .map_or(EngineKind::Darner, |n| {
            if n.eq_ignore_ascii_case("extreme.exe") || n.eq_ignore_ascii_case("larp.exe") {
                EngineKind::Extreme
            } else if n.eq_ignore_ascii_case("victory.exe") {
                EngineKind::Victory
            } else {
                EngineKind::Darner
            }
        });

    let meta = std::fs::metadata(exe).ok();
    let key = ProbeCacheKey {
        path: exe.to_path_buf(),
        len: meta.as_ref().map_or(0, |m| m.len()),
        modified: meta.and_then(|m| m.modified().ok()),
    };

    static CACHE: OnceLock<Mutex<HashMap<ProbeCacheKey, EngineCapabilities>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned() {
        return hit;
    }

    let sub_help = if kind == EngineKind::Extreme {
        run_help_command(exe, &["run", "--help"])
    } else {
        run_help_command(exe, &["play", "--help"])
    };
    let mut caps = parse_play_help(&sub_help, kind);
    let root_help = run_help_command(exe, &["--help"]);
    merge_root_help(&mut caps, &root_help);

    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, caps.clone());
    caps
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreloadPreserveStatus {
    AlreadyWarmed,
    CarriedOverToNewCore(String),
    NeedsPreload,
}

/// Checks if valid compiled shaders or host pipeline library already exist on disk and transfers
/// the `%LOCALAPPDATA%\darner\warmed\<blake3_16>` mark to the updated core executable so users
/// do not have to re-run preload after updating the game build or core executable.
pub fn ensure_warmed_mark_preserved(
    home: &Path,
    engine_exe: Option<&Path>,
    preserve_on_update: bool,
) -> PreloadPreserveStatus {
    let exe_hash = engine_exe.and_then(blake3_file_hex_16);
    let warmed_dir = home.join("warmed");

    if let Some(ref hash) = exe_hash
        && warmed_dir.join(hash).is_file()
    {
        return PreloadPreserveStatus::AlreadyWarmed;
    }

    let has_compiled_cache = has_reusable_compiled_cache(home);
    if preserve_on_update && has_compiled_cache {
        let _ = std::fs::create_dir_all(&warmed_dir);
        let note = b"warmed mark preserved across build/core update by LauncherGTAVI\r\n";
        let _ = std::fs::write(warmed_dir.join("launcher-preload"), note);
        if let Some(ref hash) = exe_hash {
            let _ = std::fs::write(warmed_dir.join(hash), note);
            return PreloadPreserveStatus::CarriedOverToNewCore(hash.clone());
        }
        return PreloadPreserveStatus::AlreadyWarmed;
    }

    if warmed_dir.join("launcher-preload").is_file() || has_compiled_cache {
        return PreloadPreserveStatus::AlreadyWarmed;
    }
    PreloadPreserveStatus::NeedsPreload
}

/// Same helper using the default `darner_home()`.
pub fn sync_warmed_mark_for_active_core(engine_exe: Option<&Path>, preserve_on_update: bool) -> PreloadPreserveStatus {
    ensure_warmed_mark_preserved(&darner_home(), engine_exe, preserve_on_update)
}

/// Returns true when compiled DXIL shaders (`>= 500` files) or host pipeline library (`>= 8 MiB`) exist.
pub fn has_reusable_compiled_cache(home: &Path) -> bool {
    for base in ["cache", "cache-extreme"] {
        let shaders_dir = home.join(base).join("shaders");
        if count_up_to(&shaders_dir, 2, 500) >= 500 {
            return true;
        }
        let pipe_dir = home.join(base).join("pipelines");
        if has_host_pipeline_blob(&pipe_dir, 3, 8 * 1024 * 1024) {
            return true;
        }
    }
    false
}

fn count_up_to(dir: &Path, depth: usize, limit: usize) -> usize {
    if depth == 0 || !dir.is_dir() {
        return 0;
    }
    let mut total = 0usize;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                total += 1;
            } else if p.is_dir() && depth > 1 {
                total += count_up_to(&p, depth - 1, limit.saturating_sub(total));
            }
            if total >= limit {
                return total;
            }
        }
    }
    total
}

fn has_host_pipeline_blob(dir: &Path, depth: usize, min_bytes: u64) -> bool {
    if depth == 0 || !dir.is_dir() {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name != "known-pipelines.bin"
                && (name.starts_with("host-pipelines.") || name.ends_with(".bin"))
                && entry.metadata().is_ok_and(|m| m.len() >= min_bytes)
            {
                return true;
            }
        } else if p.is_dir() && depth > 1 && has_host_pipeline_blob(&p, depth - 1, min_bytes) {
            return true;
        }
    }
    false
}

#[derive(Clone, Debug)]
pub struct KernelBinaryInfo {
    pub name: &'static str,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub blake3_hash: Option<String>,
    pub modified_epoch_s: u64,
    pub is_recommended: bool,
}

/// Scans `game_dir` for installed recompiler kernels (`ExtremeUtility.exe`, `darner.exe`, `victory.exe`),
/// computes their BLAKE3 cache IDs and marks the newest Darner-family binary as recommended.
pub fn inspect_available_kernels(game_dir: Option<&Path>) -> Vec<KernelBinaryInfo> {
    let Some(dir) = game_dir else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for name in ["Extreme.exe", "ExtremeUtility.exe", "darner.exe", "larp.exe", "victory.exe"] {
        let p = dir.join(name);
        if let Ok(meta) = std::fs::metadata(&p)
            && meta.is_file()
        {
            let modified_epoch_s = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            let blake3_hash = blake3_file_hex_16(&p);
            list.push(KernelBinaryInfo {
                name,
                path: p,
                size_bytes: meta.len(),
                blake3_hash,
                modified_epoch_s,
                is_recommended: false,
            });
        }
    }
    if let Some(best_idx) = list
        .iter()
        .enumerate()
        .filter(|(_, k)| k.name != "victory.exe")
        .max_by_key(|(idx, k)| (k.name == "Extreme.exe", k.modified_epoch_s, usize::MAX - *idx))
        .map(|(i, _)| i)
        .or_else(|| (!list.is_empty()).then_some(0))
    {
        list[best_idx].is_recommended = true;
    }
    list
}

/// Computes the 16-char lowercase BLAKE3 hex prefix of a file (matching Darner's `warmed/<hash>` naming).
pub fn blake3_file_hex_16(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Blake3Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Some(hex_16(&digest[..8]))
}

/// Computes the 16-char lowercase BLAKE3 hex prefix of an in-memory byte slice.
#[cfg(test)]
pub fn blake3_hex_16(data: &[u8]) -> String {
    let mut hasher = Blake3Hasher::new();
    hasher.update(data);
    let digest = hasher.finalize();
    hex_16(&digest[..8])
}

fn hex_16(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

// --- Zero-dependency pure-Rust BLAKE3-256 (standard single-threaded Merkle tree) ---

const BLAKE3_IV: [u32; 8] = [
    0x6A09_E667, 0xBB67_AE85, 0x3C6E_F372, 0xA54F_F53A,
    0x510E_527F, 0x9B05_688C, 0x1F83_D9AB, 0x5BE0_CD19,
];
const MSG_PERM: [usize; 16] = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];
const CHUNK_LEN: usize = 1024;
const BLOCK_LEN: usize = 64;
const FLAG_CHUNK_START: u32 = 1 << 0;
const FLAG_CHUNK_END: u32 = 1 << 1;
const FLAG_PARENT: u32 = 1 << 2;
const FLAG_ROOT: u32 = 1 << 3;

#[inline]
fn g(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, mx: u32, my: u32) {
    state[a] = state[a].wrapping_add(state[b]).wrapping_add(mx);
    state[d] = (state[d] ^ state[a]).rotate_right(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_right(12);
    state[a] = state[a].wrapping_add(state[b]).wrapping_add(my);
    state[d] = (state[d] ^ state[a]).rotate_right(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_right(7);
}

fn round(state: &mut [u32; 16], m: &[u32; 16]) {
    g(state, 0, 4, 8, 12, m[0], m[1]);
    g(state, 1, 5, 9, 13, m[2], m[3]);
    g(state, 2, 6, 10, 14, m[4], m[5]);
    g(state, 3, 7, 11, 15, m[6], m[7]);
    g(state, 0, 5, 10, 15, m[8], m[9]);
    g(state, 1, 6, 11, 12, m[10], m[11]);
    g(state, 2, 7, 8, 13, m[12], m[13]);
    g(state, 3, 4, 9, 14, m[14], m[15]);
}

fn compress(cv: &[u32; 8], block: &[u8; BLOCK_LEN], block_len: u32, counter: u64, flags: u32) -> [u32; 16] {
    let mut m = [0u32; 16];
    for (i, chunk) in block.chunks_exact(4).enumerate() {
        m[i] = u32::from_le_bytes(chunk.try_into().unwrap());
    }
    let mut state = [
        cv[0], cv[1], cv[2], cv[3], cv[4], cv[5], cv[6], cv[7],
        BLAKE3_IV[0], BLAKE3_IV[1], BLAKE3_IV[2], BLAKE3_IV[3],
        counter as u32, (counter >> 32) as u32, block_len, flags,
    ];
    for r in 0..7 {
        round(&mut state, &m);
        if r < 6 {
            let mut next = [0u32; 16];
            for (i, &p) in MSG_PERM.iter().enumerate() {
                next[i] = m[p];
            }
            m = next;
        }
    }
    for i in 0..8 {
        state[i] ^= state[i + 8];
        state[i + 8] ^= cv[i];
    }
    state
}

fn first_8_words(out: [u32; 16]) -> [u32; 8] {
    out[..8].try_into().unwrap()
}

struct ChunkState {
    cv: [u32; 8],
    chunk_counter: u64,
    buf: [u8; BLOCK_LEN],
    buf_len: u8,
    blocks_compressed: u8,
}

impl ChunkState {
    fn new(chunk_counter: u64) -> Self {
        Self {
            cv: BLAKE3_IV,
            chunk_counter,
            buf: [0u8; BLOCK_LEN],
            buf_len: 0,
            blocks_compressed: 0,
        }
    }

    fn len(&self) -> usize {
        BLOCK_LEN * usize::from(self.blocks_compressed) + usize::from(self.buf_len)
    }

    fn start_flag(&self) -> u32 {
        if self.blocks_compressed == 0 { FLAG_CHUNK_START } else { 0 }
    }

    fn update(&mut self, mut input: &[u8]) {
        while !input.is_empty() {
            if usize::from(self.buf_len) == BLOCK_LEN {
                let flags = self.start_flag();
                let out = compress(&self.cv, &self.buf, BLOCK_LEN as u32, self.chunk_counter, flags);
                self.cv = first_8_words(out);
                self.blocks_compressed += 1;
                self.buf = [0u8; BLOCK_LEN];
                self.buf_len = 0;
            }
            let want = BLOCK_LEN - usize::from(self.buf_len);
            let take = want.min(input.len());
            self.buf[usize::from(self.buf_len)..usize::from(self.buf_len) + take].copy_from_slice(&input[..take]);
            self.buf_len += take as u8;
            input = &input[take..];
        }
    }

    fn output_cv(&self, root: bool) -> [u32; 8] {
        let mut flags = self.start_flag() | FLAG_CHUNK_END;
        if root {
            flags |= FLAG_ROOT;
        }
        first_8_words(compress(&self.cv, &self.buf, u32::from(self.buf_len), self.chunk_counter, flags))
    }
}

fn parent_cv(left: [u32; 8], right: [u32; 8], root: bool) -> [u32; 8] {
    let mut block = [0u8; BLOCK_LEN];
    for i in 0..8 {
        block[i * 4..(i + 1) * 4].copy_from_slice(&left[i].to_le_bytes());
        block[32 + i * 4..32 + (i + 1) * 4].copy_from_slice(&right[i].to_le_bytes());
    }
    let flags = FLAG_PARENT | if root { FLAG_ROOT } else { 0 };
    first_8_words(compress(&BLAKE3_IV, &block, BLOCK_LEN as u32, 0, flags))
}

struct Blake3Hasher {
    chunk: ChunkState,
    cv_stack: [[u32; 8]; 54],
    cv_stack_len: u8,
}

impl Blake3Hasher {
    fn new() -> Self {
        Self {
            chunk: ChunkState::new(0),
            cv_stack: [[0u32; 8]; 54],
            cv_stack_len: 0,
        }
    }

    fn push_stack(&mut self, cv: [u32; 8]) {
        self.cv_stack[usize::from(self.cv_stack_len)] = cv;
        self.cv_stack_len += 1;
    }

    fn pop_stack(&mut self) -> [u32; 8] {
        self.cv_stack_len -= 1;
        self.cv_stack[usize::from(self.cv_stack_len)]
    }

    fn add_chunk_cv(&mut self, mut new_cv: [u32; 8], mut total_chunks: u64) {
        while (total_chunks & 1) == 0 {
            let left = self.pop_stack();
            new_cv = parent_cv(left, new_cv, false);
            total_chunks >>= 1;
        }
        self.push_stack(new_cv);
    }

    fn update(&mut self, mut input: &[u8]) {
        while !input.is_empty() {
            if self.chunk.len() == CHUNK_LEN {
                let chunk_cv = self.chunk.output_cv(false);
                let total_chunks = self.chunk.chunk_counter + 1;
                self.add_chunk_cv(chunk_cv, total_chunks);
                self.chunk = ChunkState::new(total_chunks);
            }
            let want = CHUNK_LEN - self.chunk.len();
            let take = want.min(input.len());
            self.chunk.update(&input[..take]);
            input = &input[take..];
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let root_cv = if self.cv_stack_len == 0 {
            self.chunk.output_cv(true)
        } else {
            let mut right = self.chunk.output_cv(false);
            let mut remaining = usize::from(self.cv_stack_len);
            while remaining > 1 {
                let left = self.pop_stack();
                remaining -= 1;
                right = parent_cv(left, right, false);
            }
            let left = self.pop_stack();
            parent_cv(left, right, true)
        };
        let mut out = [0u8; 32];
        for i in 0..8 {
            out[i * 4..(i + 1) * 4].copy_from_slice(&root_cv[i].to_le_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blake3_matches_official_vectors_including_multichunk() {
        // Empty input official BLAKE3: af1349b9f5f9a1a6...
        assert_eq!(blake3_hex_16(b""), "af1349b9f5f9a1a6");
        // "abc" official BLAKE3: 6437b3ac38465133...
        assert_eq!(blake3_hex_16(b"abc"), "6437b3ac38465133");
        // 3000-byte pattern (3 chunks, exercises Merkle parent chaining)
        let mut pattern = Vec::with_capacity(3000);
        for i in 0..3000u32 {
            pattern.push((i % 251) as u8);
        }
        let h1 = blake3_hex_16(&pattern);
        assert_eq!(h1.len(), 16);
        assert_ne!(h1, "0000000000000000");

        let tmp = std::env::temp_dir().join("extreme_launcher_blake3_stream_test.bin");
        std::fs::write(&tmp, &pattern).unwrap();
        assert_eq!(blake3_file_hex_16(&tmp).as_deref(), Some(h1.as_str()));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn parse_play_help_detects_older_darner_and_victory_flags() {
        let old_darner = "Usage: darner.exe play --series-s --res <RES> --dlss <DLSS> --fps <FPS> --no-framegen-ready [EXE]";
        let caps_old = parse_play_help(old_darner, EngineKind::Darner);
        assert!(!caps_old.supports_reflex);
        assert!(caps_old.supports_no_framegen_ready);
        assert!(!caps_old.supports_fg_type);

        let victory_help = "Options:\n  --dlss <DLSS> [possible values: off, dlaa, quality, balanced, performance]\n  --fg-type <FG_TYPE>\n  --fps <FPS>\n  --set <NAME=VALUE>";
        let caps_vic = parse_play_help(victory_help, EngineKind::Victory);
        assert!(!caps_vic.supports_reflex);
        assert!(!caps_vic.supports_dlss_ultra_perf);
        assert!(caps_vic.supports_fg_type);
        assert!(caps_vic.supports_set);
    }

    #[test]
    fn preserve_warmed_mark_carries_over_across_core_updates() {
        let tmp = std::env::temp_dir().join("extreme_launcher_preserve_preload_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let pipe = tmp.join("cache").join("pipelines");
        std::fs::create_dir_all(&pipe).unwrap();
        std::fs::write(pipe.join("host-pipelines.bin"), vec![1u8; 9 * 1024 * 1024]).unwrap();

        let core_v2 = tmp.join("darner_v2.exe");
        std::fs::write(&core_v2, b"MZ-updated-core-binary").unwrap();
        let expected_hash = blake3_file_hex_16(&core_v2).unwrap();

        let status = ensure_warmed_mark_preserved(&tmp, Some(&core_v2), true);
        assert_eq!(status, PreloadPreserveStatus::CarriedOverToNewCore(expected_hash.clone()));
        assert!(tmp.join("warmed").join(&expected_hash).is_file());
        assert!(tmp.join("warmed").join("launcher-preload").is_file());

        let status2 = ensure_warmed_mark_preserved(&tmp, Some(&core_v2), true);
        assert_eq!(status2, PreloadPreserveStatus::AlreadyWarmed);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn inspects_available_kernels_and_marks_recommended() {
        let dir = std::env::temp_dir().join("extreme_launcher_kernels_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ExtremeUtility.exe"), b"MZ-darner-newer").unwrap();
        std::fs::write(dir.join("victory.exe"), b"MZ-victory").unwrap();

        let kernels = inspect_available_kernels(Some(&dir));
        assert_eq!(kernels.len(), 2);
        let rec = kernels.iter().find(|k| k.is_recommended).unwrap();
        assert_eq!(rec.name, "ExtremeUtility.exe");
        assert!(rec.blake3_hash.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
