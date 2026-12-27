use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use fontdb::{Database, Style, Weight};

const PREFERRED: &[&str] = &[
    "Microsoft YaHei",
    "PingFang SC",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Source Han Sans SC",
    "WenQuanYi Micro Hei",
    "SimSun",
    "SimHei",
    "Songti SC",
];

pub(super) fn setup(ctx: &Context) {
    if let Some(data) = system_font() {
        ctx.set_fonts(definitions(data));
    }
}

fn system_font() -> Option<FontData> {
    let sample = "简体中文播放设置";
    #[cfg(windows)]
    if let Some(data) = registered_font(sample) {
        return Some(data);
    }

    let mut db = Database::new();
    db.load_system_fonts();
    select_font(&db, sample)
}

// Resolve the preferred family before scanning every installed font on Windows.
#[cfg(windows)]
fn registered_font(sample: &str) -> Option<FontData> {
    let key = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts")
        .ok()?;
    let (_, value) = key.values().ok()?.find(|(name, _)| {
        name.trim_end_matches(" (TrueType)")
            .split(" & ")
            .any(|family| family == PREFERRED[0])
    })?;
    let directory = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("Fonts");
    let mut db = Database::new();
    db.load_font_file(directory.join(String::try_from(value).ok()?))
        .ok()?;
    select_font(&db, sample)
}

fn select_font(db: &Database, sample: &str) -> Option<FontData> {
    // Try familiar UI families first, then other installed faces with the required glyphs.
    let mut faces: Vec<_> = db.faces().collect();
    faces.sort_by_cached_key(|face| {
        let rank = PREFERRED
            .iter()
            .position(|name| face.families.iter().any(|(family, _)| family == name))
            .unwrap_or(PREFERRED.len());
        (
            rank,
            face.style != Style::Normal,
            face.weight.0.abs_diff(Weight::NORMAL.0),
        )
    });

    faces.into_iter().find_map(|face| {
        db.with_face_data(face.id, |bytes, index| {
            let font = ttf_parser::Face::parse(bytes, index).ok()?;
            if !sample.chars().all(|c| font.glyph_index(c).is_some()) {
                return None;
            }
            // A TTC can contain regional variants at different indices.
            let mut data = FontData::from_owned(bytes.to_vec());
            data.index = index;
            Some(data)
        })?
    })
}

fn definitions(data: FontData) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let name = "cjk_font".to_owned();
    fonts.font_data.insert(name.clone(), data.into());
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, name.clone());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push(name);
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_missing_glyphs_and_accepts_unlisted_families() {
        let mut db = Database::new();
        assert!(select_font(&db, "中文").is_none());
        let fonts = FontDefinitions::default();
        let mono = &fonts.families[&FontFamily::Monospace][0];
        db.load_font_data(fonts.font_data[mono].font.to_vec());
        assert!(select_font(&db, "中文").is_none());
        assert!(select_font(&db, "Playback").is_some());
    }

    #[test]
    fn prefers_wenquanyi_and_preserves_monospace_priority() {
        let defaults = FontDefinitions::default();
        let mono = &defaults.families[&FontFamily::Monospace];
        let prop = &defaults.families[&FontFamily::Proportional];
        let mut db = Database::new();
        db.load_font_data(defaults.font_data[&mono[0]].font.to_vec());
        db.load_font_data(defaults.font_data[&prop[0]].font.to_vec());
        let mut preferred = db.faces().last().unwrap().clone();
        preferred.families[0].0 = "WenQuanYi Micro Hei".into();
        db.push_face_info(preferred);

        let data = select_font(&db, "Playback").unwrap();
        assert!(data.font == defaults.font_data[&prop[0]].font);
        let fonts = definitions(data);
        assert_eq!(fonts.font_data.len(), defaults.font_data.len() + 1);
        assert_eq!(fonts.families[&FontFamily::Proportional][0], "cjk_font");
        let updated = &fonts.families[&FontFamily::Monospace];
        assert!(updated.starts_with(mono));
        assert_eq!(updated.last().unwrap(), "cjk_font");
    }
}
