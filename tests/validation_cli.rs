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
    let result = Command::new("git").current_dir(root).args(args).output().unwrap();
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
    git(dir.path(), &["config", "user.email", "test@example.invalid"]);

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
    fs::write(dir.path().join(ACTIVITY_PATH), ACTIVITY.replace("## Journal", "## Other")).unwrap();

    let staged = cli(dir.path(), &["validate", "--staged"]);
    assert!(staged.status.success(), "{}", String::from_utf8_lossy(&staged.stderr));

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
        .replace("updated_at: \"2026-11-06T09:00:00Z\"", "updated_at: \"2026-11-06T10:00:00Z\"")
        .replace("- Démarrage.", "- Démarrage.\n- Correction terminée.")
        .replace("Travail en cours.", "Test exécuté avec succès.");
    fs::write(dir.path().join(ACTIVITY_PATH), &closed).unwrap();
    git(dir.path(), &["add", "activities"]);
    assert!(cli(dir.path(), &["validate", "--staged"]).status.success());
    git(dir.path(), &["commit", "--quiet", "-m", "complete"]);

    fs::write(
        dir.path().join(ACTIVITY_PATH),
        closed.replace("Test exécuté", "Autre test exécuté"),
    ).unwrap();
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
fn setup_respects_an_existing_custom_hooks_path() {
    let dir = fixture();
    fs::create_dir_all(dir.path().join(".githooks")).unwrap();
    fs::write(dir.path().join(".githooks/pre-commit"), "#!/bin/sh\nexit 0\n").unwrap();

    git(dir.path(), &["config", "--local", "core.hooksPath", "custom-hooks"]);
    let rejected = cli(dir.path(), &["setup"]);
    assert!(!rejected.status.success());

    git(dir.path(), &["config", "--local", "--unset", "core.hooksPath"]);
    let accepted = cli(dir.path(), &["setup"]);
    assert!(accepted.status.success(), "{}", String::from_utf8_lossy(&accepted.stderr));
    let config = git(dir.path(), &["config", "--local", "--get", "core.hooksPath"]);
    assert_eq!(String::from_utf8_lossy(&config.stdout).trim(), ".githooks");
}
