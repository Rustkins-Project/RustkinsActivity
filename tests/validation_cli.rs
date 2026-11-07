use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

const SCHEMA: &str = include_str!("../schemas/activity.schema.json");
const ACTIVITY_PATH: &str = "activities/2026/11/Timothy/activity-test.md";
const ACTIVITY: &str = r#"---
id: "activity-test"
title: "Intervention de test"
profile: "Timothy"
author: "T-Rogier"
agent: "codex"
repositories:
  - "Rustkins-Project/RustkinsActivity"
type: "quick_task"
status: "in_progress"
work_item_id: null
started_at: "2026-11-06T09:00:00Z"
updated_at: "2026-11-06T09:00:00Z"
finished_at: null
pull_requests: []
related_docs: []
---

# Intervention de test

## Résumé

Vérifier un changement ciblé.

## Journal

- Démarrage.

## Blocages et dépendances

Aucun.

## Résultat et vérifications

Travail en cours.
"#;

fn git(root: &Path, args: &[&str]) -> Output {
    let result = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "git {args:?} : {}",
        String::from_utf8_lossy(&result.stderr)
    );
    result
}

fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rustkins-activity"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    git(dir.path(), &["config", "user.name", "Test Rustkins"]);
    git(
        dir.path(),
        &["config", "user.email", "test@example.invalid"],
    );

    fs::create_dir_all(dir.path().join("schemas")).unwrap();
    fs::write(dir.path().join("schemas/activity.schema.json"), SCHEMA).unwrap();
    fs::create_dir_all(dir.path().join("activities/2026/11/Timothy")).unwrap();
    fs::write(dir.path().join(ACTIVITY_PATH), ACTIVITY).unwrap();
    git(dir.path(), &["add", "schemas", "activities"]);
    git(dir.path(), &["commit", "--quiet", "-m", "baseline"]);
    dir
}

#[test]
fn validates_index_not_unstaged_working_tree() {
    let dir = fixture();
    fs::write(
        dir.path().join(ACTIVITY_PATH),
        ACTIVITY.replace("## Journal", "## Other"),
    )
    .unwrap();

    let staged = cli(dir.path(), &["validate", "--staged"]);
    assert!(
        staged.status.success(),
        "{}",
        String::from_utf8_lossy(&staged.stderr)
    );

    let worktree = cli(dir.path(), &["validate"]);
    assert!(!worktree.status.success());

    git(dir.path(), &["add", "activities"]);
    let staged = cli(dir.path(), &["validate", "--staged"]);
    assert!(!staged.status.success());
}

