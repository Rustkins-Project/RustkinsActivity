use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

use rustkins_activity::drafts::{ActivityStatus, Change, CreateInput, DraftState, DraftStore};
use rustkins_activity::publication::Publisher;
use tempfile::TempDir;

struct Fixture {
    _temp: TempDir,
    remote: PathBuf,
    first: PathBuf,
    second: PathBuf,
    drafts_first: PathBuf,
    drafts_second: PathBuf,
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn identity(root: &Path) {
    git(root, &["config", "user.name", "Test Developer"]);
    git(root, &["config", "user.email", "test@example.com"]);
}

fn fixture() -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let remote = temp.path().join("remote.git");
    let seed = temp.path().join("seed");
    fs::create_dir(&seed).unwrap();
    git(&seed, &["init", "--quiet", "--initial-branch=main"]);
    identity(&seed);
    fs::create_dir(seed.join("schemas")).unwrap();
    fs::write(
        seed.join("schemas/activity.schema.json"),
        include_str!("../schemas/activity.schema.json"),
    )
    .unwrap();
    fs::create_dir(seed.join("activities")).unwrap();
    fs::write(seed.join("activities/.gitkeep"), "").unwrap();
    fs::create_dir(seed.join(".githooks")).unwrap();
    fs::write(
        seed.join(".githooks/pre-commit"),
        "#!/bin/sh\n[ \"$(git config --get rustkins.test.block)\" != true ]\n",
    )
    .unwrap();
    git(&seed, &["add", "--", "schemas", "activities", ".githooks"]);
    git(
        &seed,
        &["update-index", "--chmod=+x", "--", ".githooks/pre-commit"],
    );
    git(&seed, &["commit", "--quiet", "-m", "baseline"]);
    git(
        temp.path(),
        &["init", "--bare", "--quiet", remote.to_str().unwrap()],
    );
    git(
        &seed,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&seed, &["push", "-u", "origin", "main"]);
    git(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    git(
        temp.path(),
        &[
            "clone",
            "--quiet",
            remote.to_str().unwrap(),
            first.to_str().unwrap(),
        ],
    );
    git(
        temp.path(),
        &[
            "clone",
            "--quiet",
            remote.to_str().unwrap(),
            second.to_str().unwrap(),
        ],
    );
    for clone in [&first, &second] {
        identity(clone);
        git(clone, &["config", "core.hooksPath", ".githooks"]);
    }
    let drafts_first = temp.path().join("drafts-first");
    let drafts_second = temp.path().join("drafts-second");
    Fixture {
        _temp: temp,
        remote,
        first,
        second,
        drafts_first,
        drafts_second,
    }
}

fn create(store: &DraftStore, title: &str) -> String {
    store
        .prepare_create(CreateInput {
            title: title.into(),
            profile: "Timothy".into(),
            author: "timothy".into(),
            agent: "codex".into(),
            repositories: vec!["Rustkins-Project/RustkinsActivity".into()],
            activity_type: "feature".into(),
            status: ActivityStatus::InProgress,
            work_item_id: None,
            pull_requests: vec![],
            related_docs: vec![],
            summary: "Objectif et condition de fin vérifiables.".into(),
            journal: "Travail commencé.".into(),
            blockers: "Aucun.".into(),
            result: "En cours.".into(),
        })
        .unwrap()
        .operation
        .operation_id
}

fn publisher(root: &Path, drafts: &Path) -> Publisher {
    Publisher::new(root, drafts).unwrap()
}

fn remote_contains(f: &Fixture, commit: &str) -> bool {
    let output = Command::new("git")
        .current_dir(&f.remote)
        .args(["merge-base", "--is-ancestor", commit, "main"])
        .output()
        .unwrap();
    output.status.success()
}

#[test]
fn publishes_and_reuses_one_clone_for_both_agents() {
    let f = fixture();
    let codex = publisher(&f.first, &f.drafts_first);
    let first = create(codex.store(), "Première activité");
    let first_commit = codex.publish(&first).unwrap();
    assert!(remote_contains(&f, &first_commit));
    assert_eq!(
        codex.store().load(&first).unwrap().operation.state,
        DraftState::Published
    );
    assert_eq!(codex.publish(&first).unwrap(), first_commit);

    let claude = publisher(&f.first, &f.drafts_first);
    let second = create(claude.store(), "Deuxième activité");
    let second_commit = claude.publish(&second).unwrap();
    assert!(remote_contains(&f, &second_commit));
    assert_ne!(first_commit, second_commit);
    assert!(git(&f.first, &["status", "--porcelain"]).is_empty());
}

#[test]
fn concurrent_clones_keep_different_files_and_merge_compatible_journals() {
    let f = fixture();
    let a = publisher(&f.first, &f.drafts_first);
    let b = publisher(&f.second, &f.drafts_second);
    let first = create(a.store(), "Activité partagée");
    let path = a.store().load(&first).unwrap().operation.path;
    a.publish(&first).unwrap();
    git(&f.second, &["fetch", "origin", "main"]);
    git(&f.second, &["merge", "--ff-only", "origin/main"]);
    let current = fs::read_to_string(f.second.join(&path)).unwrap();
    let patch_b = b
        .store()
        .prepare_patch(
            &path,
            &current,
            vec![Change::AppendJournal {
                text: "Depuis Claude.".into(),
            }],
        )
        .unwrap();
    let patch_a = a
        .store()
        .prepare_patch(
            &path,
            &current,
            vec![Change::AppendJournal {
                text: "Depuis Codex.".into(),
            }],
        )
        .unwrap();
    b.publish(&patch_b.operation.operation_id).unwrap();
    a.publish(&patch_a.operation.operation_id).unwrap();
    let remote_text = git(&f.remote, &["show", &format!("main:{path}")]);
    assert!(remote_text.contains("Depuis Claude."));
    assert!(remote_text.contains("Depuis Codex."));

    let other = create(a.store(), "Autre fiche");
    let second_other = create(b.store(), "Fiche distante");
    b.publish(&second_other).unwrap();
    a.publish(&other).unwrap();
    assert!(remote_contains(&f, &git(&f.first, &["rev-parse", "HEAD"])));
}

#[test]
fn conflicting_status_and_unknown_local_changes_are_preserved() {
    let f = fixture();
    let a = publisher(&f.first, &f.drafts_first);
    let b = publisher(&f.second, &f.drafts_second);
    let created = create(a.store(), "Conflit");
    let path = a.store().load(&created).unwrap().operation.path;
    a.publish(&created).unwrap();
    git(&f.second, &["fetch", "origin", "main"]);
    git(&f.second, &["merge", "--ff-only", "origin/main"]);
    let current = fs::read_to_string(f.second.join(&path)).unwrap();
    let change = |value| Change::SetStatus {
        expected: ActivityStatus::InProgress,
        value,
        reason: "Décision vérifiée.".into(),
    };
    let pause = a
        .store()
        .prepare_patch(&path, &current, vec![change(ActivityStatus::Paused)])
        .unwrap();
    let block = b
        .store()
        .prepare_patch(&path, &current, vec![change(ActivityStatus::Blocked)])
        .unwrap();
    b.publish(&block.operation.operation_id).unwrap();
    assert!(a.publish(&pause.operation.operation_id).is_err());
    assert_eq!(
        a.store()
            .load(&pause.operation.operation_id)
            .unwrap()
            .operation
            .state,
        DraftState::NeedsResolution
    );
    assert!(git(&f.first, &["status", "--porcelain"]).is_empty());

    let fresh = create(a.store(), "Ne pas écraser");
    fs::write(f.first.join("unexpected.txt"), "keep").unwrap();
    assert!(a.publish(&fresh).is_err());
    assert_eq!(
        fs::read_to_string(f.first.join("unexpected.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        a.store().load(&fresh).unwrap().operation.state,
        DraftState::Prepared
    );
}

#[test]
fn resumes_staged_work_and_known_unpushed_commit() {
    let f = fixture();
    let p = publisher(&f.first, &f.drafts_first);
    let staged = create(p.store(), "Interrompu avant commit");
    let draft = p
        .store()
        .set_state(&staged, DraftState::Publishing)
        .unwrap();
    let applied = draft.apply(None).unwrap();
    let destination = f.first.join(&applied.path);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, applied.content).unwrap();
    git(&f.first, &["add", "--", &draft.operation.path]);
    let commit = p.recover().unwrap()[0].1.clone();
    assert!(remote_contains(&f, &commit));

    let local = create(p.store(), "Commit non poussé");
    let draft = p.store().set_state(&local, DraftState::Publishing).unwrap();
    let applied = draft.apply(None).unwrap();
    let destination = f.first.join(&applied.path);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, applied.content).unwrap();
    git(&f.first, &["add", "--", &draft.operation.path]);
    let message = format!("activity: test\n\nRustkins-Activity-Operation: {local}");
    git(&f.first, &["commit", "-m", &message]);
    let recovered = p.recover().unwrap();
    assert_eq!(recovered.len(), 1);
    assert!(remote_contains(&f, &recovered[0].1));
}

#[test]
fn lock_contention_keeps_the_draft() {
    let f = fixture();
    let p = publisher(&f.first, &f.drafts_first);
    let id = create(p.store(), "Verrou");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(f.first.join(".git/rustkins-publication.lock"))
        .unwrap();
    lock.lock().unwrap();
    assert!(p.publish(&id).unwrap_err().to_string().contains("occupée"));
    assert_eq!(
        p.store().load(&id).unwrap().operation.state,
        DraftState::Prepared
    );
    lock.unlock().unwrap();
    assert!(remote_contains(&f, &p.publish(&id).unwrap()));
}

#[test]
fn rebuilds_a_known_local_commit_after_remote_advance() {
    let f = fixture();
    let a = publisher(&f.first, &f.drafts_first);
    let b = publisher(&f.second, &f.drafts_second);
    let local = create(a.store(), "Commit local à reconstruire");
    let draft = a.store().set_state(&local, DraftState::Publishing).unwrap();
    let applied = draft.apply(None).unwrap();
    let destination = f.first.join(&applied.path);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, applied.content).unwrap();
    git(&f.first, &["add", "--", &draft.operation.path]);
    let message = format!("activity: local\n\nRustkins-Activity-Operation: {local}");
    git(&f.first, &["commit", "-m", &message]);
    let obsolete = git(&f.first, &["rev-parse", "HEAD"]);

