use super::*;

/// The `Font:` entries of a resource file's text (`Font: DefaultFont Tahoma,Plain,10`), in file order.
fn cfg_fonts(text: &str) -> Vec<(String, LobbyFont)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("Font:") else { continue };
        let rest = rest.trim();
        let (name, spec) = rest.split_once(char::is_whitespace).expect("a name and a spec");
        let mut parts = spec.trim().rsplitn(3, ',');
        let points: i32 = parts.next().unwrap().trim().parse().unwrap();
        let style = parts.next().unwrap().trim();
        let face = match parts.next().unwrap().trim() {
            "Tahoma" => LobbyFace::Tahoma,
            "Malgun Gothic" => LobbyFace::MalgunGothic,
            "Microsoft YaHei" => LobbyFace::MicrosoftYaHei,
            other => panic!("unknown lobby face {other}"),
        };
        out.push((name.to_owned(), LobbyFont { face, bold: style == "Bold", points }));
    }
    out
}

#[test]
fn lobby_fonts_match_the_resource_files() {
    // the table is the translations' `_LobbyResource.cfg` `Font:` entries, taken out once; this keeps it equal
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/Empire Earth/Language/WONLobby");
    let names = ["DefaultFont", "BoldFont", "TitleFont", "MediumFont", "LargeFont", "HugeFont"];
    let mut seen = 0;
    for entry in std::fs::read_dir(&root).expect("the lobby translations") {
        let dir = entry.unwrap().path();
        let Ok(bytes) = std::fs::read(dir.join("_LobbyResource.cfg")) else { continue };
        let language = dir.file_name().unwrap().to_str().unwrap().to_owned();
        let text = ee_won_lobby::lobbystrings::decode(&bytes);
        let fonts = cfg_fonts(&text);
        assert_eq!(fonts.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), names, "{language}");
        let table = LOBBY_FONTS.iter().find(|f| f.language == language).unwrap_or_else(|| panic!("{language}"));
        for (i, ((name, font), table_font)) in fonts.iter().zip(table.all()).enumerate() {
            assert_eq!(table_font, *font, "{language} {name} ({i})");
        }
        seen += 1;
    }
    assert_eq!(seen, LOBBY_FONTS.len());
}

#[test]
fn point_sizes_become_the_platform_fonts_pixels() {
    let en = LobbyFonts::for_language("en");
    // 10 pt at 96 dpi: 13 px; 11 pt: 15 px; 16 pt: 21 px (MulDiv rounds)
    assert_eq!(en.get(LobbyFontId::Default).px(1.0), 13);
    assert_eq!(en.get(LobbyFontId::Medium).px(1.0), 15);
    assert_eq!(en.all()[4].px(1.0), 21);
    // scaled with the surface: floor(13 * 1.25 + 0.5)
    assert_eq!(en.get(LobbyFontId::Default).px(1.25), 16);
    assert!(en.get(LobbyFontId::Bold).bold && !en.get(LobbyFontId::Default).bold);
}

#[test]
fn languages_map_to_their_lobby_translation() {
    assert_eq!(language_of(0x0409), "en");
    assert_eq!(language_of(0x0407), "de");
    assert_eq!(language_of(0x0412), "ko");
    assert_eq!(language_of(0x0416), "pt-BR");
    assert_eq!(language_of(0x0404), "zh-TW");
    assert_eq!(language_of(0x0804), "zh-CN");
    assert_eq!(LobbyFonts::for_language("zh-CN").language, "zh-TW");
    assert_eq!(LobbyFonts::for_language("xx").language, "en");
    assert_eq!(LobbyFonts::for_language("fr").get(LobbyFontId::Medium).points, 9);
    assert_eq!(LobbyFonts::for_language("ko").get(LobbyFontId::Default).face, LobbyFace::MalgunGothic);
}

#[test]
fn lobby_text_is_mono_where_the_lobby_draws_1_to_1() {
    crate::iced_ui::theme::load_test_fonts();
    let mut cache = FontCache::default();
    let default = LobbyFonts::for_language("en").get(LobbyFontId::Default);
    // 1024 x 768 at render scale 1: the lobby's logical font, without smoothing
    let t = lobby_text(&cache, default, 1.0, "Join Game", Color::WHITE).expect("the faces");
    assert!(t.mono_bitmap().is_some());
    // a scaled window or a scaled frame: the lobby smooths its font (EeWonPlatFont::for_scale)
    assert!(lobby_text(&cache, default, 1.25, "Join Game", Color::WHITE).expect("the faces").mono_bitmap().is_none());
    cache.set_render_scale(2.0);
    assert!(lobby_text(&cache, default, 1.0, "Join Game", Color::WHITE).expect("the faces").mono_bitmap().is_none());
    // the label's size: its whole-pixel width and the font's line height (Tahoma 10 pt: 13 px)
    cache.set_render_scale(1.0);
    let (_, size) = lobby_label(&cache, default, 1.0, "Join Game", Color::WHITE).expect("the faces");
    let font = cache.get(Face::Sans, 13, false).expect("the faces");
    assert_eq!(size, Size::new(font.measure("Join Game") as f32, font.line_height() as f32));
}

#[test]
fn a_lobby_paragraph_wraps_its_lines_one_line_height_apart_and_centres_them() {
    crate::iced_ui::theme::load_test_fonts();
    let cache = FontCache::default();
    let default = LobbyFonts::for_language("en").get(LobbyFontId::Default);
    let font = cache.get(Face::Sans, default.px(1.0), false).expect("the faces");
    let text = "Welcome to the lobby. If you want to play on the LAN, hit the button.\nSecond paragraph";
    let p = lobby_paragraph(&cache, default, 1.0, text, Color::WHITE, 150.0, true).expect("the faces");
    assert!(p.mono_bitmap().is_some(), "mono where the lobby draws 1:1");
    let lines = p.lines();
    let mut want: Vec<String> =
        font.wrap(text.split('\n').next().unwrap(), 150.0).iter().map(|l| l.trim_end().to_owned()).collect();
    want.push("Second paragraph".to_owned());
    assert!(want.len() > 2, "{want:?}");
    assert_eq!(lines, want);
    let mut baselines: Vec<f32> = p.glyphs().iter().map(|g| g.baseline).collect();
    baselines.dedup();
    let lh = font.line_height() as f32;
    assert!(baselines.windows(2).all(|w| w[1] - w[0] == lh), "{baselines:?}");
    // centred: the last line's first glyph half its slack in
    let last = p.glyphs().iter().find(|g| g.baseline == *baselines.last().unwrap()).unwrap();
    assert_eq!(last.x, ((150.0 - font.measure("Second paragraph") as f32) / 2.0).floor());
    // left: from 0; a sized label is its own size
    let left = lobby_paragraph(&cache, default, 1.0, "Second paragraph", Color::WHITE, 150.0, false).unwrap();
    assert_eq!(left.glyphs()[0].x, 0.0);
    assert!(lobby_sized_label(&cache, default, 1.0, "Login", Color::WHITE).is_some());
}
