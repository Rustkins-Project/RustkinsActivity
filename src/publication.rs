//! A single-clone Git transaction shared by all local agents. Drafts remain outside
//! the clone; only a confirmed commit on origin/main is a publication.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::NamedTempFile;

use crate::drafts::{git_blob_sha, Draft, DraftError, DraftState, DraftStore};
use crate::repository::validate_repository;

const MAX_PUSH_ATTEMPTS: usize = 3;
const LOCK_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub enum PublishError {
    Git(String),
    Draft(DraftError),
    Unsafe(String),
    Busy,
}

impl std::fmt::Display for PublishError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Git(message) | Self::Unsafe(message) => f.write_str(message),
            Self::Draft(error) => error.fmt(f),
            Self::Busy => f.write_str("transaction de publication occupée ; réessayer"),
        }
    }
}

impl std::error::Error for PublishError {}

impl From<DraftError> for PublishError {
    fn from(value: DraftError) -> Self {
        Self::Draft(value)
    }
}

type Result<T> = std::result::Result<T, PublishError>;

pub struct Publisher {
    root: PathBuf,
    store: DraftStore,
    lock_path: PathBuf,
}

impl Publisher {
    pub fn new(root: &Path, drafts_root: &Path) -> Result<Self> {
        let root = fs::canonicalize(root).map_err(|e| PublishError::Unsafe(e.to_string()))?;
        let git_dir = git(&root, &["rev-parse", "--absolute-git-dir"])?;
        let git_dir = PathBuf::from(git_dir.trim());
        let top = git(&root, &["rev-parse", "--show-toplevel"])?;
        if fs::canonicalize(top.trim()).map_err(|e| PublishError::Unsafe(e.to_string()))? != root {
            return Err(PublishError::Unsafe(
                "utiliser la racine du clone partagé".into(),
            ));
        }
        if !git_dir.join("HEAD").is_file() {
            return Err(PublishError::Unsafe("répertoire Git invalide".into()));
        }
        let store = DraftStore::new(drafts_root, &root)?;
        Ok(Self {
            root,
            store,
            lock_path: git_dir.join("rustkins-publication.lock"),
        })
    }

    pub fn store(&self) -> &DraftStore {
        &self.store
    }

    /// Publishes one operation. Any interrupted transaction in this clone is
    /// recovered first. Both agents must use this publisher and draft directory.
    pub fn publish(&self, operation_id: &str) -> Result<String> {
        self.store.load(operation_id)?;
        let _lock = self.lock()?;
        self.preflight()?;
        for pending in self.store.list()? {
            if pending.operation.operation_id != operation_id
                && matches!(
                    pending.operation.state,
                    DraftState::Publishing | DraftState::CommittedLocal
                )
            {
                self.publish_one(&pending.operation.operation_id)?;
            }
        }
        self.publish_one(operation_id)
    }

    /// Retries all unfinished operations, in stable order. A conflict stops the
    /// sequence so that no later draft can hide an unresolved local transaction.
    pub fn recover(&self) -> Result<Vec<(String, String)>> {
        let _lock = self.lock()?;
        self.preflight()?;
        let mut published = Vec::new();
        for draft in self.store.list()? {
            if matches!(
                draft.operation.state,
                DraftState::Publishing | DraftState::CommittedLocal
            ) {
                let id = draft.operation.operation_id;
                let commit = self.publish_one(&id)?;
                published.push((id, commit));
            }
        }
        Ok(published)
    }