    let remote = create(b.store(), "Publication concurrente");
    let remote_commit = b.publish(&remote).unwrap();
    let rebuilt = a.recover().unwrap();
    assert_eq!(rebuilt.len(), 1);
    assert_ne!(rebuilt[0].1, obsolete);
    assert!(remote_contains(&f, &rebuilt[0].1));
    assert!(remote_contains(&f, &remote_commit));
    assert!(git(&f.first, &["status", "--porcelain"]).is_empty());
}

#[test]
fn rebuilds_compatible_patches_on_the_same_activity() {
    let f = fixture();
    let a = publisher(&f.first, &f.drafts_first);
    let b = publisher(&f.second, &f.drafts_second);
    let created = create(a.store(), "Fiche concurrente");
    let path = a.store().load(&created).unwrap().operation.path;
    a.publish(&created).unwrap();
    git(&f.second, &["fetch", "origin", "main"]);
    git(&f.second, &["merge", "--ff-only", "origin/main"]);
    let current = fs::read_to_string(f.first.join(&path)).unwrap();
    let local = a
        .store()
        .prepare_patch(
            &path,
            &current,
            vec![Change::AppendJournal {
                text: "Événement local.".into(),
            }],
        )
        .unwrap();
    let remote = b
        .store()
        .prepare_patch(
            &path,
            &current,
            vec![Change::AppendJournal {
                text: "Événement distant.".into(),
            }],
        )
        .unwrap();
    let local_id = &local.operation.operation_id;
    a.store()
        .set_state(local_id, DraftState::Publishing)
        .unwrap();
    let applied = local.apply(Some(&current)).unwrap();
    fs::write(f.first.join(&path), applied.content).unwrap();
    git(&f.first, &["add", "--", &path]);
    let message = format!("activity: local\n\nRustkins-Activity-Operation: {local_id}");
    git(&f.first, &["commit", "-m", &message]);
    b.publish(&remote.operation.operation_id).unwrap();

    let rebuilt = a.recover().unwrap();
    assert_eq!(rebuilt.len(), 1);
    let content = git(&f.remote, &["show", &format!("main:{path}")]);
    assert!(content.contains("Événement local."));
    assert!(content.contains("Événement distant."));
    assert!(remote_contains(&f, &rebuilt[0].1));
}