#[test]
fn rejects_changing_a_committed_terminal_activity() {
    let dir = fixture();
    let closed = ACTIVITY
        .replace("status: \"in_progress\"", "status: \"completed\"")
        .replace("finished_at: null", "finished_at: \"2026-11-06T10:00:00Z\"")
        .replace(
            "updated_at: \"2026-11-06T09:00:00Z\"",
            "updated_at: \"2026-11-06T10:00:00Z\"",
        )
        .replace("- Démarrage.", "- Démarrage.\n- Correction terminée.")
        .replace("Travail en cours.", "Test exécuté avec succès.");
    fs::write(dir.path().join(ACTIVITY_PATH), &closed).unwrap();
    git(dir.path(), &["add", "activities"]);
    assert!(cli(dir.path(), &["validate", "--staged"]).status.success());
    git(dir.path(), &["commit", "--quiet", "-m", "complete"]);

    fs::write(
        dir.path().join(ACTIVITY_PATH),
        closed.replace("Test exécuté", "Autre test exécuté"),
    )
    .unwrap();
    git(dir.path(), &["add", "activities"]);
    let rejected = cli(dir.path(), &["validate", "--staged"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("immuable"));
}

#[test]
fn rejects_deleting_an_activity() {
    let dir = fixture();
    fs::remove_file(dir.path().join(ACTIVITY_PATH)).unwrap();
    git(dir.path(), &["add", "-u", "activities"]);
    let rejected = cli(dir.path(), &["validate", "--staged"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("suppression"));
}

#[test]
fn rejects_renaming_an_activity_to_a_non_markdown_file() {
    let dir = fixture();
    let renamed = "activities/2026/11/Timothy/activity-test.txt";
    fs::rename(dir.path().join(ACTIVITY_PATH), dir.path().join(renamed)).unwrap();
    git(dir.path(), &["add", "-A", "activities"]);

    let rejected = cli(dir.path(), &["validate", "--staged"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains(ACTIVITY_PATH));
}

#[test]
fn setup_respects_an_existing_custom_hooks_path() {
    let dir = fixture();
    fs::create_dir_all(dir.path().join(".githooks")).unwrap();
    fs::write(
        dir.path().join(".githooks/pre-commit"),
        "#!/bin/sh\nexit 0\n",
    )
    .unwrap();

    git(
        dir.path(),
        &["config", "--local", "core.hooksPath", "custom-hooks"],
    );
    let rejected = cli(dir.path(), &["setup"]);
    assert!(!rejected.status.success());

    git(
        dir.path(),
        &["config", "--local", "--unset", "core.hooksPath"],
    );
    let accepted = cli(dir.path(), &["setup"]);
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let config = git(
        dir.path(),
        &["config", "--local", "--get", "core.hooksPath"],
    );
    assert_eq!(String::from_utf8_lossy(&config.stdout).trim(), ".githooks");
}

#[test]
fn setup_does_not_bypass_an_existing_default_hook() {
    let dir = fixture();
    fs::create_dir_all(dir.path().join(".githooks")).unwrap();
    fs::write(
        dir.path().join(".githooks/pre-commit"),
        "#!/bin/sh\nexit 0\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".git/hooks/pre-commit"),
        "#!/bin/sh\nexit 0\n",
    )
    .unwrap();

    let rejected = cli(dir.path(), &["setup"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("pre-commit"));
    let config = Command::new("git")
        .current_dir(dir.path())
        .args(["config", "--local", "--get", "core.hooksPath"])
        .output()
        .unwrap();
    assert!(!config.status.success());
}

#[test]
fn setup_respects_global_hooks_and_reports_git_config_errors() {
    let dir = fixture();
    fs::create_dir_all(dir.path().join(".githooks")).unwrap();
    fs::write(
        dir.path().join(".githooks/pre-commit"),
        "#!/bin/sh\nexit 0\n",
    )
    .unwrap();
    let global = dir.path().join("global.gitconfig");
    fs::write(&global, "[core]\n hooksPath = global-hooks\n").unwrap();

    let configured = Command::new(env!("CARGO_BIN_EXE_rustkins-activity"))
        .current_dir(dir.path())
        .args(["setup"])
        .env("GIT_CONFIG_GLOBAL", &global)
        .output()
        .unwrap();
    assert!(!configured.status.success());
    assert!(String::from_utf8_lossy(&configured.stderr).contains("global-hooks"));

    fs::write(&global, "[core\n").unwrap();
    let malformed = Command::new(env!("CARGO_BIN_EXE_rustkins-activity"))
        .current_dir(dir.path())
        .args(["setup"])
        .env("GIT_CONFIG_GLOBAL", &global)
        .output()
        .unwrap();
    assert!(!malformed.status.success());
    assert!(String::from_utf8_lossy(&malformed.stderr).contains("git"));
}

#[test]
fn rejects_duplicate_ids_and_a_moved_activity() {
    let dir = fixture();
    let duplicate = "activities/2026/11/Alexis/activity-test.md";
    fs::create_dir_all(dir.path().join("activities/2026/11/Alexis")).unwrap();
    fs::write(
        dir.path().join(duplicate),
        ACTIVITY.replace("profile: \"Timothy\"", "profile: \"Alexis\""),
    )
    .unwrap();
    git(dir.path(), &["add", "activities"]);
    let duplicate_result = cli(dir.path(), &["validate", "--staged"]);
    assert!(!duplicate_result.status.success());
    assert!(String::from_utf8_lossy(&duplicate_result.stderr).contains("déjà utilisé"));

    fs::remove_file(dir.path().join(ACTIVITY_PATH)).unwrap();
    let moved = "activities/2026/11/Timothy/activity-moved.md";
    fs::write(
        dir.path().join(moved),
        ACTIVITY.replace("activity-test", "activity-moved"),
    )
    .unwrap();
    git(dir.path(), &["add", "-A", "activities"]);
    let moved_result = cli(dir.path(), &["validate", "--staged"]);
    assert!(!moved_result.status.success());
    assert!(String::from_utf8_lossy(&moved_result.stderr).contains("suppression"));
}

#[test]
fn hook_uses_the_index_and_rejects_an_invalid_commit() {
    let dir = fixture();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::copy(project.join("Cargo.toml"), dir.path().join("Cargo.toml")).unwrap();
    fs::copy(project.join("Cargo.lock"), dir.path().join("Cargo.lock")).unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    for file in [
        "drafts.rs",
        "lib.rs",
        "main.rs",
        "publication.rs",
        "repository.rs",
        "validation.rs",
    ] {
        fs::copy(
            project.join("src").join(file),
            dir.path().join("src").join(file),
        )
        .unwrap();
    }
    fs::create_dir_all(dir.path().join(".githooks")).unwrap();
    fs::copy(
        project.join(".githooks/pre-commit"),
        dir.path().join(".githooks/pre-commit"),
    )
    .unwrap();
    git(
        dir.path(),
        &["add", "Cargo.toml", "Cargo.lock", "src", ".githooks"],
    );
    git(
        dir.path(),
        &["update-index", "--chmod=+x", ".githooks/pre-commit"],
    );
    git(
        dir.path(),
        &["commit", "--quiet", "-m", "install validator"],
    );
    assert!(cli(dir.path(), &["setup"]).status.success());

    fs::write(dir.path().join("src/main.rs"), "invalid Rust syntax!").unwrap();
    fs::write(
        dir.path().join(ACTIVITY_PATH),
        ACTIVITY.replace("- Démarrage.", "- Démarrage.\n- Suite du travail."),
    )
    .unwrap();
    git(dir.path(), &["add", ACTIVITY_PATH]);
    let valid = Command::new("git")
        .current_dir(dir.path().join("activities/2026/11/Timothy"))
        .args(["commit", "--quiet", "-m", "valid staged activity"])
        .env("CARGO_TARGET_DIR", project.join("target"))
        .output()
        .unwrap();
    assert!(
        valid.status.success(),
        "valid commit rejected: {}",
        String::from_utf8_lossy(&valid.stderr)
    );

    fs::copy(project.join("src/main.rs"), dir.path().join("src/main.rs")).unwrap();
    fs::write(
        dir.path().join(ACTIVITY_PATH),
        ACTIVITY.replace("## Journal", "## Other"),
    )
    .unwrap();
    git(dir.path(), &["add", ACTIVITY_PATH]);
    let invalid = Command::new("git")
        .current_dir(dir.path())
        .args(["commit", "--quiet", "-m", "invalid staged activity"])
        .env("CARGO_TARGET_DIR", project.join("target"))
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("Journal"));

    fs::write(
        dir.path().join(ACTIVITY_PATH),
        ACTIVITY.replace("- Démarrage.", "- Démarrage.\n- Suite du travail."),
    )
    .unwrap();
    git(dir.path(), &["add", ACTIVITY_PATH]);
    fs::write(dir.path().join("src/main.rs"), "invalid Rust syntax!").unwrap();
    git(dir.path(), &["add", "src/main.rs"]);
    fs::copy(project.join("src/main.rs"), dir.path().join("src/main.rs")).unwrap();
    let invalid_source = Command::new("git")
        .current_dir(dir.path())
        .args(["commit", "--quiet", "-m", "invalid staged Rust"])
        .env("CARGO_TARGET_DIR", project.join("target"))
        .output()
        .unwrap();
    assert!(!invalid_source.status.success());
    assert!(String::from_utf8_lossy(&invalid_source.stderr).contains("invalid Rust syntax"));
}

#[test]
fn validates_an_unborn_repository_from_its_index() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    fs::create_dir_all(dir.path().join("schemas")).unwrap();
    fs::write(dir.path().join("schemas/activity.schema.json"), SCHEMA).unwrap();
    fs::create_dir_all(dir.path().join("activities/2026/11/Timothy")).unwrap();
    fs::write(dir.path().join(ACTIVITY_PATH), ACTIVITY).unwrap();
    git(dir.path(), &["add", "schemas", "activities"]);
    let result = cli(dir.path(), &["validate", "--staged"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn staged_validation_reads_the_indexed_schema() {
    let dir = fixture();
    fs::write(dir.path().join("schemas/activity.schema.json"), "{not JSON").unwrap();
    git(dir.path(), &["add", "schemas/activity.schema.json"]);
    fs::write(dir.path().join("schemas/activity.schema.json"), SCHEMA).unwrap();

    assert!(cli(dir.path(), &["validate"]).status.success());
    let staged = cli(dir.path(), &["validate", "--staged"]);
    assert!(!staged.status.success());
    assert!(String::from_utf8_lossy(&staged.stderr).contains("JSON Schema invalide"));
}
