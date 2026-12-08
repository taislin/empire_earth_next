use super::*;
use crate::plat_core::c_text::terminated;
use crate::plat_core::{test_dir, test_globals, test_set_env};

fn parsed(text: &[u8]) -> Node {
    parse(text).unwrap()
}

fn value(root: &mut Node, block: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    root.find_value(block, key).map(|n| n.text.clone())
}

/// A hand-written file: a byte order mark, comments, quotes, CR LF, a document marker, other indents.
const HAND_WRITTEN: &[u8] = b"\xef\xbb\xbf# settings\r\n---\r\nhand:   # a block\r\n    a: 1  # one\r\n\r\n\
          \x20\x20\x20\x20b: 'it''s # here'\r\n    inner:\r\n        c: \"x\\ty\\x41\"\r\n    d: yes\r\n\
          \x20\x20\x20\x20url: http://x#y\r\n    e: ~\r\n    f: 0x10\r\n    g: 007\r\nother: \"plain text: no\"\r\n";

#[test]
fn a_held_file_is_replaced_on_a_later_try() {
    let mut calls = 0;
    assert!(retry_replace(10, || {
        calls += 1;
        calls == 3
    }));
    assert_eq!(calls, 3);
    let mut calls = 0;
    assert!(!retry_replace(2, || {
        calls += 1;
        false
    }));
    assert_eq!(calls, 2);
}

#[test]
fn parses_comments_quotes_crlf_and_other_indents() {
    let mut root = parsed(HAND_WRITTEN);
    assert_eq!(value(&mut root, b"hand", b"a").unwrap(), b"1");
    assert_eq!(value(&mut root, b"hand", b"b").unwrap(), b"it's # here");
    assert_eq!(value(&mut root, b"hand.inner", b"c").unwrap(), b"x\tyA");
    assert_eq!(value(&mut root, b"hand", b"d").unwrap(), b"yes");
    assert_eq!(value(&mut root, b"hand", b"url").unwrap(), b"http://x#y");
    assert_eq!(value(&mut root, b"hand", b"e").unwrap(), b"");
    // numbers keep their text: GetInt reads it
    assert_eq!(value(&mut root, b"hand", b"f").unwrap(), b"0x10");
    assert_eq!(value(&mut root, b"hand", b"g").unwrap(), b"007");
    assert_eq!(value(&mut root, b"", b"other").unwrap(), b"plain text: no");
}

#[test]
fn keys_and_blocks_ignore_ascii_case_and_keep_their_first_spelling() {
    let mut root = parsed(b"Display:\n  Width: 1\ndisplay:\n  HEIGHT: 2\n");
    assert_eq!(value(&mut root, b"DISPLAY", b"width").unwrap(), b"1");
    assert_eq!(value(&mut root, b"display", b"height").unwrap(), b"2");
    assert_eq!(root.children.len(), 1);
    assert_eq!(root.children[0].name, b"Display");
}

#[test]
fn a_value_replaces_a_block_of_the_same_name_and_back() {
    let mut root = parsed(b"a:\n  b: 1\nA: 5\n");
    assert_eq!(value(&mut root, b"", b"a").unwrap(), b"5");
    assert!(root.find_block(b"a", false).is_none());
    let mut root = parsed(b"a: 5\nA:\n  b: 1\n");
    assert_eq!(value(&mut root, b"a", b"b").unwrap(), b"1");
    assert!(value(&mut root, b"", b"a").is_none()); // a block is no value
}

/// What YAML refuses is an error with its line: the file's settings are not used.
#[test]
fn a_file_that_is_not_yaml_is_an_error_with_its_line() {
    let line = |text: &[u8]| parse(text).unwrap_err().line;
    assert_eq!(line(b"a: 1\na: 2\n"), 2); // a duplicate key
    assert_eq!(line(b"a:\n\tb: 1\n"), 2); // a tab indent
    assert_eq!(line(b"ok: 1\nbad: \"no close\n"), 2);
    assert_eq!(line(b"a: 1\nb: x: y\n"), 2);
    assert_eq!(line(b"b: 1\n<<: {a: 1}\n"), 2); // a merge key
    assert_eq!(line(b"- a\n- b\n"), 1); // not a mapping
    assert_eq!(line(b"a: 1\n---\nb: 2\n"), 3); // two documents
    assert_eq!(line(b"a: \xff\n"), 1);
    // a list is no setting
    let mut root = parsed(b"l: [1, 2]\nm:\n  - x\nok: 1\n");
    assert_eq!(value(&mut root, b"", b"ok").unwrap(), b"1");
    assert_eq!(root.children.len(), 1);
}