#[test]
fn confirms_remote_after_interruption_and_preserves_hook_failure() {
    let f = fixture();
    let p = publisher(&f.first, &f.drafts_first);
    let id = create(p.store(), "Timeout simulé après push");
    let draft = p.store().set_state(&id, DraftState::Publishing).unwrap();
    let applied = draft.apply(None).unwrap();
    let destination = f.first.join(&applied.path);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, applied.content).unwrap();
    git(&f.first, &["add", "--", &draft.operation.path]);
    let message = format!("activity: test\n\nRustkins-Activity-Operation: {id}");
    git(&f.first, &["commit", "-m", &message]);
    let commit = git(&f.first, &["rev-parse", "HEAD"]);
    git(&f.first, &["push", "origin", "HEAD:refs/heads/main"]);
    assert_eq!(p.publish(&id).unwrap(), commit);
    assert_eq!(
        p.store().load(&id).unwrap().operation.state,
        DraftState::Published
    );

    git(&f.first, &["config", "rustkins.test.block", "true"]);
    let blocked = create(p.store(), "Hook actif");
    assert!(p.publish(&blocked).is_err());
    assert_eq!(
        p.store().load(&blocked).unwrap().operation.state,
        DraftState::Prepared
    );
    assert!(git(&f.first, &["status", "--porcelain"]).is_empty());
    git(&f.first, &["config", "rustkins.test.block", "false"]);
    assert!(remote_contains(&f, &p.publish(&blocked).unwrap()));
}

