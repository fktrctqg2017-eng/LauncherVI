use crate::detect::{DetectedInstallation, EngineKind};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct FileDigestEntry {
    pub role: &'static str,
    pub path: Option<PathBuf>,
    pub exists: bool,
    pub size_bytes: u64,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct IntegrityReport {
    pub launcher_sha256: Option<String>,
    pub launcher_bytes: u64,
    pub entries: Vec<FileDigestEntry>,
    pub rpf_present: usize,
    pub rpf_total: usize,
    pub has_d3d12: bool,
    pub has_shader_replace: bool,
}

impl IntegrityReport {
    pub fn core_ready(&self) -> bool {
        let has_engine = self.entries.iter().any(|e| e.role == "Ядро запуска" && e.exists);
        let has_title = self.entries.iter().any(|e| e.role == "Исполняемый файл игры" && e.exists);
        has_engine && has_title && self.rpf_present == self.rpf_total
    }

    pub fn format_passport(&self, version: &str) -> String {
        let mut out = format!("=== Extreme Launcher v{version} · SHA-256 Паспорт ===\n");
        if let Some(ref h) = self.launcher_sha256 {
            out.push_str(&format!(
                "LauncherGTAVI.exe ({:.2} МБ): {h}\n",
                self.launcher_bytes as f64 / (1024.0 * 1024.0)
            ));
        }
        for e in &self.entries {
            let fname = e
                .path
                .as_deref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .map(|n| format!(" ({n})"))
                .unwrap_or_default();
            let status = if !e.exists {
                "ОТСУТСТВУЕТ".to_owned()
            } else if let Some(ref hash) = e.sha256 {
                format!("{hash} ({:.2} МБ)", e.size_bytes as f64 / (1024.0 * 1024.0))
            } else {
                format!("OK ({:.2} МБ)", e.size_bytes as f64 / (1024.0 * 1024.0))
            };
            out.push_str(&format!("{}{fname}: {}\n", e.role, status));
        }
        out.push_str(&format!(
            "Игровые RPF-архивы: {}/{} | Папка D3D12: {} | shader-replace: {}\n",
            self.rpf_present,
            self.rpf_total,
            if self.has_d3d12 { "OK" } else { "нет" },
            if self.has_shader_replace { "OK" } else { "нет" }
        ));
        out
    }
}

/// Computes SHA-256 hashes of launcher, active engine core, game binary, and checks required RPF archives.
pub fn verify_installation_integrity(
    install: Option<&DetectedInstallation>,
    engine_kind: &EngineKind,
    compute_large_game_hash: bool,
) -> IntegrityReport {
    let mut report = IntegrityReport::default();

    if let Ok(exe) = std::env::current_exe() {
        report.launcher_bytes = std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);
        report.launcher_sha256 = sha256_file_hex(&exe);
    }

    let engine_path = install.and_then(|i| i.engine_exe(engine_kind)).map(Path::to_path_buf);
    let title_path = install.and_then(|i| i.title_exe.clone());

    let engine_entry = build_entry("Ядро запуска", engine_path, true);
    let title_entry = build_entry("Исполняемый файл игры", title_path, compute_large_game_hash);
    report.entries.push(engine_entry);
    report.entries.push(title_entry);

    let required_rpfs = ["common.rpf", "data.rpf", "levels.rpf", "shaders.rpf", "script.rpf", "audio.rpf"];
    report.rpf_total = required_rpfs.len();
    if let Some(inst) = install {
        for rpf in required_rpfs {
            if inst.game_dir.join(rpf).is_file() {
                report.rpf_present += 1;
            }
        }
        report.has_d3d12 = inst.game_dir.join("D3D12").is_dir();
        report.has_shader_replace = inst.game_dir.join("shader-replace").is_dir();
    }

    report
}

fn build_entry(role: &'static str, path: Option<PathBuf>, compute_hash: bool) -> FileDigestEntry {
    let Some(p) = path else {
        return FileDigestEntry {
            role,
            path: None,
            exists: false,
            size_bytes: 0,
            sha256: None,
        };
    };
    let meta = std::fs::metadata(&p).ok();
    let exists = meta.as_ref().is_some_and(|m| m.is_file());
    let size_bytes = meta.map_or(0, |m| m.len());
    let sha256 = if exists && compute_hash {
        sha256_file_hex(&p)
    } else {
        None
    };
    FileDigestEntry {
        role,
        path: Some(p),
        exists,
        size_bytes,
        sha256,
    }
}

/// Computes lowercase SHA-256 hex digest of a file in streaming 64 KiB chunks.
pub fn sha256_file_hex(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(to_hex(&hasher.finalize()))
}

#[cfg(test)]
pub fn sha256_bytes_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    to_hex(&hasher.finalize())
}

fn to_hex(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

// --- Zero-dependency FIPS 180-4 SHA-256 implementation ---

const K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4, 0xab1c_5ed5,
    0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe, 0x9bdc_06a7, 0xc19b_f174,
    0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f, 0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da,
    0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7, 0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967,
    0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc, 0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85,
    0xa2bf_e8a1, 0xa81a_664b, 0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070,
    0x19a4_c116, 0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7, 0xc671_78f2,
];

struct Sha256 {
    state: [u32; 8],
    bit_len: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a,
                0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19,
            ],
            bit_len: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.bit_len = self.bit_len.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                self.compress_block(&blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let blk: [u8; 64] = data[..64].try_into().unwrap();
            self.compress_block(&blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn compress_block(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..(i + 1) * 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        let add = [a, b, c, d, e, f, g, h];
        for (st, val) in self.state.iter_mut().zip(add) {
            *st = st.wrapping_add(val);
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let len = self.buf_len;
        if len < 56 {
            self.buf[len] = 0x80;
            self.buf[len + 1..56].fill(0);
            self.buf[56..64].copy_from_slice(&self.bit_len.to_be_bytes());
            let blk = self.buf;
            self.compress_block(&blk);
        } else {
            self.buf[len] = 0x80;
            self.buf[len + 1..64].fill(0);
            let blk = self.buf;
            self.compress_block(&blk);
            let mut last = [0u8; 64];
            last[56..64].copy_from_slice(&self.bit_len.to_be_bytes());
            self.compress_block(&last);
        }
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors_and_streaming() {
        assert_eq!(
            sha256_bytes_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let tmp = std::env::temp_dir().join("extreme_launcher_sha256_test.bin");
        let payload = vec![0x5Au8; 70_000];
        std::fs::write(&tmp, &payload).unwrap();
        assert_eq!(sha256_file_hex(&tmp).as_deref(), Some(sha256_bytes_hex(&payload).as_str()));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn verify_installation_integrity_checks_rpf_and_passport() {
        let tmp = std::env::temp_dir().join("extreme_launcher_integrity_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let game = tmp.join("Game");
        std::fs::create_dir_all(game.join("D3D12")).unwrap();
        std::fs::write(game.join("ExtremeUtility.exe"), b"MZtest").unwrap();
        std::fs::write(game.join("game_scarlett_master.exe"), b"MZtitle").unwrap();
        for rpf in ["common.rpf", "data.rpf", "levels.rpf", "shaders.rpf", "script.rpf", "audio.rpf"] {
            std::fs::write(game.join(rpf), b"RPF").unwrap();
        }
        let inst = crate::detect::inspect_installation(&game);
        let rep = verify_installation_integrity(Some(&inst), &EngineKind::Darner, true);
        assert!(rep.core_ready());
        assert!(rep.has_d3d12);
        let txt = rep.format_passport("2.0.0");
        assert!(txt.contains("SHA-256 Паспорт"));
        assert!(txt.contains("6/6"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