#[test]
fn nulls_and_booleans() {
    let mut root = parsed(b"a: ~\nb: null\nc:\nd: '~'\ne: no\nf: TRUE\n");
    assert_eq!(value(&mut root, b"", b"a").unwrap(), b"");
    assert_eq!(value(&mut root, b"", b"b").unwrap(), b"");
    assert_eq!(value(&mut root, b"", b"c").unwrap(), b"");
    assert_eq!(value(&mut root, b"", b"d").unwrap(), b"~");
    // YAML 1.2: "no" is a text, so no integer; TRUE is a boolean
    assert_eq!(parse_int(&value(&mut root, b"", b"e").unwrap()), None);
    assert_eq!(parse_int(&value(&mut root, b"", b"f").unwrap()), Some(1));
}

#[test]
fn values_are_written_as_yaml_reads_them_back() {
    let mut root = Node::root();
    let texts: [(&[u8], bool); 16] = [
        (b"Unknown", false),
        (br#"C:\Games "x""#, false),
        (b"", false),
        (b" lead", false),
        (b"trail\t", false),
        (b"-dash", false),
        (b"12", false),
        (b"12", true),
        (b"true", false),
        (b"true", true),
        (b"no", false),
        (b"~", false),
        (b"a: b", false),
        (b"a #b", false),
        (b"ctl\x01\x7f\n", false),
        ("caf\u{e9}".as_bytes(), false),
    ];
    for (k, (text, plain)) in texts.iter().enumerate() {
        root.child_or_new(format!("k{k}").as_bytes()).set_value(text.to_vec(), *plain);
    }
    let file = render(&root);
    let mut again = parse(&file).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&file)));
    for (k, (text, _)) in texts.iter().enumerate() {
        assert_eq!(value(&mut again, b"", format!("k{k}").as_bytes()).unwrap(), *text, "k{k}");
    }
    let text = String::from_utf8(file).unwrap();
    assert!(text.contains("\nk6: '12'\n") || text.contains("\nk6: \"12\"\n"), "{text}");
    assert!(text.contains("\nk7: 12\n"), "{text}");
    assert!(text.contains("\nk9: true\n"), "{text}");
    assert!(text.contains("\nk0: Unknown\n"), "{text}");
}

#[test]
fn strtoll_matches_the_c_runtime() {
    // the C++ used strtoll; check our reading against the one the C runtime has
    for text in [
        &b"0"[..],
        b"12",
        b"-7",
        b"+5",
        b"010",
        b"0x1F",
        b"0X1f",
        b"0x",
        b"0xZ",
        b"08",
        b"09",
        b"-0x10",
        b" 42",
        b"\t\n 42",
        b"",
        b"-",
        b"+",
        b"- 5",
        b"x",
        b"12x",
        b"0x1g",
        b"4294967295",
        b"4294967296",
        b"-2147483648",
        b"-2147483649",
        b"9223372036854775807",
        b"9223372036854775808",
        b"-9223372036854775808",
        b"-9223372036854775809",
        b"99999999999999999999999",
        b"0777",
        b"0x7fffffffffffffff",
        b"0xffffffffffffffff",
    ] {
        let c_text = terminated(text);
        let mut end: *mut c_char = std::ptr::null_mut();
        // SAFETY: a NUL-terminated string; `end` receives a pointer into it.
        let expected = unsafe { libc::strtoll(c_text.as_ptr().cast(), &mut end, 0) };
        let used = (end as usize) - (c_text.as_ptr() as usize);
        // what PlatConfigGetInt keeps: a whole-string conversion and its value (the C runtimes differ on "0x":
        // glibc stops after the 0, the UCRT reports no conversion; neither is a whole-string conversion)
        let whole_c = (used > 0 && used == text.len()).then_some(expected);
        let ours = strtoll_base0(text).filter(|&(_, bytes, _)| bytes == text.len()).map(|(value, _, _)| value);
        assert_eq!(ours, whole_c, "{text:?}");
    }
}