#[test]
fn rejects_a_remote_marker_without_the_draft_content() {
    let f = fixture();
    let a = publisher(&f.first, &f.drafts_first);
    let id = create(a.store(), "Vérifier le marqueur");
    fs::write(f.second.join("unrelated.txt"), "other change").unwrap();
    git(&f.second, &["add", "--", "unrelated.txt"]);
    let message = format!("unrelated\n\nRustkins-Activity-Operation: {id}");
    git(&f.second, &["commit", "-m", &message]);
    git(&f.second, &["push", "origin", "HEAD:refs/heads/main"]);
    let error = a.publish(&id).unwrap_err().to_string();
    assert!(error.contains("contenu différent du brouillon"));
    assert_eq!(
        a.store().load(&id).unwrap().operation.state,
        DraftState::Prepared
    );
}

#[test]
fn refuses_to_publish_an_unrelated_local_commit() {
    let f = fixture();
    let publisher = publisher(&f.first, &f.drafts_first);
    let remote_before = git(&f.remote, &["rev-parse", "main"]);
    fs::write(f.first.join("README.md"), "unreviewed structural change").unwrap();
    git(&f.first, &["add", "--", "README.md"]);
    git(&f.first, &["commit", "-m", "local structural change"]);
    let local = git(&f.first, &["rev-parse", "HEAD"]);
    let id = create(publisher.store(), "Publication isolée");

    let error = publisher.publish(&id).unwrap_err().to_string();
    assert!(error.contains("commit local inconnu"));
    assert_eq!(git(&f.first, &["rev-parse", "HEAD"]), local);
    assert_eq!(git(&f.remote, &["rev-parse", "main"]), remote_before);
    assert_eq!(
        publisher.store().load(&id).unwrap().operation.state,
        DraftState::Prepared
    );
}

#[test]
fn push_rejection_without_remote_advance_remains_retryable() {
    let f = fixture();
    let publisher = publisher(&f.first, &f.drafts_first);
    let id = create(publisher.store(), "Push temporairement refusé");
    let remote_before = git(&f.remote, &["rev-parse", "main"]);
    let hook = f.remote.join("hooks/pre-receive");
    fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&hook).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&hook, permissions).unwrap();
    }

    let error = publisher.publish(&id).unwrap_err().to_string();
    assert!(error.contains("push non confirmé"));
    assert_eq!(
        publisher.store().load(&id).unwrap().operation.state,
        DraftState::CommittedLocal
    );
    assert_eq!(git(&f.remote, &["rev-parse", "main"]), remote_before);
    let local_commit = git(&f.first, &["rev-parse", "HEAD"]);
    fs::remove_file(hook).unwrap();
    assert_eq!(publisher.publish(&id).unwrap(), local_commit);
    assert!(remote_contains(&f, &local_commit));
}

#[test]
fn refuses_a_known_operation_commit_on_top_of_unknown_local_history() {
    let f = fixture();
    let publisher = publisher(&f.first, &f.drafts_first);
    let id = create(publisher.store(), "Historique local inconnu");
    fs::write(f.first.join("README.md"), "unreviewed structural change").unwrap();
    git(&f.first, &["add", "--", "README.md"]);
    git(&f.first, &["commit", "-m", "local structural change"]);
    let draft = publisher
        .store()
        .set_state(&id, DraftState::Publishing)
        .unwrap();
    let applied = draft.apply(None).unwrap();
    let destination = f.first.join(&applied.path);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, applied.content).unwrap();
    git(&f.first, &["add", "--", &draft.operation.path]);
    let message = format!("activity: local\n\nRustkins-Activity-Operation: {id}");
    git(&f.first, &["commit", "-m", &message]);
    let remote_before = git(&f.remote, &["rev-parse", "main"]);

    assert!(publisher
        .publish(&id)
        .unwrap_err()
        .to_string()
        .contains("commit local inconnu"));
    assert_eq!(git(&f.remote, &["rev-parse", "main"]), remote_before);
    assert_eq!(
        publisher.store().load(&id).unwrap().operation.state,
        DraftState::CommittedLocal
    );
}
