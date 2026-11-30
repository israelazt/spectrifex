//! Guards of the install contract: `fexarium.json` is what the Fexarium CLI reads to
//! install, update, remove and check Spectrifex without knowing it. Changing the
//! contract is a decision of the plan of that CLI, not something done in passing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    fs::read_to_string(workspace().join(relative))
        .unwrap_or_else(|e| panic!("cannot read {relative}: {e}"))
}

fn manifest() -> Value {
    serde_json::from_str(&read("fexarium.json")).expect("fexarium.json is not valid JSON")
}

/// The files of the release zip, one per line.
fn package_files() -> Vec<String> {
    read("tools/package_files.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// The value of `key = "..."` inside one table of a `Cargo.toml`, read as text.
fn toml_value(toml: &str, table: &str, key: &str) -> Option<String> {
    toml.lines()
        .map(str::trim)
        .skip_while(|line| *line != table)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
        })
}

fn text<'a>(value: &'a Value, what: &str) -> &'a str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("{what} must be a text"))
}

#[test]
fn the_manifest_has_the_schema_the_cli_reads() {
    assert_eq!(manifest()["schema"], 1);
}

#[test]
fn the_id_is_the_name_of_the_program() {
    let program = toml_value(&read("apps/spectrifex/Cargo.toml"), "[package]", "name");
    assert_eq!(program.as_deref(), Some(text(&manifest()["id"], "id")));
}

#[test]
fn the_version_is_the_one_of_the_workspace() {
    let version = toml_value(&read("Cargo.toml"), "[workspace.package]", "version");
    assert_eq!(
        version.as_deref(),
        Some(text(&manifest()["version"], "version"))
    );
}

#[test]
fn everything_the_manifest_runs_is_in_the_package() {
    let manifest = manifest();
    let files = package_files();
    let mut run = Vec::new();
    for (name, target) in manifest["targets"].as_object().expect("targets") {
        run.push(text(&target["entry"], name).to_string());
    }
    for command in manifest["commands"].as_array().expect("commands") {
        run.push(text(&command["path"], "commands[].path").to_string());
    }
    assert!(!run.is_empty(), "the manifest runs nothing");
    for file in run {
        assert!(
            files.contains(&file),
            "{file} is not in tools/package_files.txt: {files:?}"
        );
    }
}

#[test]
fn the_repository_is_the_one_of_the_remote() {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(workspace())
        .output();
    // A copy without git or without a remote has nothing to compare with.
    let Some(url) = output.ok().filter(|o| o.status.success()) else {
        return;
    };
    let url = String::from_utf8_lossy(&url.stdout);
    let url = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let repository = manifest();
    let repository = text(&repository["repository"], "repository");
    assert!(
        url.ends_with(&format!("/{repository}")) || url.ends_with(&format!(":{repository}")),
        "origin is {url}, the manifest says {repository}"
    );
}

#[test]
fn a_value_is_read_from_its_own_table_only() {
    let toml =
        "[package]\nname = \"a\"\n[workspace.package]\nversion = \"1.2.3\"\n[x]\nname = \"b\"\n";
    assert_eq!(
        toml_value(toml, "[workspace.package]", "version").as_deref(),
        Some("1.2.3")
    );
    assert_eq!(toml_value(toml, "[workspace.package]", "name"), None);
}
