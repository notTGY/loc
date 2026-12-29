//! Integration tests against temporary fixture directories.

use loc::{scan, ClocFrontend, Frontend, JsonFrontend, ScanOptions, TreeFrontend};
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

fn fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    write(&root.join(".gitignore"), "ignored.rs\nsecret/\n");
    write(
        &root.join("src/main.rs"),
        "fn main() {\n    println!(\"hi\");\n}\n",
    );
    write(
        &root.join("src/lib.rs"),
        "// crate docs\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    );
    write(&root.join("ignored.rs"), "fn hidden() {}\n");
    write(&root.join("secret/hidden.rs"), "fn nope() {}\n");
    write(&root.join("notes.xyz"), "unrecognized noise\n");
    write(
        &root.join("Cargo.lock"),
        "# lockfile\n[[package]]\nname = \"x\"\n",
    );
    write(&root.join("nested/.gitignore"), "skip_me.py\n");
    write(&root.join("nested/keep.py"), "print('ok')\n");
    write(&root.join("nested/skip_me.py"), "print('skip')\n");

    let mut binary = b"fn fake() {}\n".to_vec();
    binary.extend_from_slice(&[0, 1, 2, 3]);
    fs::write(root.join("blob.rs"), binary).unwrap();

    dir
}

fn scan_dir(path: &Path, include_lockfiles: bool) -> loc::Report {
    scan(&ScanOptions {
        path: path.to_path_buf(),
        include_lockfiles,
    })
    .unwrap()
}

#[test]
fn gitignore_binary_lockfile_and_unknown_extensions_are_skipped() {
    let dir = fixture();
    let report = scan_dir(dir.path(), false);

    let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"src/main.rs"));
    assert!(paths.contains(&"src/lib.rs"));
    assert!(paths.contains(&"nested/keep.py"));
    assert!(!paths.iter().any(|p| p.contains("ignored.rs")));
    assert!(!paths.iter().any(|p| p.contains("secret/")));
    assert!(!paths.contains(&"notes.xyz"));
    assert!(!paths.contains(&"Cargo.lock"));
    assert!(!paths.contains(&"blob.rs"));
    assert!(!paths.contains(&"nested/skip_me.py"));
}

#[test]
fn include_lockfiles_counts_cargo_lock() {
    let dir = fixture();
    let skipped = scan_dir(dir.path(), false);
    let included = scan_dir(dir.path(), true);

    assert!(!skipped.files.iter().any(|f| f.path == "Cargo.lock"));
    let lock = included
        .files
        .iter()
        .find(|f| f.path == "Cargo.lock")
        .expect("Cargo.lock should be counted");
    assert_eq!(lock.language, "TOML");
    assert!(lock.code > 0);
}

#[test]
fn cloc_frontend_renders_table_and_totals() {
    let dir = fixture();
    let report = scan_dir(dir.path(), false);
    let mut buf = Vec::new();
    ClocFrontend::default().render(&report, &mut buf).unwrap();
    let text = String::from_utf8(buf).unwrap();

    assert!(text.contains("Language"));
    assert!(text.contains("Files"));
    assert!(text.contains("Blank"));
    assert!(text.contains("Comment"));
    assert!(text.contains("Code"));
    assert!(text.contains("Rust"));
    assert!(text.contains("Python"));
    assert!(text.contains("Total"));
}

#[test]
fn tree_frontend_renders_badges_and_rollups() {
    let dir = fixture();
    let report = scan_dir(dir.path(), false);
    let mut buf = Vec::new();
    TreeFrontend { color: false }
        .render(&report, &mut buf)
        .unwrap();
    let text = String::from_utf8(buf).unwrap();

    assert!(text.contains("src"));
    assert!(text.contains("main.rs"));
    assert!(text.contains("[1]") || text.contains("[2]") || text.contains("[3]"));
    assert!(!text.contains('\u{1b}'));
}

