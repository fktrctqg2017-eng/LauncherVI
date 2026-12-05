use std::path::Path;

#[derive(Clone, Debug)]
pub struct GameXmlSettings {
    pub raw: String,
    pub loaded: bool,
    pub desired_fps: u32,
    pub frame_rate_limit: u32,
    pub vsync: u32,
    pub triple_buffered: bool,
    pub ui_width: u32,
    pub ui_height: u32,
    pub lod_scale: f32,
    pub grass_lod: f32,
    pub small_cull_threshold: f32,
    pub ssro_sample_count: u32,
    pub deco_res_shift: u32,
    pub max_tex_upgrades: u32,
    pub water_res_x: u32,
    pub water_res_y: u32,
    pub water_ssr: bool,
    pub motion_blur: bool,
    pub shadow_long_shadows: bool,
    pub shadow_particle_shadows: bool,
    pub tree_tessellation: bool,
    pub sharpen_enabled: bool,
    pub sharpen_intensity: f32,
}

impl Default for GameXmlSettings {
    fn default() -> Self {
        Self {
            raw: String::new(),
            loaded: false,
            desired_fps: 60,
            frame_rate_limit: 120,
            vsync: 0,
            triple_buffered: false,
            ui_width: 1920,
            ui_height: 1080,
            lod_scale: 0.85,
            grass_lod: 0.70,
            small_cull_threshold: 1.50,
            ssro_sample_count: 1,
            deco_res_shift: 2,
            max_tex_upgrades: 3,
            water_res_x: 512,
            water_res_y: 256,
            water_ssr: true,
            motion_blur: false,
            shadow_long_shadows: false,
            shadow_particle_shadows: false,
            tree_tessellation: false,
            sharpen_enabled: true,
            sharpen_intensity: 1.0,
        }
    }
}

impl GameXmlSettings {
    pub fn load_from_paths(primary: &Path, secondary: &Path) -> Self {
        for p in [primary, secondary] {
            if let Ok(raw) = std::fs::read_to_string(p)
                && raw.contains("rage__fwSystemSettingsCollection")
            {
                let mut s = Self::default();
                s.parse(&raw);
                return s;
            }
        }
        Self::default()
    }

    pub fn parse(&mut self, raw: &str) {
        self.raw = raw.to_owned();
        self.loaded = true;
        if let Some(v) = extract_tag_value(raw, "desiredFPS").and_then(|s| s.parse().ok()) { self.desired_fps = v; }
        if let Some(v) = extract_tag_value(raw, "frameRateLimit").and_then(|s| s.parse().ok()) { self.frame_rate_limit = v; }
        if let Some(v) = extract_tag_value(raw, "vSync").and_then(|s| s.parse().ok()) { self.vsync = v; }
        if let Some(v) = extract_tag_value(raw, "tripleBuffered") { self.triple_buffered = v == "true"; }
        if let Some(v) = extract_ui_dim(raw, "width").and_then(|s| s.parse().ok()) { self.ui_width = v; }
        if let Some(v) = extract_ui_dim(raw, "height").and_then(|s| s.parse().ok()) { self.ui_height = v; }
        if let Some(v) = extract_tag_value(raw, "lodScale").and_then(|s| s.parse().ok()) { self.lod_scale = v; }
        if let Some(v) = extract_tag_value(raw, "grassLod").and_then(|s| s.parse().ok()) { self.grass_lod = v; }
        if let Some(v) = extract_tag_value(raw, "smallCullThreshold").and_then(|s| s.parse().ok()) { self.small_cull_threshold = v; }
        if let Some(v) = extract_tag_value(raw, "ssroSampleCount").and_then(|s| s.parse().ok()) { self.ssro_sample_count = v; }
        if let Some(v) = extract_tag_value(raw, "decorationResolutionShift").and_then(|s| s.parse().ok()) { self.deco_res_shift = v; }
        if let Some(v) = extract_tag_value(raw, "maxTexUpgradesPerFrame").and_then(|s| s.parse().ok()) { self.max_tex_upgrades = v; }
        if let Some(v) = extract_tag_value(raw, "waterReflectionResX").and_then(|s| s.parse().ok()) { self.water_res_x = v; }
        if let Some(v) = extract_tag_value(raw, "waterReflectionResY").and_then(|s| s.parse().ok()) { self.water_res_y = v; }
        if let Some(v) = extract_tag_value(raw, "waterReflectionSSR") { self.water_ssr = v == "true"; }
        if let Some(v) = extract_tag_value(raw, "motionBlur") { self.motion_blur = v == "true"; }
        if let Some(v) = extract_tag_value(raw, "shadowLongShadows") { self.shadow_long_shadows = v == "true"; }
        if let Some(v) = extract_tag_value(raw, "shadowParticleShadows") { self.shadow_particle_shadows = v == "true"; }
        if let Some(v) = extract_tag_value(raw, "treeTessellationEnabled") { self.tree_tessellation = v == "true"; }
        if let Some(v) = extract_tag_value(raw, "sharpenEnabled") { self.sharpen_enabled = v == "true"; }
        if let Some(v) = extract_tag_value(raw, "sharpenIntensity").and_then(|s| s.parse().ok()) { self.sharpen_intensity = v; }
    }