#[test]
fn integers_read_as_the_game_reads_them() {
    assert_eq!(parse_int(b"1024"), Some(1024));
    assert_eq!(parse_int(b"-7"), Some(-7));
    assert_eq!(parse_int(b"0x10"), Some(16));
    assert_eq!(parse_int(b"010"), Some(8));
    assert_eq!(parse_int(b"true"), Some(1));
    assert_eq!(parse_int(b"FALSE"), Some(0));
    assert_eq!(parse_int(b"on"), None); // YAML 1.2: a text
    assert_eq!(parse_int(b"0xffffffff"), Some(-1)); // the bit pattern
    assert_eq!(parse_int(b"4294967295"), Some(-1));
    assert_eq!(parse_int(b"4294967296"), None);
    assert_eq!(parse_int(b"-2147483648"), Some(i32::MIN));
    assert_eq!(parse_int(b"-2147483649"), None);
    assert_eq!(parse_int(b"12 monkeys"), None);
    assert_eq!(parse_int(b""), None);
    assert_eq!(parse_int(b"99999999999999999999"), None);
}

#[test]
fn valid_keys() {
    assert!(valid_key(b"width"));
    assert!(valid_key(b"a:b"));
    assert!(!valid_key(b""));
    assert!(!valid_key(b"a.b"));
    assert!(!valid_key(b" a"));
    assert!(!valid_key(b"a "));
    assert!(!valid_key(b"a\tb"));
    assert!(!valid_key(b"a: b"));
    assert!(!valid_key(b"a:"));
}

fn store_in(dir: &std::path::Path) -> Store {
    Store::load(dir.join("config.yaml").to_str().unwrap().as_bytes().to_vec())
}

/// The sequence of tests/platform/plat_test.cpp TestConfig; the file is serde-saphyr's (modernization A5): as the
/// C++ wrote it but for the `%YAML 1.2` directive and the blank lines between top-level blocks.
#[test]
fn writes_nested_blocks_in_first_written_order() {
    let dir = test_dir("config_write");
    let mut store = store_in(&dir);
    assert!(store.set(b"display.resolution", b"width", b"1024".to_vec(), true));
    assert!(store.set(b"display", b"negative", b"-7".to_vec(), true));
    assert!(store.set(b"player", b"path", b"C:\\Games\\Empire Earth \"AoC\"".to_vec(), false));
    assert!(store.set(b"player", b"blank", b" padded\t".to_vec(), false));
    assert!(store.set(b"player", b"empty", Vec::new(), false));
    assert!(store.set(b"player", b"number", b"12".to_vec(), false));
    assert!(store.set(b"player", b"name", b"Unknown".to_vec(), false));
    assert!(store.set(b"audio", b"music", b"true".to_vec(), true));
    assert!(store.set(b"", b"top", b"3".to_vec(), true));
    let written = std::fs::read(dir.join("config.yaml")).unwrap();
    let header = "# Empire Earth AoC settings. The game rewrites this file whenever a setting changes (comments are not kept).\n";
    let expected = format!(
            "{header}%YAML 1.2\n---\ndisplay:\n  resolution:\n    width: 1024\n  negative: -7\nplayer:\n  path: C:\\Games\\Empire Earth \"AoC\"\n  blank: \" padded\\t\"\n  empty: \"\"\n  number: \"12\"\n  name: Unknown\naudio:\n  music: true\ntop: 3\n"
        );
    assert_eq!(String::from_utf8(written).unwrap(), expected);

    assert!(store.delete(b"display", Some(b"negative")));
    assert!(!store.delete(b"display", Some(b"negative")));
    assert!(store.delete(b"player", None));
    assert!(store.delete(b"audio", Some(b"music"))); // an empty block is not written
    assert!(store.get(b"player", b"blank").is_none());
    let written = std::fs::read(dir.join("config.yaml")).unwrap();
    assert_eq!(
        String::from_utf8(written).unwrap(),
        format!("{header}%YAML 1.2\n---\ndisplay:\n  resolution:\n    width: 1024\ntop: 3\n")
    );
    crate::plat_core::test_remove_dir(dir);
}

#[test]
fn an_unchanged_value_does_not_rewrite() {
    let dir = test_dir("config_unchanged");
    let mut store = store_in(&dir);
    assert!(store.set(b"a", b"k", b"v".to_vec(), false));
    let path = dir.join("config.yaml");
    std::fs::remove_file(&path).unwrap();
    assert!(store.set(b"a", b"k", b"v".to_vec(), false)); // no rewrite: the file stays gone
    assert!(!path.exists());
    assert!(store.set(b"a", b"k", b"w".to_vec(), false));
    assert!(path.exists());
    crate::plat_core::test_remove_dir(dir);
}