#[test]
fn json_frontend_parses_cleanly_with_schema_version() {
    let dir = fixture();
    let report = scan_dir(dir.path(), false);
    let mut buf = Vec::new();
    JsonFrontend.render(&report, &mut buf).unwrap();
    let value: Value = serde_json::from_slice(&buf).unwrap();

    assert_eq!(value["schema_version"], 1);
    assert!(value["stats"]["files"].as_u64().unwrap() >= 3);
    assert!(value["distribution"]["p60"].is_number());
    assert!(value["languages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["name"] == "Rust"));
    assert!(value["tree"]["kind"] == "dir");

    let files = value["files"].as_array().unwrap();
    let main = files.iter().find(|f| f["path"] == "src/main.rs").unwrap();
    assert_eq!(main["language"], "Rust");
    assert!(main["code"].as_u64().unwrap() > 0);
    assert!(matches!(main["cognitive_load"].as_u64(), Some(1..=3)));
}

#[test]
fn cli_frontends_run_on_fixture() {
    let dir = fixture();
    let bin = env!("CARGO_BIN_EXE_loc");

    let cloc = Command::new(bin)
        .args(["-f", "cloc", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        cloc.status.success(),
        "{}",
        String::from_utf8_lossy(&cloc.stderr)
    );
    let cloc_out = String::from_utf8_lossy(&cloc.stdout);
    assert!(cloc_out.contains("Total"));

    let tree = Command::new(bin)
        .args(["-f", "tree", "--no-color", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        tree.status.success(),
        "{}",
        String::from_utf8_lossy(&tree.stderr)
    );
    let tree_out = String::from_utf8_lossy(&tree.stdout);
    assert!(tree_out.contains("main.rs"));

    let json = Command::new(bin)
        .args(["-f", "json", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        json.status.success(),
        "{}",
        String::from_utf8_lossy(&json.stderr)
    );
    let value: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["schema_version"], 1);

    let with_locks = Command::new(bin)
        .args([
            "--include-lockfiles",
            "-f",
            "json",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(with_locks.status.success());
    let value: Value = serde_json::from_slice(&with_locks.stdout).unwrap();
    let files = value["files"].as_array().unwrap();
    assert!(files.iter().any(|f| f["path"] == "Cargo.lock"));
}

#[test]
fn scanning_this_repository_finds_rust_sources() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let report = scan_dir(&root, false);
    assert!(report.stats.files > 0);
    assert!(report.languages.iter().any(|l| l.name == "Rust"));
}

fn chmod(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn unreadable_file_in_tree_warns_and_strict_fails() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("ok.rs"), "fn ok() {}\n");
    let secret = root.join("secret.rs");
    write(&secret, "fn secret() {}\n");
    chmod(&secret, 0o000);

    let bin = env!("CARGO_BIN_EXE_loc");
    let loose = Command::new(bin)
        .args(["-f", "cloc", root.to_str().unwrap()])
        .output()
        .unwrap();
    chmod(&secret, 0o644);

    assert!(loose.status.success());
    let stderr = String::from_utf8_lossy(&loose.stderr);
    assert!(stderr.contains("warning"), "{stderr}");
    assert!(stderr.contains("secret.rs"), "{stderr}");
    let stdout = String::from_utf8_lossy(&loose.stdout);
    assert!(stdout.contains("Rust"));

    chmod(&secret, 0o000);
    let strict = Command::new(bin)
        .args(["--strict", "-f", "cloc", root.to_str().unwrap()])
        .output()
        .unwrap();
    chmod(&secret, 0o644);
    assert!(!strict.status.success());
    let strict_err = String::from_utf8_lossy(&strict.stderr);
    assert!(strict_err.contains("warning"), "{strict_err}");
}

#[test]
fn unreadable_directory_warns() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("ok.rs"), "fn ok() {}\n");
    let hidden = root.join("hidden");
    write(&hidden.join("nope.rs"), "fn nope() {}\n");
    chmod(&hidden, 0o000);

    let report = scan(&ScanOptions {
        path: root.to_path_buf(),
        include_lockfiles: false,
    })
    .unwrap();
    chmod(&hidden, 0o755);

    assert!(report.files.iter().any(|f| f.path == "ok.rs"));
    assert!(!report.files.iter().any(|f| f.path.contains("nope.rs")));
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.path.ends_with("hidden") || w.message.to_lowercase().contains("permission")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn explicit_unreadable_file_exits_nonzero() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("secret.rs");
    write(&path, "fn secret() {}\n");
    chmod(&path, 0o000);

    let output = Command::new(env!("CARGO_BIN_EXE_loc"))
        .arg(path.to_str().unwrap())
        .output()
        .unwrap();
    chmod(&path, 0o644);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("permission") || stderr.contains("loc:"),
        "{stderr}"
    );
}

#[test]
fn latin1_file_is_counted_lossily() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("latin1.rs");
    // "fn café() {}" in Latin-1: é is 0xE9, no NUL bytes.
    fs::write(&path, b"fn caf\xE9() {}\n").unwrap();

    let report = scan_dir(dir.path(), false);
    let file = report
        .files
        .iter()
        .find(|f| f.path == "latin1.rs")
        .expect("Latin-1 source should be counted");
    assert_eq!(file.language, "Rust");
    assert_eq!(file.code, 1);
}