    fn lock(&self) -> Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock_path)
            .map_err(|e| PublishError::Unsafe(format!("verrou local : {e}")))?;
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(std::fs::TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        return Err(PublishError::Busy);
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Err(error) => return Err(PublishError::Unsafe(format!("verrou local : {error}"))),
            }
        }
    }

    fn preflight(&self) -> Result<()> {
        if git(&self.root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?.trim() != "main" {
            return Err(PublishError::Unsafe(
                "le clone partagé doit être sur main".into(),
            ));
        }
        if self.root.join(".githooks/pre-commit").is_file()
            && git(&self.root, &["config", "--get", "core.hooksPath"])
                .map(|value| value.trim() == ".githooks")
                .unwrap_or(false)
        {
            // The hook is intentionally active for the commit below.
        } else {
            return Err(PublishError::Unsafe(
                "activer le hook pre-commit avec `rustkins-activity setup`".into(),
            ));
        }
        for state in ["MERGE_HEAD", "REBASE_HEAD", "CHERRY_PICK_HEAD"] {
            if git_ok(&self.root, &["rev-parse", "--verify", "--quiet", state])? {
                return Err(PublishError::Unsafe(format!(
                    "opération Git {state} en cours"
                )));
            }
        }
        if git(&self.root, &["config", "--get", "user.name"])?
            .trim()
            .is_empty()
            || git(&self.root, &["config", "--get", "user.email"])?
                .trim()
                .is_empty()
        {
            return Err(PublishError::Unsafe(
                "identité Git user.name/user.email manquante".into(),
            ));
        }
        Ok(())
    }

    fn publish_one(&self, id: &str) -> Result<String> {
        let draft = self.store.load(id)?;
        if draft.operation.state == DraftState::NeedsResolution {
            return Err(PublishError::Unsafe(format!(
                "opération {id} à résoudre avant publication"
            )));
        }
        // Fetch updates Git metadata, so first prove that the working tree is
        // clean or contains only this interrupted operation's exact candidate.
        if draft.operation.state == DraftState::Publishing
            && self.commit_operation(&self.head()?)?.as_deref() != Some(id)
        {
            self.recover_owned_worktree(&draft)?;
        } else {
            self.require_clean()?;
        }
        self.fetch()?;
        if let Some(commit) = self.remote_commit(id)? {
            self.require_clean()?;
            if !git_ok(
                &self.root,
                &["merge-base", "--is-ancestor", "HEAD", "origin/main"],
            )? {
                return Err(PublishError::Unsafe(
                    "commit local divergent à résoudre avant confirmation".into(),
                ));
            }
            if draft.operation.state == DraftState::Publishing
                && self.commit_operation(&self.head()?)?.as_deref() == Some(id)
            {
                self.store.set_state(id, DraftState::CommittedLocal)?;
            }
            self.store.set_state(id, DraftState::Published)?;
            return Ok(commit);
        }
        if draft.operation.state == DraftState::Published {
            return Err(PublishError::Unsafe(format!(
                "opération {id} marquée publiée mais absente de origin/main"
            )));
        }

        let head = self.head()?;
        if self.commit_operation(&head)? == Some(id.to_owned()) {
            self.require_clean()?;
            self.verify_commit(&head, &draft)?;
            self.store.set_state(id, DraftState::CommittedLocal)?;
        } else {
            self.fast_forward()?;
            self.store.set_state(id, DraftState::Publishing)?;
            self.make_commit(&draft)?;
            self.store.set_state(id, DraftState::CommittedLocal)?;
        }

        for attempt in 0..MAX_PUSH_ATTEMPTS {
            let parent = git(&self.root, &["rev-parse", "HEAD^"])?;
            if !git_ok(
                &self.root,
                &["merge-base", "--is-ancestor", parent.trim(), "origin/main"],
            )? {
                return Err(PublishError::Unsafe(
                    "commit local inconnu sous la publication : arrêt avant push".into(),
                ));
            }
            let push = git(&self.root, &["push", "origin", "HEAD:refs/heads/main"]);
            // Even a failed push may have reached the server before a timeout.
            self.fetch()?;
            if let Some(commit) = self.remote_commit(id)? {
                self.store.set_state(id, DraftState::Published)?;
                return Ok(commit);
            }
            let remote = self.remote_head()?;
            let local = self.head()?;
            if git_ok(
                &self.root,
                &["merge-base", "--is-ancestor", &remote, &local],
            )? {
                return Err(PublishError::Git(format!(
                    "push non confirmé pour {id} : {}",
                    push.err()
                        .map_or_else(|| "commit absent du distant".to_owned(), |e| e.to_string())
                )));
            }
            if attempt + 1 == MAX_PUSH_ATTEMPTS {
                self.store.set_state(id, DraftState::NeedsResolution)?;
                return Err(PublishError::Unsafe(format!(
                    "publication concurrente : {MAX_PUSH_ATTEMPTS} tentatives épuisées pour {id}"
                )));
            }
            self.rebuild(&draft, &local)?;
            self.store.set_state(id, DraftState::Publishing)?;
            self.make_commit(&draft)?;
            self.store.set_state(id, DraftState::CommittedLocal)?;
        }
        unreachable!()
    }

    fn make_commit(&self, draft: &Draft) -> Result<()> {
        self.preflight()?;
        let path = &draft.operation.path;
        let current = self.head_file(path)?;
        let base_changed = match (&draft.operation.base, &current) {
            (Some(base), Some(content)) => git_blob_sha(content.as_bytes())? != base.blob_sha,
            _ => false,
        };
        let applied = match draft.apply(current.as_deref()) {
            Ok(applied) => applied,
            Err(DraftError::Conflict(message)) => {
                self.store
                    .set_state(&draft.operation.operation_id, DraftState::NeedsResolution)?;
                let detail = if base_changed {
                    format!("version distante modifiée ; {message}")
                } else {
                    message
                };
                return Err(PublishError::Draft(DraftError::Conflict(detail)));
            }
            Err(error) => return Err(error.into()),
        };
        if !applied.changed {
            self.store
                .set_state(&draft.operation.operation_id, DraftState::NeedsResolution)?;
            return Err(PublishError::Unsafe(
                "contenu déjà présent sans commit portant l'ID d'opération".into(),
            ));
        }
        let destination = self.root.join(path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|e| PublishError::Unsafe(e.to_string()))?;
        }
        let mut temporary = NamedTempFile::new_in(
            self.lock_path
                .parent()
                .expect("verrou dans le répertoire Git"),
        )
        .map_err(|e| PublishError::Unsafe(format!("écriture temporaire {path} : {e}")))?;
        temporary
            .write_all(applied.content.as_bytes())
            .and_then(|_| temporary.as_file().sync_all())
            .map_err(|e| PublishError::Unsafe(format!("écriture {path} : {e}")))?;
        temporary
            .persist(&destination)
            .map_err(|e| PublishError::Unsafe(format!("installation {path} : {e}")))?;
        git(&self.root, &["add", "--", path])?;
        if let Err(error) = validate_repository(&self.root, true) {
            self.restore_owned(&self.store.load(&draft.operation.operation_id)?)?;
            self.store
                .set_state(&draft.operation.operation_id, DraftState::Prepared)?;
            return Err(PublishError::Unsafe(format!("validation : {error}")));
        }
        let message = format!(
            "activity: publish {}\n\nRustkins-Activity-Operation: {}",
            draft.operation.activity_id, draft.operation.operation_id
        );
        if let Err(error) = git(&self.root, &["commit", "-m", &message]) {
            self.restore_owned(&self.store.load(&draft.operation.operation_id)?)?;
            self.store
                .set_state(&draft.operation.operation_id, DraftState::Prepared)?;
            return Err(error);
        }
        Ok(())
    }

    fn rebuild(&self, draft: &Draft, local: &str) -> Result<()> {
        self.require_clean()?;
        if self.commit_operation(local)?.as_deref() != Some(&draft.operation.operation_id) {
            return Err(PublishError::Unsafe(
                "commit local inconnu : arrêt sans reset".into(),
            ));
        }
        let changed = git(
            &self.root,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", local],
        )?;
        if changed.trim() != draft.operation.path {
            return Err(PublishError::Unsafe(
                "commit local contient d'autres fichiers".into(),
            ));
        }
        let parent = git(&self.root, &["rev-parse", "HEAD^"])?;
        if !git_ok(
            &self.root,
            &["merge-base", "--is-ancestor", parent.trim(), "origin/main"],
        )? {
            return Err(PublishError::Unsafe("historique distant divergent".into()));
        }
        self.store
            .set_state(&draft.operation.operation_id, DraftState::Publishing)?;
        git(&self.root, &["reset", "--soft", "HEAD^"])?;
        self.restore_owned(draft)?;
        self.fast_forward()
    }

    fn recover_owned_worktree(&self, draft: &Draft) -> Result<()> {
        if self.status()?.is_empty() {
            return Ok(());
        }
        if draft.operation.state != DraftState::Publishing {
            return Err(PublishError::Unsafe(
                "modifications locales inconnues ; arrêt sans écrasement".into(),
            ));
        }
        self.restore_owned(draft)
    }

    fn restore_owned(&self, draft: &Draft) -> Result<()> {
        let path = &draft.operation.path;
        let status = self.status()?;
        if status.is_empty() {
            return Ok(());
        }
        if status.len() != 1 || status[0].1 != *path || status[0].0.contains('R') {
            return Err(PublishError::Unsafe(
                "modifications locales inconnues ; arrêt sans écrasement".into(),
            ));
        }
        let expected = draft.apply(self.head_file(path)?.as_deref())?.content;
        let actual = fs::read_to_string(self.root.join(path))
            .map_err(|e| PublishError::Unsafe(format!("{path} : {e}")))?;
        if actual != expected {
            return Err(PublishError::Unsafe(
                "fichier local différent de la tentative connue ; arrêt sans écrasement".into(),
            ));
        }
        if status[0].0 != "??" {
            let indexed = git(&self.root, &["show", &format!(":{path}")])?;
            let previous = self.head_file(path)?.unwrap_or_default();
            if indexed != expected && indexed != previous {
                return Err(PublishError::Unsafe("index local inconnu ; arrêt".into()));
            }
        }
        if self.head_file(path)?.is_some() {
            git(
                &self.root,
                &[
                    "restore",
                    "--source=HEAD",
                    "--staged",
                    "--worktree",
                    "--",
                    path,
                ],
            )?;
        } else {
            git(
                &self.root,
                &["rm", "--cached", "--ignore-unmatch", "--", path],
            )?;
            fs::remove_file(self.root.join(path))
                .map_err(|e| PublishError::Unsafe(format!("{path} : {e}")))?;
        }
        self.require_clean()
    }

    fn status(&self) -> Result<Vec<(String, String)>> {
        let raw = git_bytes(
            &self.root,
            &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        )?;
        let mut entries = Vec::new();
        for entry in raw
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
        {
            if entry.len() < 4 {
                return Err(PublishError::Unsafe("état Git illisible".into()));
            }
            let code = String::from_utf8_lossy(&entry[..2]).into_owned();
            let path = String::from_utf8(entry[3..].to_vec())
                .map_err(|_| PublishError::Unsafe("chemin Git non UTF-8".into()))?;
            entries.push((code, path));
        }
        Ok(entries)
    }

    fn require_clean(&self) -> Result<()> {
        if self.status()?.is_empty() {
            Ok(())
        } else {
            Err(PublishError::Unsafe(
                "modifications locales inconnues ; arrêt sans écrasement".into(),
            ))
        }
    }

    fn fetch(&self) -> Result<()> {
        git(
            &self.root,
            &[
                "fetch",
                "origin",
                "+refs/heads/main:refs/remotes/origin/main",
            ],
        )?;
        Ok(())
    }

    fn fast_forward(&self) -> Result<()> {
        self.require_clean()?;
        if !git_ok(
            &self.root,
            &["merge-base", "--is-ancestor", "HEAD", "origin/main"],
        )? {
            return Err(PublishError::Unsafe(
                "commit local inconnu : arrêt avant publication".into(),
            ));
        }
        git(&self.root, &["merge", "--ff-only", "origin/main"])?;
        Ok(())
    }

    fn head(&self) -> Result<String> {
        Ok(git(&self.root, &["rev-parse", "HEAD"])?.trim().to_owned())
    }

    fn remote_head(&self) -> Result<String> {
        Ok(git(&self.root, &["rev-parse", "origin/main"])?
            .trim()
            .to_owned())
    }

    fn head_file(&self, path: &str) -> Result<Option<String>> {
        self.tree_file("HEAD", path)
    }

    fn tree_file(&self, commit: &str, path: &str) -> Result<Option<String>> {
        let spec = format!("{commit}:{path}");
        if git(&self.root, &["ls-tree", "--name-only", commit, "--", path])?
            .trim()
            .is_empty()
        {
            return Ok(None);
        }
        Ok(Some(git(&self.root, &["show", &spec])?))
    }

    fn commit_operation(&self, commit: &str) -> Result<Option<String>> {
        let message = git(&self.root, &["log", "-1", "--format=%B", commit])?;
        Ok(message
            .lines()
            .find_map(|line| line.strip_prefix("Rustkins-Activity-Operation: "))
            .map(str::to_owned))
    }

    fn remote_commit(&self, id: &str) -> Result<Option<String>> {
        let matches = git(
            &self.root,
            &["log", "origin/main", "--format=%H", "--grep", id],
        )?;
        for commit in matches.lines() {
            if self.commit_operation(commit)?.as_deref() == Some(id) {
                self.verify_commit(commit, &self.store.load(id)?)?;
                return Ok(Some(commit.to_owned()));
            }
        }
        Ok(None)
    }

    fn verify_commit(&self, commit: &str, draft: &Draft) -> Result<()> {
        let path = &draft.operation.path;
        let parents = git(&self.root, &["rev-list", "--parents", "-n", "1", commit])?;
        let parts: Vec<_> = parents.split_whitespace().collect();
        if parts.len() != 2 {
            return Err(PublishError::Unsafe(format!(
                "commit {commit} avec ID d'opération mais parents inattendus"
            )));
        }
        let changed = git(
            &self.root,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", commit],
        )?;
        let expected = draft
            .apply(self.tree_file(parts[1], path)?.as_deref())?
            .content;
        if changed.trim() != path || self.tree_file(commit, path)?.as_deref() != Some(&expected) {
            return Err(PublishError::Unsafe(format!(
                "commit {commit} avec ID d'opération mais contenu différent du brouillon"
            )));
        }
        Ok(())
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    String::from_utf8(git_bytes(root, args)?)
        .map_err(|e| PublishError::Git(format!("sortie Git non UTF-8 : {e}")))
}

fn git_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| PublishError::Git(format!("git {} : {e}", args.join(" "))))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(PublishError::Git(format!(
            "git {} : {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

fn git_ok(root: &Path, args: &[&str]) -> Result<bool> {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|e| PublishError::Git(e.to_string()))?;
    match status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(PublishError::Git(format!(
            "git {} a échoué",
            args.join(" ")
        ))),
    }
}