/// A new key whose value happens to equal a fresh node's (empty, not plain) must still be written.
#[test]
fn a_new_empty_value_is_written() {
    let dir = test_dir("config_new_empty");
    let mut store = store_in(&dir);
    assert!(store.set(b"a", b"k", Vec::new(), false));
    let written = std::fs::read(dir.join("config.yaml")).unwrap();
    assert!(written.ends_with(b"a:\n  k: \"\"\n"), "{}", String::from_utf8_lossy(&written));
    crate::plat_core::test_remove_dir(dir);
}

#[test]
fn set_rejects_bad_keys_and_bad_block_paths() {
    let dir = test_dir("config_bad");
    let mut store = store_in(&dir);
    assert!(!store.set(b"a..b", b"k", b"v".to_vec(), false));
    assert!(!store.set(b".a", b"k", b"v".to_vec(), false));
    assert!(!store.set(b"a", b"bad.key", b"v".to_vec(), false));
    assert!(!dir.join("config.yaml").exists());
    crate::plat_core::test_remove_dir(dir);
}

#[test]
fn set_replaces_a_block_with_a_value_and_paths_through_values() {
    let dir = test_dir("config_replace");
    let mut store = store_in(&dir);
    assert!(store.set(b"a", b"b", b"1".to_vec(), true));
    assert!(store.set(b"", b"a", b"5".to_vec(), true)); // the block "a" becomes a value
    assert_eq!(store.get(b"", b"a").unwrap(), b"5");
    assert!(store.get(b"a", b"b").is_none());
    assert!(store.set(b"a.c", b"d", b"7".to_vec(), true)); // the value "a" becomes a block again
    assert_eq!(store.get(b"a.c", b"d").unwrap(), b"7");
    crate::plat_core::test_remove_dir(dir);
}

/// A reader holding config.yaml without delete sharing (as a scanner does) delays a set's replace or makes it write in
/// place; it never fails it
/// (won_regkey_test failed its sets under load before the retry).
#[cfg(windows)]
#[test]
fn a_set_waits_for_a_reader_that_holds_the_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = test_dir("config_held");
    let path = dir.join("config.yaml");
    std::fs::write(
        &path, b"a: 1
",
    )
    .unwrap();
    let mut store = store_in(&dir);
    // FILE_SHARE_READ | FILE_SHARE_WRITE, no FILE_SHARE_DELETE: MoveFileEx cannot replace it while it is open
    let held = std::fs::OpenOptions::new().read(true).share_mode(0x1 | 0x2).open(&path).unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800)); // past the replace's retries: in place
        drop(held);
    });
    assert!(store.set(b"", b"b", b"2".to_vec(), true));
    release.join().unwrap();
    let mut again = store_in(&dir);
    assert_eq!(again.get(b"", b"b").unwrap(), b"2");
    assert_eq!(again.get(b"", b"a").unwrap(), b"1");
    crate::plat_core::test_remove_dir(dir);
}

#[test]
fn a_file_round_trips_through_load_and_save() {
    let dir = test_dir("config_roundtrip");
    let path = dir.join("config.yaml");
    std::fs::write(&path, HAND_WRITTEN).unwrap();
    let mut store = store_in(&dir);
    assert!(store.set(b"", b"new", b"1".to_vec(), true));
    let again = store_in(&dir);
    // the same values (a number that is not decimal, 0x10, is written quoted: it reads back as a text)
    fn texts(n: &Node, out: &mut Vec<(Vec<u8>, bool, Vec<u8>)>) {
        for c in &n.children {
            out.push((c.name.clone(), c.block, c.text.clone()));
            texts(c, out);
        }
    }
    let (mut want, mut got) = (Vec::new(), Vec::new());
    let mut root = parse(HAND_WRITTEN).unwrap();
    root.child_or_new(b"new").set_value(b"1".to_vec(), true);
    texts(&root, &mut want);
    texts(&again.root, &mut got);
    assert_eq!(got, want);
    assert!(!again.unreadable);
    crate::plat_core::test_remove_dir(dir);
}

/// Every block and key of the settings (docs/DATA_FORMATS.md 2.1a), hand-written: read, written and read again,
/// the same values.
const EVERY_SETTING: &str = r#"player:
  name: Pat O'Brien
  computer_difficulty: 2
display:
  screen: 0
  window_mode: 1
  resolution:
    width: 1920
    height: 1080
  ui_scale: 0
  render_resolution: 75
  frame_rate_limit: -1
  brightness: 100
graphics:
  texture_resolution: 4
  texture_filtering: 2
  trilinear_filter: true
  mip_levels_to_drop:
    textures: 0
    terrain: 1
  model_detail: 2
  effect_detail: 1
  unit_lighting: true
  animation_smoothing: false
  shadows: true
  clouds: false
  battlefield_ambients: true
  show_blood: false