    pub fn apply_preset(&mut self, name: &str) {
        self.desired_fps = 60;
        self.vsync = 0;
        self.triple_buffered = false;
        self.ui_width = 1920;
        self.ui_height = 1080;
        self.motion_blur = false;
        self.shadow_long_shadows = false;
        self.shadow_particle_shadows = false;
        self.tree_tessellation = false;
        match name {
            "Low" => {
                self.frame_rate_limit = 240;
                self.lod_scale = 0.70;
                self.grass_lod = 0.45;
                self.small_cull_threshold = 2.20;
                self.ssro_sample_count = 1;
                self.deco_res_shift = 2;
                self.max_tex_upgrades = 2;
                self.water_res_x = 256;
                self.water_res_y = 128;
                self.water_ssr = false;
            }
            "MaxFPS" => {
                self.frame_rate_limit = 240;
                self.lod_scale = 0.78;
                self.grass_lod = 0.55;
                self.small_cull_threshold = 1.80;
                self.ssro_sample_count = 1;
                self.deco_res_shift = 2;
                self.max_tex_upgrades = 3;
                self.water_res_x = 256;
                self.water_res_y = 128;
                self.water_ssr = false;
            }
            "High" => {
                self.frame_rate_limit = 120;
                self.lod_scale = 0.95;
                self.grass_lod = 0.85;
                self.small_cull_threshold = 1.20;
                self.ssro_sample_count = 2;
                self.deco_res_shift = 1;
                self.max_tex_upgrades = 4;
                self.water_res_x = 512;
                self.water_res_y = 256;
                self.water_ssr = true;
            }
            "Ultra" => {
                self.frame_rate_limit = 120;
                self.lod_scale = 1.00;
                self.grass_lod = 1.00;
                self.small_cull_threshold = 1.00;
                self.ssro_sample_count = 2;
                self.deco_res_shift = 1;
                self.max_tex_upgrades = 5;
                self.water_res_x = 512;
                self.water_res_y = 256;
                self.water_ssr = true;
            }
            _ => {
                // Auto / Medium
                self.frame_rate_limit = 120;
                self.lod_scale = 0.85;
                self.grass_lod = 0.70;
                self.small_cull_threshold = 1.50;
                self.ssro_sample_count = 1;
                self.deco_res_shift = 2;
                self.max_tex_upgrades = 3;
                self.water_res_x = 512;
                self.water_res_y = 256;
                self.water_ssr = true;
            }
        }
    }

    pub fn render_updated(&self) -> String {
        let mut text = self.raw.clone();
        let b = |v: bool| if v { "true".to_owned() } else { "false".to_owned() };
        text = set_tag_value(&text, "desiredFPS", &self.desired_fps.to_string());
        text = set_tag_value(&text, "frameRateLimit", &self.frame_rate_limit.to_string());
        text = set_tag_value(&text, "vSync", &self.vsync.to_string());
        text = set_tag_value(&text, "tripleBuffered", &b(self.triple_buffered));
        text = set_ui_dim(&text, "width", &self.ui_width.to_string());
        text = set_ui_dim(&text, "height", &self.ui_height.to_string());
        text = set_tag_value(&text, "lodScale", &format!("{:.6}", self.lod_scale));
        text = set_tag_value(&text, "grassLod", &format!("{:.6}", self.grass_lod));
        text = set_tag_value(&text, "smallCullThreshold", &format!("{:.6}", self.small_cull_threshold));
        text = set_tag_value(&text, "ssroSampleCount", &self.ssro_sample_count.to_string());
        text = set_tag_value(&text, "decorationResolutionShift", &self.deco_res_shift.to_string());
        text = set_tag_value(&text, "maxTexUpgradesPerFrame", &self.max_tex_upgrades.to_string());
        text = set_tag_value(&text, "waterReflectionResX", &self.water_res_x.to_string());
        text = set_tag_value(&text, "waterReflectionResY", &self.water_res_y.to_string());
        text = set_tag_value(&text, "waterReflectionSSR", &b(self.water_ssr));
        text = set_tag_value(&text, "motionBlur", &b(self.motion_blur));
        text = set_tag_value(&text, "shadowLongShadows", &b(self.shadow_long_shadows));
        text = set_tag_value(&text, "shadowParticleShadows", &b(self.shadow_particle_shadows));
        text = set_tag_value(&text, "treeTessellationEnabled", &b(self.tree_tessellation));
        text = set_tag_value(&text, "sharpenEnabled", &b(self.sharpen_enabled));
        text = set_tag_value(&text, "sharpenIntensity", &format!("{:.6}", self.sharpen_intensity));
        text
    }