#[test]
fn utf8_bom_comment_is_not_code() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bom.rs");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"// comment\nfn main() {}\n");
    fs::write(&path, bytes).unwrap();

    let report = scan_dir(dir.path(), false);
    let file = report.files.iter().find(|f| f.path == "bom.rs").unwrap();
    assert_eq!(file.comment, 1);
    assert_eq!(file.code, 1);
}

#[test]
fn single_file_input_cloc_and_tree() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("solo.rs");
    write(&path, "fn solo() {}\n");
    let bin = env!("CARGO_BIN_EXE_loc");

    let cloc = Command::new(bin)
        .args(["-f", "cloc", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(cloc.status.success());
    let cloc_out = String::from_utf8_lossy(&cloc.stdout);
    assert!(cloc_out.contains("Rust"));
    assert!(cloc_out.contains("Total"));

    let tree = Command::new(bin)
        .args(["-f", "tree", "--no-color", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(tree.status.success());
    let tree_out = String::from_utf8_lossy(&tree.stdout);
    let mentions = tree_out.matches("solo.rs").count();
    assert_eq!(mentions, 1, "tree printed filename twice:\n{tree_out}");
    assert!(tree_out.contains("[1]"));
}

#[test]
fn crlf_file_counts_lines() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("win.rs"),
        b"// header\r\nfn main() {}\r\n\r\n",
    )
    .unwrap();
    let report = scan_dir(dir.path(), false);
    let file = report.files.iter().find(|f| f.path == "win.rs").unwrap();
    assert_eq!(file.comment, 1);
    assert_eq!(file.code, 1);
    assert_eq!(file.blank, 1);
}

#[test]
fn symlinks_are_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("real.rs"), "fn real() {}\n");
    std::os::unix::fs::symlink(root.join("real.rs"), root.join("link.rs")).unwrap();

    let report = scan_dir(root, false);
    let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"real.rs"));
    assert!(!paths.contains(&"link.rs"));
}

#[test]
fn included_lockfiles_use_accurate_labels() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("go.sum"), "example.com/mod v1.0.0 h1:abc=\n");
    write(
        &root.join("yarn.lock"),
        "# yarn lockfile v1\n\nfoo@1.0.0:\n",
    );
    write(
        &root.join("Gemfile.lock"),
        "GEM\n  remote: https://rubygems.org/\n",
    );

    let report = scan_dir(root, true);
    for name in ["go.sum", "yarn.lock", "Gemfile.lock"] {
        let file = report
            .files
            .iter()
            .find(|f| f.path == name)
            .unwrap_or_else(|| panic!("{name} should be counted"));
        assert_eq!(file.language, "Lockfile");
    }
}