audio:
  device: ""
  master_volume: 80
  sound_volume: 70
  music:
    enabled: false
    volume: 50
  reverb: true
  ambient_sounds: true
  max_sounds: 100
  mute_in_background: true
input:
  mouse_sensitivity: 50
  right_hand_mouse: true
  scroll:
    side_speed: 60
    grab_speed: 40
camera:
  maximum_zoom_out: 300
  zoom_style: 1
  zoom_lock: false
autosave:
  interval_ms: 300000
  count: 3
network:
  host_game_name: "Pat's game: 2v2 # no rush"
  adapter: 0
  pt_rate:
    min: 40
    max: 200
    tuning_threshold: 10
  ct_send_interval:
    max: 500
    step_down: 20
    step_up: 10
screenshots:
  jpg: false
  end_game: true
debug:
  game_log: true
  oos_handling: 0
recent:
  game_file: C:\Users\Pat\Saved Games\my game.eeg
  scenario_file: 'C:\Scenarios\café.scn'
  quick_save: ""
  auto_save: autosave1
  post_game_stats_page: 3
game_options:
  map:
    size: 2
    type: 0
  starting_resources: 1
  epochs:
    start: 1
    end: 15
  unit_limit: 1200
  wonders_for_victory: 3
  variant: 0
  difficulty: 2
  speed: 3
  record_game: false
  reveal_map: true
  allow_custom_civs: true
  lock_teams: false
  lock_speed: false
  cheat_codes: false
  victory_allowed: true
"#;

fn values(n: &Node, path: &str, out: &mut Vec<(String, Vec<u8>)>) {
    for c in &n.children {
        let name = format!("{path}.{}", String::from_utf8_lossy(&c.name));
        if c.block {
            values(c, &name, out);
        } else {
            out.push((name, c.text.clone()));
        }
    }
}

#[test]
fn every_setting_round_trips() {
    let first = parse(EVERY_SETTING.as_bytes()).unwrap();
    let (mut want, mut got) = (Vec::new(), Vec::new());
    values(&first, "", &mut want);
    assert_eq!(want.len(), 75);
    let file = render(&first);
    let again = parse(&file).unwrap();
    values(&again, "", &mut got);
    assert_eq!(got, want);
    assert_eq!(render(&again), file); // and the file is stable
    let mut first = first;
    assert_eq!(first.find_value(b"network", b"host_game_name").unwrap().text, b"Pat's game: 2v2 # no rush");
    assert_eq!(first.find_value(b"recent", b"scenario_file").unwrap().text, r"C:\Scenarios\café.scn".as_bytes());
    assert_eq!(parse_int(&first.find_value(b"display", b"frame_rate_limit").unwrap().text), Some(-1));
}

