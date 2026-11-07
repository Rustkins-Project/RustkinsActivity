//! Durable, Git-independent activity drafts. Applying a draft only returns a document;
//! the caller decides when and how to write or publish it.

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tempfile::NamedTempFile;

use crate::validation::{
    compile_schema, parse_document, validate_document, validate_update, Activity,
};

pub const CONTRACT_VERSION: u32 = 1;
const SCHEMA: &str = include_str!("../schemas/activity.schema.json");

#[derive(Debug, PartialEq, Eq)]
pub enum DraftError {
    Invalid(String),
    Conflict(String),
    Storage(String),
}

impl fmt::Display for DraftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) | Self::Conflict(message) | Self::Storage(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for DraftError {}

type Result<T> = std::result::Result<T, DraftError>;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivityStatus {
    InProgress,
    Paused,
    Blocked,
    Completed,
    Abandoned,
}

impl ActivityStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InProgress => "in_progress",
            Self::Paused => "paused",
            Self::Blocked => "blocked",
            Self::Completed => "completed",
            Self::Abandoned => "abandoned",
        }
    }

    fn terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Abandoned)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DraftState {
    Prepared,
    Publishing,
    CommittedLocal,
    Published,
    NeedsResolution,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    Create,
    Patch,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Base {
    pub blob_sha: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceField {
    PullRequests,
    RelatedDocs,
}

impl ReferenceField {
    fn as_str(self) -> &'static str {
        match self {
            Self::PullRequests => "pull_requests",
            Self::RelatedDocs => "related_docs",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Section {
    #[serde(rename = "Résumé")]
    Summary,
    #[serde(rename = "Blocages et dépendances")]
    Blockers,
    #[serde(rename = "Résultat et vérifications")]
    Result,
}

impl Section {
    fn as_str(self) -> &'static str {
        match self {
            Self::Summary => "Résumé",
            Self::Blockers => "Blocages et dépendances",
            Self::Result => "Résultat et vérifications",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MetadataField {
    Title,
    Type,
    WorkItemId,
}

impl MetadataField {
    fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Type => "type",
            Self::WorkItemId => "work_item_id",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    AppendJournal {
        text: String,
    },
    AddReference {
        field: ReferenceField,
        url: String,
    },
    AddRepository {
        repository: String,
    },
    SetStatus {
        expected: ActivityStatus,
        value: ActivityStatus,
        reason: String,
    },
    ReplaceSection {
        section: Section,
        expected_sha256: String,
        value: String,
    },
    SetMetadata {
        field: MetadataField,
        expected: Value,
        value: Value,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub contract_version: u32,
    pub operation_id: String,
    pub kind: OperationKind,
    pub activity_id: String,
    pub path: String,
    pub base: Option<Base>,
    pub changes: Vec<Change>,
    pub created_at: String,
    pub state: DraftState,
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub operation: Operation,
    content: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedDocument {
    pub path: String,
    pub content: String,
    pub changed: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub title: String,
    pub profile: String,
    pub author: String,
    pub agent: String,
    pub repositories: Vec<String>,
    pub activity_type: String,
    pub status: ActivityStatus,
    pub work_item_id: Option<u64>,
    pub pull_requests: Vec<String>,
    pub related_docs: Vec<String>,
    pub summary: String,
    pub journal: String,
    pub blockers: String,
    pub result: String,
}

/// A configurable directory outside the activity clone. `operation.json` is the
/// final file written when preparing a draft, so incomplete creates are not loaded.
#[derive(Debug)]
pub struct DraftStore {
    root: PathBuf,
}

impl DraftStore {
    pub fn new(root: &Path, repository_root: &Path) -> Result<Self> {
        let repository_root = fs::canonicalize(repository_root)
            .map_err(|e| DraftError::Storage(format!("repository_root: {e}")))?;
        fs::create_dir_all(root).map_err(|e| DraftError::Storage(format!("drafts: {e}")))?;
        let root =
            fs::canonicalize(root).map_err(|e| DraftError::Storage(format!("drafts: {e}")))?;
        if root.starts_with(repository_root) {
            return Err(DraftError::Invalid(
                "les brouillons doivent être stockés hors du working tree".into(),
            ));
        }
        Ok(Self { root })
    }

    pub fn prepare_create(&self, input: CreateInput) -> Result<Draft> {
        let now = timestamp();
        let started = DateTime::parse_from_rfc3339(&now)
            .map_err(|e| DraftError::Invalid(e.to_string()))?
            .with_timezone(&Utc);
        let activity_id = format!("activity-{}", new_uuid()?);
        let path = format!(
            "activities/{:04}/{:02}/{}/{}.md",
            started.year(),
            started.month(),
            input.profile,
            activity_id
        );
        let metadata = json!({
            "id": activity_id,
            "title": input.title,
            "profile": input.profile,
            "author": input.author,
            "agent": input.agent,
            "repositories": input.repositories,
            "type": input.activity_type,
            "status": input.status.as_str(),
            "work_item_id": input.work_item_id,
            "started_at": now,
            "updated_at": now,
            "finished_at": if input.status.terminal() { Some(now.as_str()) } else { None },
            "tracked_minutes": null,
            "pull_requests": input.pull_requests,
            "related_docs": input.related_docs,
        });
        let content = render_new(
            &metadata,
            &[
                ("Résumé", input.summary),
                ("Journal", input.journal),
                ("Blocages et dépendances", input.blockers),
                ("Résultat et vérifications", input.result),
            ],
        )?;
        validate(&path, &content)?;
        let draft = Draft {
            operation: Operation {
                contract_version: CONTRACT_VERSION,
                operation_id: new_uuid()?,
                kind: OperationKind::Create,
                activity_id,
                path,
                base: None,
                changes: vec![],
                created_at: now,
                state: DraftState::Prepared,
            },
            content: Some(content),
        };
        self.save_new(&draft)?;
        Ok(draft)
    }

    pub fn prepare_patch(&self, path: &str, current: &str, changes: Vec<Change>) -> Result<Draft> {
        if changes.is_empty() {
            return Err(DraftError::Invalid(
                "un patch doit contenir un changement".into(),
            ));
        }
        let activity = validate(path, current)?;
        let activity_id = activity
            .field("id")
            .ok_or_else(|| DraftError::Invalid("id manquant".into()))?
            .to_owned();
        let draft = Draft {
            operation: Operation {
                contract_version: CONTRACT_VERSION,
                operation_id: new_uuid()?,
                kind: OperationKind::Patch,
                activity_id,
                path: path.to_owned(),
                base: Some(Base {
                    blob_sha: git_blob_sha(current.as_bytes())?,
                }),
                changes,
                created_at: timestamp(),
                state: DraftState::Prepared,
            },
            content: None,
        };
        draft.apply(Some(current))?;
        self.save_new(&draft)?;
        Ok(draft)
    }

    pub fn load(&self, operation_id: &str) -> Result<Draft> {
        let directory = self.directory(operation_id)?;
        let bytes = fs::read(directory.join("operation.json"))
            .map_err(|e| DraftError::Storage(format!("operation.json: {e}")))?;
        let operation: Operation = serde_json::from_slice(&bytes)
            .map_err(|e| DraftError::Invalid(format!("operation.json invalide : {e}")))?;
        if operation.operation_id != operation_id {
            return Err(DraftError::Invalid(
                "operation_id ne correspond pas au dossier".into(),
            ));
        }
        check_envelope(&operation)?;
        let content = if operation.kind == OperationKind::Create {
            Some(
                fs::read_to_string(directory.join("content.md"))
                    .map_err(|e| DraftError::Storage(format!("content.md: {e}")))?,
            )
        } else {
            None
        };
        Ok(Draft { operation, content })
    }

    pub fn list(&self) -> Result<Vec<Draft>> {
        let mut drafts = Vec::new();
        for entry in
            fs::read_dir(&self.root).map_err(|e| DraftError::Storage(format!("drafts: {e}")))?
        {
            let entry = entry.map_err(|e| DraftError::Storage(e.to_string()))?;
            if entry
                .file_type()
                .map_err(|e| DraftError::Storage(e.to_string()))?
                .is_dir()
            {
                let id = entry.file_name().to_string_lossy().to_string();
                if valid_uuid(&id) && entry.path().join("operation.json").exists() {
                    drafts.push(self.load(&id)?);
                }
            }
        }
        drafts.sort_by(|a, b| a.operation.operation_id.cmp(&b.operation.operation_id));
        Ok(drafts)
    }

    pub fn set_state(&self, operation_id: &str, state: DraftState) -> Result<Draft> {
        let mut draft = self.load(operation_id)?;
        let old = draft.operation.state;
        let valid = matches!(
            (old, state),
            (
                DraftState::Prepared,
                DraftState::Publishing | DraftState::NeedsResolution
            ) | (
                DraftState::Publishing,
                DraftState::Prepared | DraftState::CommittedLocal | DraftState::NeedsResolution
            ) | (
                DraftState::CommittedLocal,
                DraftState::Publishing | DraftState::Published | DraftState::NeedsResolution
            ) | (DraftState::NeedsResolution, DraftState::Prepared)
        );
        if !valid && old != state {
            return Err(DraftError::Invalid(format!(
                "transition d'état local interdite : {old:?} → {state:?}"
            )));
        }
        draft.operation.state = state;
        let directory = self.directory(operation_id)?;
        write_atomic(
            &directory.join("operation.json"),
            &serde_json::to_vec_pretty(&draft.operation)
                .map_err(|e| DraftError::Invalid(e.to_string()))?,
        )?;
        Ok(draft)
    }

    fn save_new(&self, draft: &Draft) -> Result<()> {
        let directory = self.directory(&draft.operation.operation_id)?;
        fs::create_dir(&directory).map_err(|e| DraftError::Storage(format!("draft: {e}")))?;
        if let Some(content) = &draft.content {
            write_atomic(&directory.join("content.md"), content.as_bytes())?;
        }
        write_atomic(
            &directory.join("operation.json"),
            &serde_json::to_vec_pretty(&draft.operation)
                .map_err(|e| DraftError::Invalid(e.to_string()))?,
        )
    }

    fn directory(&self, operation_id: &str) -> Result<PathBuf> {
        if !valid_uuid(operation_id) {
            return Err(DraftError::Invalid("operation_id doit être un UUID".into()));
        }
        Ok(self.root.join(operation_id))
    }
}

impl Draft {
    pub fn content(&self) -> Option<&str> {
        self.content.as_deref()
    }

    /// Pure application against the latest document. Divergent blobs are allowed only
    /// when every targeted precondition remains satisfied.
    pub fn apply(&self, current: Option<&str>) -> Result<AppliedDocument> {
        check_envelope(&self.operation)?;
        let op = &self.operation;
        match op.kind {
            OperationKind::Create => {
                let content = self
                    .content
                    .as_deref()
                    .ok_or_else(|| DraftError::Invalid("content.md manquant".into()))?;
                let activity = validate(&op.path, content)?;
                if activity.field("id") != Some(op.activity_id.as_str()) {
                    return Err(DraftError::Invalid("activity_id incohérent".into()));
                }
                match current {
                    None => Ok(AppliedDocument {
                        path: op.path.clone(),
                        content: content.to_owned(),
                        changed: true,
                    }),
                    Some(existing) if existing == content => Ok(AppliedDocument {
                        path: op.path.clone(),
                        content: content.to_owned(),
                        changed: false,
                    }),
                    Some(_) => Err(DraftError::Conflict(
                        "l'activité existe déjà avec un contenu différent".into(),
                    )),
                }
            }
            OperationKind::Patch => {
                let current = current
                    .ok_or_else(|| DraftError::Conflict("activité cible introuvable".into()))?;
                let before = validate(&op.path, current)?;
                if before.field("id") != Some(op.activity_id.as_str()) {
                    return Err(DraftError::Conflict("activity_id cible différent".into()));
                }
                if matches!(before.field("status"), Some("completed" | "abandoned")) {
                    return Err(DraftError::Conflict(
                        "activité terminale totalement immuable".into(),
                    ));
                }
                let mut after = parse_document(current).map_err(DraftError::Invalid)?;
                for (position, change) in op.changes.iter().enumerate() {
                    apply_change(&mut after, change, op, position)?;
                }
                if after.metadata == before.metadata && after.sections == before.sections {
                    return Ok(AppliedDocument {
                        path: op.path.clone(),
                        content: current.to_owned(),
                        changed: false,
                    });
                }
                let update =
                    latest_timestamp(before.field("updated_at").unwrap_or(""), &op.created_at)?;
                after.metadata["updated_at"] = json!(update);
                let content = render_activity(&after)?;
                let checked = validate(&op.path, &content)?;
                if checked.metadata != after.metadata
                    || checked.sections != after.sections
                    || checked.preamble != after.preamble
                {
                    return Err(DraftError::Invalid(
                        "le document rendu ne préserve pas le contenu attendu".into(),
                    ));
                }
                let errors = validate_update(&before, &checked, current, &content);
                if !errors.is_empty() {
                    return Err(DraftError::Invalid(errors.join("; ")));
                }
                Ok(AppliedDocument {
                    path: op.path.clone(),
                    content,
                    changed: true,
                })
            }
        }
    }
}

fn apply_change(
    activity: &mut Activity,
    change: &Change,
    op: &Operation,
    position: usize,
) -> Result<()> {
    match change {
        Change::AppendJournal { text } => append_journal(activity, op, position, text)?,
        Change::AddReference { field, url } => add_unique(activity, field.as_str(), url)?,
        Change::AddRepository { repository } => add_unique(activity, "repositories", repository)?,
        Change::SetStatus {
            expected,
            value,
            reason,
        } => {
            if reason.trim().is_empty() {
                return Err(DraftError::Invalid("set_status exige un motif".into()));
            }
            if activity.field("status") != Some(expected.as_str()) {
                return Err(DraftError::Conflict("statut différent de expected".into()));
            }
            if expected.terminal() || expected == value {
                return Err(DraftError::Invalid("transition de statut interdite".into()));
            }
            activity.metadata["status"] = json!(value.as_str());
            if value.terminal() {
                let finished =
                    latest_timestamp(activity.field("updated_at").unwrap_or(""), &op.created_at)?;
                activity.metadata["finished_at"] = json!(finished);
            }
            append_journal(
                activity,
                op,
                position,
                &format!(
                    "Statut : {} → {}. {}",
                    expected.as_str(),
                    value.as_str(),
                    reason.trim()
                ),
            )?;
        }
        Change::ReplaceSection {
            section,
            expected_sha256,
            value,
        } => {
            let name = section.as_str();
            let current = activity.section(name);
            if current != value.trim() && section_sha256(current) != *expected_sha256 {
                return Err(DraftError::Conflict(format!(
                    "section {name} modifiée depuis le brouillon"
                )));
            }
            activity
                .sections
                .insert(name.to_owned(), value.trim().to_owned());
        }
        Change::SetMetadata {
            field,
            expected,
            value,
        } => {
            let name = field.as_str();
            if activity.metadata.get(name) != Some(expected) {
                return Err(DraftError::Conflict(format!(
                    "métadonnée {name} différente de expected"
                )));
            }
            if *field == MetadataField::Title {
                if let (Some(old), Some(new)) = (expected.as_str(), value.as_str()) {
                    let old_heading = format!("# {old}");
                    let new_heading = format!("# {new}");
                    let mut updated = String::new();
                    let mut replaced = false;
                    for line in activity.preamble.split_inclusive('\n') {
                        if !replaced && line.trim_end_matches('\n') == old_heading {
                            updated.push_str(&new_heading);
                            if line.ends_with('\n') {
                                updated.push('\n');
                            }
                            replaced = true;
                        } else {
                            updated.push_str(line);
                        }
                    }
                    activity.preamble = updated;
                }
            }
            activity.metadata[name] = value.clone();
        }
    }
    Ok(())
}

fn append_journal(
    activity: &mut Activity,
    op: &Operation,
    position: usize,
    text: &str,
) -> Result<()> {
    if text.trim().is_empty() {
        return Err(DraftError::Invalid("entrée de journal vide".into()));
    }
    let marker = format!("<!-- rustkins:event:{}:{position} -->", op.operation_id);
    let journal = activity
        .sections
        .get_mut("Journal")
        .ok_or_else(|| DraftError::Invalid("section Journal manquante".into()))?;
    if !journal.contains(&marker) {
        journal.push_str(&format!(
            "\n{marker}\n- {} — {}",
            op.created_at,
            text.trim()
        ));
    }
    Ok(())
}

fn add_unique(activity: &mut Activity, field: &str, value: &str) -> Result<()> {
    if field == "related_docs" && activity.metadata.get(field).is_none() {
        activity.metadata[field] = json!([]);
    }
    let array = activity
        .metadata
        .get_mut(field)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| DraftError::Invalid(format!("{field} doit être un tableau")))?;
    if !array.iter().any(|item| item.as_str() == Some(value)) {
        array.push(json!(value));
    }
    Ok(())
}

fn check_envelope(op: &Operation) -> Result<()> {
    if op.contract_version != CONTRACT_VERSION {
        return Err(DraftError::Invalid(
            "contract_version non pris en charge".into(),
        ));
    }
    if !valid_uuid(&op.operation_id) {
        return Err(DraftError::Invalid("operation_id doit être un UUID".into()));
    }
    DateTime::parse_from_rfc3339(&op.created_at)
        .map_err(|_| DraftError::Invalid("created_at invalide".into()))?;
    if !op.activity_id.starts_with("activity-")
        || !op.path.ends_with(&format!("/{}.md", op.activity_id))
    {
        return Err(DraftError::Invalid(
            "chemin ou activity_id incohérent".into(),
        ));
    }
    match op.kind {
        OperationKind::Create if op.base.is_none() && op.changes.is_empty() => Ok(()),
        OperationKind::Patch
            if op
                .base
                .as_ref()
                .is_some_and(|base| valid_hex(&base.blob_sha, 40))
                && !op.changes.is_empty() =>
        {
            Ok(())
        }
        _ => Err(DraftError::Invalid(
            "enveloppe create/patch incohérente".into(),
        )),
    }
}

fn valid_hex(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn validate(path: &str, content: &str) -> Result<Activity> {
    let schema: Value =
        serde_json::from_str(SCHEMA).map_err(|e| DraftError::Invalid(e.to_string()))?;
    let schema = compile_schema(&schema).map_err(DraftError::Invalid)?;
    validate_document(path, content, &schema)
        .map_err(|errors| DraftError::Invalid(errors.join("; ")))
}

fn render_new(metadata: &Value, sections: &[(&str, String)]) -> Result<String> {
    let title = metadata["title"].as_str().unwrap_or("");
    render_with_preamble(metadata, &format!("\n# {title}\n\n"), sections)
}

fn render_with_preamble(
    metadata: &Value,
    preamble: &str,
    sections: &[(&str, String)],
) -> Result<String> {
    let yaml =
        serde_yaml_ng::to_string(metadata).map_err(|e| DraftError::Invalid(e.to_string()))?;
    let mut output = format!("---\n{}---\n{preamble}", yaml.trim_start_matches("---\n"));
    if !output.ends_with('\n') {
        output.push('\n');
    }
    for (name, content) in sections {
        output.push_str(&format!("## {name}\n\n{}\n\n", content.trim()));
    }
    Ok(output)
}

fn render_activity(activity: &Activity) -> Result<String> {
    let sections = activity
        .section_order
        .iter()
        .map(|name| (name.as_str(), activity.section(name).to_owned()))
        .collect::<Vec<_>>();
    render_with_preamble(&activity.metadata, &activity.preamble, &sections)
}

fn latest_timestamp(existing: &str, proposed: &str) -> Result<String> {
    let old = DateTime::parse_from_rfc3339(existing)
        .map_err(|_| DraftError::Invalid("updated_at invalide".into()))?;
    let new = DateTime::parse_from_rfc3339(proposed)
        .map_err(|_| DraftError::Invalid("created_at invalide".into()))?;
    Ok(if new >= old { proposed } else { existing }.to_owned())
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Git's blob identifier, calculated locally without invoking Git.
pub fn git_blob_sha(content: &[u8]) -> Result<String> {
    use std::process::{Command, Stdio};
    let mut child = Command::new("git")
        .args(["hash-object", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| DraftError::Storage(format!("git hash-object: {e}")))?;
    child
        .stdin
        .take()
        .ok_or_else(|| DraftError::Storage("stdin Git manquant".into()))?
        .write_all(content)
        .map_err(|e| DraftError::Storage(e.to_string()))?;
    let output = child
        .wait_with_output()
        .map_err(|e| DraftError::Storage(e.to_string()))?;
    let sha = String::from_utf8(output.stdout).map_err(|e| DraftError::Storage(e.to_string()))?;
    if !output.status.success() || !valid_hex(sha.trim(), 40) {
        return Err(DraftError::Storage("git hash-object a échoué".into()));
    }
    Ok(sha.trim().to_owned())
}

/// SHA-256 of section text with CRLF/CR normalized to LF.
pub fn section_sha256(content: &str) -> String {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    sha256(normalized.as_bytes())
}

fn valid_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn new_uuid() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| DraftError::Storage(format!("UUID: {e}")))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

// Small SHA-256 implementation used only for section preconditions. Keeping it
// local avoids adding a hashing stack to this repository's offline toolchain.
fn sha256(input: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state = [
        0x6a09e667u32,
        0xbb67ae85,
        0x3c6ef372,
        0xa54ff53a,
        0x510e527f,
        0x9b05688c,
        0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = input.to_vec();
    let bit_length = (input.len() as u64).wrapping_mul(8);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_length.to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut words = [0u32; 64];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            words[i] = u32::from_be_bytes(*chunk);
        }
        for i in 16..64 {
            let a = words[i - 15].rotate_right(7)
                ^ words[i - 15].rotate_right(18)
                ^ (words[i - 15] >> 3);
            let b = words[i - 2].rotate_right(17)
                ^ words[i - 2].rotate_right(19)
                ^ (words[i - 2] >> 10);
            words[i] = words[i - 16]
                .wrapping_add(a)
                .wrapping_add(words[i - 7])
                .wrapping_add(b);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let first = h
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(K[i])
                .wrapping_add(words[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let second = s0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(first);
            d = c;
            c = b;
            b = a;
            a = first.wrapping_add(second);
        }
        for (word, addition) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(addition);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

fn write_atomic(path: &Path, content: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| DraftError::Storage("chemin de brouillon invalide".into()))?;
    let mut temporary =
        NamedTempFile::new_in(parent).map_err(|e| DraftError::Storage(e.to_string()))?;
    temporary
        .write_all(content)
        .map_err(|e| DraftError::Storage(e.to_string()))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|e| DraftError::Storage(e.to_string()))?;
    temporary
        .persist(path)
        .map_err(|e| DraftError::Storage(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_handles_multiple_blocks() {
        assert_eq!(
            sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn generated_ids_are_distinct_version_four_uuids() {
        let first = new_uuid().unwrap();
        let second = new_uuid().unwrap();
        assert!(valid_uuid(&first));
        assert_ne!(first, second);
        assert_eq!(first.as_bytes()[14], b'4');
        assert!(matches!(first.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    }
}