    pub fn save_to_paths(&mut self, primary: &Path, secondary: &Path) -> Result<usize, String> {
        if !self.loaded || self.raw.is_empty() {
            return Ok(0);
        }
        let updated = self.render_updated();
        self.raw = updated.clone();
        let mut count = 0usize;
        for path in [primary, secondary] {
            if path.is_file() {
                let bak = path.with_extension("xml.launcher.bak");
                if !bak.exists() {
                    let _ = std::fs::copy(path, &bak);
                }
                std::fs::write(path, &updated).map_err(|e| format!("write {}: {e}", path.display()))?;
                count += 1;
            }
        }
        Ok(count)
    }
}

fn extract_tag_value(xml: &str, tag: &str) -> Option<String> {
    let needle = format!("<{tag} ");
    let start = xml.find(&needle)?;
    let slice = &xml[start..];
    let end = slice.find('>')?;
    let elem = &slice[..end];
    let q1 = elem.find("value=\"")? + 7;
    let q2 = elem[q1..].find('"')?;
    Some(elem[q1..q1 + q2].to_owned())
}

fn set_tag_value(xml: &str, tag: &str, new_val: &str) -> String {
    let needle = format!("<{tag} ");
    let Some(start) = xml.find(&needle) else { return xml.to_owned() };
    let slice = &xml[start..];
    let Some(end) = slice.find('>') else { return xml.to_owned() };
    let elem = &slice[..end];
    let Some(v_rel) = elem.find("value=\"") else { return xml.to_owned() };
    let q1 = start + v_rel + 7;
    let Some(q2_rel) = xml[q1..].find('"') else { return xml.to_owned() };
    let mut out = String::with_capacity(xml.len() + 16);
    out.push_str(&xml[..q1]);
    out.push_str(new_val);
    out.push_str(&xml[q1 + q2_rel..]);
    out
}

fn extract_ui_dim(xml: &str, dim: &str) -> Option<String> {
    let block_start = xml.find("<uiResolution>")?;
    let block_end = xml[block_start..].find("</uiResolution>")?;
    extract_tag_value(&xml[block_start..block_start + block_end], dim)
}

fn set_ui_dim(xml: &str, dim: &str, new_val: &str) -> String {
    let Some(block_start) = xml.find("<uiResolution>") else { return xml.to_owned() };
    let Some(block_rel_end) = xml[block_start..].find("</uiResolution>") else { return xml.to_owned() };
    let block = &xml[block_start..block_start + block_rel_end];
    let updated_block = set_tag_value(block, dim, new_val);
    let mut out = String::with_capacity(xml.len() + 8);
    out.push_str(&xml[..block_start]);
    out.push_str(&updated_block);
    out.push_str(&xml[block_start + block_rel_end..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_updates_xml_without_corrupting_ui_resolution() {
        let sample = r#"<rage__fwSystemSettingsCollection>
  <graphics><desiredFPS value="30" /></graphics>
  <advancedGraphics><lodScale value="1.000000" /><waterReflectionSSR value="true" /></advancedGraphics>
  <video><uiResolution><width value="3840" /><height value="2160" /></uiResolution><vSync value="2" /></video>
</rage__fwSystemSettingsCollection>"#;
        let mut s = GameXmlSettings::default();
        s.parse(sample);
        assert_eq!(s.desired_fps, 30);
        assert_eq!(s.ui_width, 3840);
        s.apply_preset("MaxFPS");
        let rendered = s.render_updated();
        assert!(rendered.contains(r#"<desiredFPS value="60" />"#));
        assert!(rendered.contains(r#"<width value="1920" />"#));
        assert!(rendered.contains(r#"<waterReflectionSSR value="false" />"#));
    }
}
