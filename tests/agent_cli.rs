use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

fn run(root: &Path, program: &str, args: &[&str]) -> String {
    let output = Command::new(program)
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{} {}: {}",
        program,
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn cli(root: &Path, args: &[&str]) -> String {
    run(root, env!("CARGO_BIN_EXE_rustkins-activity"), args)
}

#[test]
fn cli_discovers_and_reuses_published_activity_across_agents() {
    let temp = tempfile::tempdir().unwrap();
    let seed = temp.path().join("seed");
    let bare = temp.path().join("remote.git");
    let clone = temp.path().join("clone");
    let drafts = temp.path().join("drafts");
    fs::create_dir(&seed).unwrap();
    run(&seed, "git", &["init", "-b", "main"]);
    run(&seed, "git", &["config", "user.name", "Test"]);
    run(&seed, "git", &["config", "user.email", "test@example.com"]);
    fs::create_dir(seed.join("schemas")).unwrap();
    fs::write(
        seed.join("schemas/activity.schema.json"),
        include_str!("../schemas/activity.schema.json"),
    )
    .unwrap();
    fs::create_dir(seed.join(".githooks")).unwrap();
    fs::write(seed.join(".githooks/pre-commit"), "#!/bin/sh\nexit 0\n").unwrap();
    run(&seed, "git", &["add", "."]);
    run(&seed, "git", &["commit", "-m", "baseline"]);
    run(
        temp.path(),
        "git",
        &["init", "--bare", bare.to_str().unwrap()],
    );
    run(
        &seed,
        "git",
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    run(&seed, "git", &["push", "origin", "main"]);
    run(&bare, "git", &["symbolic-ref", "HEAD", "refs/heads/main"]);
    run(
        temp.path(),
        "git",
        &["clone", bare.to_str().unwrap(), clone.to_str().unwrap()],
    );
    run(&clone, "git", &["config", "user.name", "Test"]);
    run(&clone, "git", &["config", "user.email", "test@example.com"]);
    run(&clone, "git", &["config", "core.hooksPath", ".githooks"]);

    let create_input = temp.path().join("create.json");
    let config = temp.path().join("config.json");
    fs::write(
        &config,
        json!({"profile": "Timothy", "author": "T-Rogier", "drafts_dir": drafts}).to_string(),
    )
    .unwrap();
    fs::write(
        &create_input,
        json!({
            "title": "Corriger deux dépôts",
            "agent": "codex",
            "repositories": ["Rustkins-Project/RustkinsActivity"],
            "activity_type": "bugfix",
            "status": "in_progress",
            "work_item_id": null,
            "pull_requests": [],
            "related_docs": [],
            "summary": "Corriger deux dépôts. Fin : PR ouvertes et tests exécutés.",
            "journal": "- Travail commencé.",
            "blockers": "Aucun.",
            "result": "En cours."
        })
        .to_string(),
    )
    .unwrap();
    let drafts_path = drafts.to_str().unwrap();
    let creation: Value = serde_json::from_str(&cli(
        &clone,
        &[
            "--config",
            config.to_str().unwrap(),
            "prepare-create",
            "--input",
            create_input.to_str().unwrap(),
        ],
    ))
    .unwrap();
    let operation_id = creation["operation_id"].as_str().unwrap();
    let path = creation["path"].as_str().unwrap();
    let pending: Value = serde_json::from_str(&cli(
        &clone,
        &[
            "discover",
            "--drafts-dir",
            drafts_path,
            "--profile",
            "Timothy",
        ],
    ))
    .unwrap();
    assert_eq!(pending["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(pending["activities"].as_array().unwrap().len(), 0);
    cli(
        &clone,
        &[
            "--config",
            config.to_str().unwrap(),
            "publish",
            operation_id,
        ],
    );

    // A new Claude Code session sees the Codex-created activity and keeps its ID.
    let found: Value = serde_json::from_str(&cli(
        &clone,
        &[
            "discover",
            "--drafts-dir",
            drafts_path,
            "--profile",
            "Timothy",
        ],
    ))
    .unwrap();
    let from_config = Command::new(env!("CARGO_BIN_EXE_rustkins-activity"))
        .current_dir(&clone)
        .arg("--config")
        .arg(&config)
        .arg("discover")
        .output()
        .unwrap();
    assert!(
        from_config.status.success(),
        "{}",
        String::from_utf8_lossy(&from_config.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&from_config.stdout).unwrap(),
        found
    );
    let mut wrong_identity: Value =
        serde_json::from_slice(&fs::read(&create_input).unwrap()).unwrap();
    wrong_identity["author"] = json!("another-login");
    fs::write(&create_input, wrong_identity.to_string()).unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_rustkins-activity"))
        .current_dir(&clone)
        .args([
            "--config",
            config.to_str().unwrap(),
            "prepare-create",
            "--input",
            create_input.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr)
        .contains("author ne correspond pas à la configuration locale"));
    assert_eq!(found["activities"].as_array().unwrap().len(), 1);
    assert_eq!(found["activities"][0]["metadata"]["agent"], "codex");
    assert_eq!(
        found["activities"][0]["metadata"]["id"],
        creation["activity_id"]
    );

    let patch_input = temp.path().join("patch.json");
    fs::write(
        &patch_input,
        json!({
            "path": path,
            "changes": [
                {"type": "add_repository", "repository": "Rustkins-Project/RustkinsDocs"},
                {"type": "append_journal", "text": "Travail étendu au dépôt Docs."}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let patch: Value = serde_json::from_str(&cli(
        &clone,
        &[
            "--config",
            config.to_str().unwrap(),
            "prepare-patch",
            "--input",
            patch_input.to_str().unwrap(),
        ],
    ))
    .unwrap();
    cli(
        &clone,
        &[
            "publish",
            "--drafts-dir",
            drafts_path,
            patch["operation_id"].as_str().unwrap(),
        ],
    );
    let resumed: Value = serde_json::from_str(&cli(
        &clone,
        &[
            "discover",
            "--drafts-dir",
            drafts_path,
            "--profile",
            "Timothy",
        ],
    ))
    .unwrap();
    assert_eq!(resumed["activities"].as_array().unwrap().len(), 1);
    assert_eq!(
        resumed["activities"][0]["metadata"]["repositories"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
