//! The build script: the link of this crate's test programs, and the commit the lobby checksum starts from (see
//! below).

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let triple = std::env::var("TARGET").unwrap_or_default();
    println!("cargo:rerun-if-changed=build.rs");
    commit_hash();

    if triple.contains("windows") {
        windows_link_setup();
    }
}

/// Windows system libraries, embedded `.rc` resources (icon/cursor/splash bitmap), and harness `/INCLUDE:` exports
/// for pure `cargo build --bin ee-aoc` / `--bin ee-sim`.
fn windows_link_setup() {
    for lib in [
        "wsock32",
        "ws2_32",
        "iphlpapi",
        "ole32",
        "winmm",
        "user32",
        "gdi32",
        "shell32",
        "advapi32",
        "imm32",
        "setupapi",
        "version",
        "cfgmgr32",
        "dwmapi",
        "propsys",
        "runtimeobject",
        "uuid",
        "synchronization",
        "d3d12",
        "dxgi",
        "d3dcompiler",
        "opengl32",
        "bcrypt",
        "userenv",
        "ntdll",
        "legacy_stdio_definitions",
        "legacy_stdio_wide_specifiers",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
    if std::env::var_os("CARGO_FEATURE_TEST_PROFILE").is_some() {
        for sym in [
            "EETestUILock",
            "EETestUIFormCount",
            "EETestUIForm",
            "EETestUIFormID",
            "EETestUIFormControlCount",
            "EETestUIFormControl",
            "EETestUIControlIs",
            "EETestCommsRefresh",
            "gEETestComms",
        ] {
            println!("cargo:rustc-link-arg-bin=ee-aoc=/INCLUDE:{sym}");
        }
    }
    println!("cargo:rustc-link-arg-bin=ee-sim=/SUBSYSTEM:CONSOLE");
    compile_ee_aoc_rc();
}

/// Compiles `src/Empire Earth/EE-AOC.rc` (icon 102, bitmap 112, cursor 104) with `llvm-rc` (or `rc.exe`) and passes
/// the `.res` to the `ee-aoc` binary link.
fn compile_ee_aoc_rc() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let Some(root) = manifest.parent().and_then(Path::parent) else {
        return;
    };
    let rc_path = root.join("src").join("Empire Earth").join("EE-AOC.rc");
    if !rc_path.is_file() {
        return;
    }
    println!("cargo:rerun-if-changed={}", rc_path.display());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("ee_aoc.res");
    let rc_dir = rc_path.parent().expect("rc parent");
    let candidates = [
        PathBuf::from(r"C:\Program Files\LLVM\bin\llvm-rc.exe"),
        PathBuf::from("llvm-rc.exe"),
        PathBuf::from("rc.exe"),
    ];
    for tool in &candidates {
        let status = Command::new(tool)
            .current_dir(rc_dir)
            .args(["/FO", &res_path.to_string_lossy(), &rc_path.to_string_lossy()])
            .status();
        if let Ok(s) = status {
            if s.success() && res_path.is_file() {
                println!("cargo:rustc-link-arg-bin=ee-aoc={}", res_path.display());
                return;
            }
        }
    }
    println!("cargo:warning=could not compile EE-AOC.rc (llvm-rc/rc.exe not found); ee-aoc.exe will lack embedded icon/cursor");
}

/// `EE_GIT_COMMIT`, the checkout's `HEAD` commit, which starts the LAN lobby checksum
/// (gamecpp/entry.rs `ee_gamecpp_entry_initialize_network`): builds of one commit join each other on every
/// platform, builds of different commits refuse each other. Uncommitted changes do not change it.
///
/// Without git, or outside a checkout (a source zip, a copy of the tree), it is `unknown`, the same for every such
/// build: they join each other whatever their source. The release packages are built from an `actions/checkout`
/// clone (.github/workflows/release.yml), which has `HEAD` even at depth 1, so they carry the real commit.
fn commit_hash() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let commit = git(&dir, &["rev-parse", "--verify", "HEAD"])
        .filter(|c| c.len() >= 40 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    match &commit {
        Some(commit) => {
            println!("cargo:rustc-env=EE_GIT_COMMIT={commit}");
            watch_head(&dir);
        }
        None => {
            println!("cargo:warning=no git checkout: the lobby checksum starts from `unknown`, not a commit");
            println!("cargo:rustc-env=EE_GIT_COMMIT=unknown");
        }
    }
}

/// Reruns this script when `HEAD` moves: the git dir's `HEAD` (a worktree has a `.git` file, so the dir comes from
/// git) and the ref it names (in the common dir: a worktree shares the main checkout's refs). A ref that is only
/// packed is watched through `packed-refs` and its directory, where the next commit writes it as a loose file.
fn watch_head(dir: &Path) {
    let Some(git_dir) = git(dir, &["rev-parse", "--git-dir"]).map(|d| dir.join(d)) else { return };
    let common = git(dir, &["rev-parse", "--git-common-dir"]).map_or_else(|| git_dir.clone(), |d| dir.join(d));
    rerun_if_exists(&git_dir.join("HEAD"));
    // detached: HEAD itself holds the commit
    let Some(name) = git(dir, &["symbolic-ref", "-q", "HEAD"]) else { return };
    let loose = common.join(&name);
    if loose.is_file() {
        rerun_if_exists(&loose);
    } else {
        rerun_if_exists(&common.join("packed-refs"));
        if let Some(parent) = loose.parent() {
            rerun_if_exists(parent);
        }
    }
}

/// A missing path would rerun the script on every build, so only what exists is watched.
fn rerun_if_exists(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

/// `git -C dir args`, its trimmed output; `None` without git or outside a checkout.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}