/// A file the hand-written writer made (before modernization A5): the same values.
#[test]
fn a_file_the_old_writer_made_reads_the_same() {
    let old = r#"# Empire Earth AoC settings. The game rewrites this file whenever a setting changes (comments are not kept).
display:
  resolution:
    width: 1024
  negative: -7

player:
  path: C:\Games\Empire Earth "AoC"
  blank: " padded\t"
  empty: ""
  number: "12"
  name: Unknown

audio:
  music: true
top: 3
"#;
    let mut root = parse(old.as_bytes()).unwrap();
    assert_eq!(value(&mut root, b"display.resolution", b"width").unwrap(), b"1024");
    assert_eq!(value(&mut root, b"player", b"path").unwrap(), br#"C:\Games\Empire Earth "AoC""#);
    assert_eq!(value(&mut root, b"player", b"blank").unwrap(), b" padded\t");
    assert_eq!(value(&mut root, b"player", b"number").unwrap(), b"12");
    assert_eq!(value(&mut root, b"audio", b"music").unwrap(), b"true");
    let (mut want, mut got) = (Vec::new(), Vec::new());
    values(&root, "", &mut want);
    values(&parse(&render(&root)).unwrap(), "", &mut got);
    assert_eq!(got, want);
}

/// A file that is not YAML: no settings are read from it, and it is kept as "<file>.bad" when the game first
/// rewrites it.
#[test]
fn a_file_that_is_not_yaml_is_kept_aside() {
    let dir = test_dir("config_bad_file");
    let path = dir.join("config.yaml");
    std::fs::write(&path, b"a: 1\na: 2\n").unwrap();
    let mut store = store_in(&dir);
    assert!(store.get(b"", b"a").is_none());
    assert!(store.set(b"", b"b", b"2".to_vec(), true));
    assert_eq!(std::fs::read(dir.join("config.yaml.bad")).unwrap(), b"a: 1\na: 2\n");
    let mut again = store_in(&dir);
    assert_eq!(again.get(b"", b"b").unwrap(), b"2");
    crate::plat_core::test_remove_dir(dir);
}

/// The documents of the deleted C++'s golden (src/Platform/Common/PlatConfig.cpp), read and written again since
/// the move to serde-saphyr (modernization A5): the file the game writes, or the line of the error.
#[test]
fn golden_documents() {
    let golden = include_str!("golden_config.txt");
    let mut cases = 0;
    let mut regen = String::new();
    for case in golden.split("\n@@\n").filter(|c| !c.trim().is_empty()) {
        let (input, output) = case.split_once("\n=>\n").expect("a golden case");
        let got = match parse(&decode(input)) {
            Ok(root) => hex(&render(&root)),
            Err(e) => format!("error: line {}", e.line),
        };
        regen += &format!("{input}\n=>\n{got}\n@@\n");
        if std::env::var_os("EE_CONFIG_GOLDEN_REGEN").is_none() {
            assert_eq!(got, output.trim(), "case: {input}");
        }
        cases += 1;
    }
    if let Some(out) = std::env::var_os("EE_CONFIG_GOLDEN_REGEN") {
        std::fs::write(out, regen).unwrap();
    }
    assert!(cases >= 20, "{cases} golden cases");
}

/// The golden file's input: `\xHH` escapes for any byte, everything else itself.
fn decode(text: &str) -> Vec<u8> {
    let bytes = text.trim_end_matches('\n').as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'x') {
            let digit = |c: u8| (c as char).to_digit(16).unwrap() as u8;
            out.push(digit(bytes[i + 2]) * 16 + digit(bytes[i + 3]));
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// The exported functions' whole flow, through EE_CONFIG (tests/platform runs the same against the C API).
#[test]
fn c_api_uses_ee_config_and_get_path() {
    let _guard = test_globals();
    let dir = test_dir("config_api");
    let path = dir.join("api.yaml");
    std::fs::write(&path, b"a:\n  b: 7\n").unwrap();
    test_set_env("EE_CONFIG", path.to_str().unwrap());
    // SAFETY: valid NUL-terminated strings and buffers below.
    unsafe {
        *STORE.lock().unwrap() = None;
        let mut out = [0 as c_char; 260];

        let mut number = 0;
        assert_eq!(PlatConfigGetInt(c"A".as_ptr(), c"B".as_ptr(), &mut number), 1);
        assert_eq!(number, 7);
        assert_eq!(PlatConfigGetString(c"a".as_ptr(), c"b".as_ptr(), out.as_mut_ptr(), 2), 1);
        assert_eq!(PlatConfigGetString(c"a".as_ptr(), c"b".as_ptr(), out.as_mut_ptr(), 1), 0); // too small
        assert_eq!(PlatConfigGetString(c"a".as_ptr(), std::ptr::null(), out.as_mut_ptr(), 10), 0);
        assert_eq!(PlatConfigGetString(std::ptr::null(), c"a".as_ptr(), out.as_mut_ptr(), 10), 0); // a block

        assert_eq!(PlatConfigSetBool(c"x".as_ptr(), c"on".as_ptr(), 1), 1);
        assert_eq!(PlatConfigGetInt(c"x".as_ptr(), c"on".as_ptr(), &mut number), 1);
        assert_eq!(number, 1);
        assert_eq!(PlatConfigSetInt(std::ptr::null(), c"n".as_ptr(), -3), 1);
        assert_eq!(PlatConfigGetInt(c"".as_ptr(), c"N".as_ptr(), &mut number), 1);
        assert_eq!(number, -3);
        assert_eq!(PlatConfigSetString(c"x".as_ptr(), c"s".as_ptr(), c"".as_ptr()), 1);
        assert_eq!(PlatConfigDelete(c"x".as_ptr(), std::ptr::null()), 1);
        assert_eq!(PlatConfigDelete(c"x".as_ptr(), std::ptr::null()), 0);
        assert_eq!(PlatConfigDelete(std::ptr::null(), std::ptr::null()), 0);
        *STORE.lock().unwrap() = None;
    }
    test_set_env("EE_CONFIG", "");
    crate::plat_core::test_remove_dir(dir);
}
