use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, FixedOffset, Utc};
use jsonschema::Validator;
use serde_json::Value;

pub const REQUIRED_SECTIONS: [&str; 4] = [
    "Résumé",
    "Journal",
    "Blocages et dépendances",
    "Résultat et vérifications",
];

#[derive(Debug)]
pub struct Activity {
    pub metadata: Value,
    pub sections: BTreeMap<String, String>,
    pub section_order: Vec<String>,
    pub preamble: String,
}

impl Activity {
    pub fn field(&self, key: &str) -> Option<&str> {
        self.metadata.get(key).and_then(Value::as_str)
    }

    pub fn section(&self, key: &str) -> &str {
        self.sections.get(key).map(String::as_str).unwrap_or("")
    }
}

/// Parse the complete Markdown file; the schema applies only to its YAML frontmatter.
pub fn parse_document(content: &str) -> Result<Activity, String> {
    let normalized = content.replace("\r\n", "\n");
    let mut lines = normalized.split_inclusive('\n');

    if lines.next().map(|line| line.trim_end_matches('\n')) != Some("---") {
        return Err("le fichier doit commencer par un frontmatter YAML délimité par ---".into());
    }
    let mut yaml = String::new();
    let mut found_end = false;
    for line in lines.by_ref() {
        if line.trim_end_matches('\n') == "---" {
            found_end = true;
            break;
        }
        yaml.push_str(line);
    }
    if !found_end {
        return Err("délimiteur --- de fin de frontmatter manquant".into());
    }

    let metadata: Value = serde_yaml_ng::from_str(&yaml)
        .map_err(|error| format!("frontmatter YAML invalide : {error}"))?;
    if !metadata.is_object() {
        return Err("le frontmatter doit être un objet YAML".into());
    }

    let body = lines.collect::<String>();
    let mut sections = BTreeMap::new();
    let mut section_order = Vec::new();
    let mut preamble = String::new();
    let mut current: Option<String> = None;
    let mut contents = String::new();
    let mut fence: Option<(char, usize)> = None;

    for line in body.lines() {
        let inside_fence = fence.is_some();
        if let Some((marker, length, rest)) = fence_marker(line) {
            if let Some((open_marker, open_length)) = fence {
                if marker == open_marker && length >= open_length && rest.trim().is_empty() {
                    fence = None;
                }
            } else if marker != '`' || !rest.contains('`') {
                fence = Some((marker, length));
            }
        }
        let heading = if inside_fence || fence.is_some() {
            None
        } else {
            line.strip_prefix("## ")
        };
        if let Some(name) = heading {
            if let Some(previous) = current.take() {
                if sections
                    .insert(previous.clone(), contents.trim().to_owned())
                    .is_some()
                {
                    return Err(format!("section Markdown dupliquée : {previous}"));
                }
                contents.clear();
            }
            current = Some(name.trim().to_owned());
            section_order.push(name.trim().to_owned());
        } else if current.is_some() {
            contents.push_str(line);
            contents.push('\n');
        } else {
            preamble.push_str(line);
            preamble.push('\n');
        }
    }
    if let Some(previous) = current {
        if sections
            .insert(previous.clone(), contents.trim().to_owned())
            .is_some()
        {
            return Err(format!("section Markdown dupliquée : {previous}"));
        }
    }
    Ok(Activity {
        metadata,
        sections,
        section_order,
        preamble,
    })
}

fn fence_marker(line: &str) -> Option<(char, usize, &str)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let length = trimmed
        .bytes()
        .take_while(|byte| *byte == marker as u8)
        .count();
    (length >= 3).then_some((marker, length, &trimmed[length..]))
}

pub fn compile_schema(schema: &Value) -> Result<Validator, String> {
    jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(schema)
        .map_err(|error| format!("schéma JSON invalide : {error}"))
}

pub fn validate_document(
    relative_path: &str,
    content: &str,
    schema: &Validator,
) -> Result<Activity, Vec<String>> {
    let activity = parse_document(content).map_err(|error| vec![error])?;
    let mut errors = Vec::new();

    for error in schema.iter_errors(&activity.metadata) {
        errors.push(format!("schéma {} : {error}", error.instance_path()));
    }

    let path = relative_path.replace('\\', "/");
    let components: Vec<&str> = path.split('/').collect();
    if components.len() != 5
        || components[0] != "activities"
        || components[1].len() != 4
        || !components[1].chars().all(|c| c.is_ascii_digit())
        || components[2].len() != 2
        || !components[2].chars().all(|c| c.is_ascii_digit())
        || !components[4].ends_with(".md")
    {
        errors.push("chemin attendu : activities/YYYY/MM/<Profil>/<id>.md".into());
    } else {
        if activity.field("id") != Some(components[4].trim_end_matches(".md")) {
            errors.push("le nom du fichier doit correspondre à id".into());
        }
        if activity.field("profile") != Some(components[3]) {
            errors.push("profile doit correspondre au dossier du responsable".into());
        }
        if let Some(started) = activity.field("started_at").and_then(parse_timestamp) {
            let utc = started.with_timezone(&Utc);
            if components[1] != utc.year().to_string()
                || components[2] != format!("{:02}", utc.month())
            {
                errors.push("YYYY/MM doit correspondre au mois de début en UTC".into());
            }
        } else {
            errors.push("started_at doit être une date RFC3339 valide".into());
        }
    }

    for section in REQUIRED_SECTIONS {
        match activity.sections.get(section) {
            None => errors.push(format!("section Markdown manquante : ## {section}")),
            Some(text) if text.trim().is_empty() => {
                errors.push(format!("section Markdown vide : ## {section}"))
            }
            Some(_) => {}
        }
    }

    let start = activity.field("started_at").and_then(parse_timestamp);
    let update = activity.field("updated_at").and_then(parse_timestamp);
    let finish = activity.field("finished_at").and_then(parse_timestamp);
    if let (Some(start), Some(update)) = (start, update) {
        if update < start {
            errors.push("updated_at ne peut pas précéder started_at".into());
        }
    }
    if let (Some(start), Some(finish)) = (start, finish) {
        if finish < start {
            errors.push("finished_at ne peut pas précéder started_at".into());
        }
    }
    if let (Some(update), Some(finish)) = (update, finish) {
        if finish > update {
            errors.push("finished_at ne peut pas dépasser updated_at".into());
        }
    }

    if matches!(activity.field("status"), Some("completed" | "abandoned"))
        && activity
            .section("Résultat et vérifications")
            .starts_with("En cours. Décrire")
    {
        errors.push("une activité terminale ne peut conserver le résultat placeholder".into());
    }

    if errors.is_empty() {
        Ok(activity)
    } else {
        Err(errors)
    }
}

/// Validate an update using the committed version of the same activity.
pub fn validate_update(
    before: &Activity,
    after: &Activity,
    before_raw: &str,
    after_raw: &str,
) -> Vec<String> {
    let mut errors = Vec::new();
    let old_status = before.field("status").unwrap_or("");
    let new_status = after.field("status").unwrap_or("");

    if matches!(old_status, "completed" | "abandoned") && before_raw != after_raw {
        errors.push("une activité completed/abandoned est totalement immuable".into());
        return errors;
    }
    for field in ["id", "profile", "author", "agent", "started_at"] {
        if before.metadata.get(field) != after.metadata.get(field) {
            errors.push(format!("la métadonnée {field} ne peut pas changer"));
        }
    }
    if old_status != new_status && !matches!(old_status, "in_progress" | "paused" | "blocked") {
        errors.push(format!(
            "transition interdite : {old_status} → {new_status}"
        ));
    }
    if let (Some(old), Some(new)) = (
        before.field("updated_at").and_then(parse_timestamp),
        after.field("updated_at").and_then(parse_timestamp),
    ) {
        if new < old {
            errors.push("updated_at ne peut pas reculer".into());
        }
    }

    // The journal must never rewrite previous entries.
    let old_journal = before.section("Journal").trim_end();
    let new_journal = after.section("Journal").trim_end();
    let append_only = new_journal
        .strip_prefix(old_journal)
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('\n'));
    if !append_only {
        errors.push(
            "les entrées précédentes du Journal doivent être préservées sans réécriture".into(),
        );
    }
    if before.section("Résumé") != after.section("Résumé") && old_journal == new_journal {
        errors.push("modifier le Résumé nécessite une trace dans le Journal".into());
    }
    if old_status != new_status && old_journal == new_journal {
        errors.push("une transition d'état nécessite une trace dans le Journal".into());
    }

    if let (Some(old), Some(new)) = (
        before
            .metadata
            .get("repositories")
            .and_then(Value::as_array),
        after.metadata.get("repositories").and_then(Value::as_array),
    ) {
        if !old.iter().all(|repo| new.contains(repo)) {
            errors.push("repositories ne peut pas supprimer un dépôt existant".into());
        }
    }
    errors
}

fn parse_timestamp(value: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMA: &str = include_str!("../schemas/activity.schema.json");
    const VALID: &str = r#"---
id: "activity-a1"
title: "Corriger le parser"
profile: "Timothy"
author: "T-Rogier"
agent: "codex"
repositories: ["Rustkins-Project/RustkinsActivity"]
type: "bugfix"
status: "in_progress"
work_item_id: null
started_at: "2026-11-06T09:00:00Z"
updated_at: "2026-11-06T09:00:00Z"
finished_at: null
tracked_minutes: null
pull_requests: []
related_docs: []
---

# Corriger le parser

## Résumé

Corriger les références de jobs.

## Journal

- Début de l'intervention.

## Blocages et dépendances

Aucun.

## Résultat et vérifications

Tests en cours.
"#;
    const PATH: &str = "activities/2026/11/Timothy/activity-a1.md";

    fn schema() -> Validator {
        compile_schema(&serde_json::from_str::<Value>(SCHEMA).unwrap()).unwrap()
    }

    #[test]
    fn normal_activity_is_valid() {
        assert!(validate_document(PATH, VALID, &schema()).is_ok());
    }

    #[test]
    fn headings_inside_fenced_code_are_part_of_the_section() {
        for fence in ["```", "~~~"] {
            let example = format!(
                "- Début de l'intervention.\n{fence}markdown\n## Journal\n## Autre titre\n{fence}"
            );
            let content = VALID.replace("- Début de l'intervention.", &example);
            let activity = validate_document(PATH, &content, &schema()).unwrap();
            assert!(activity.section("Journal").contains("## Journal"));

            let rewritten = content.replace("## Autre titre", "## Titre modifié");
            let old = parse_document(&content).unwrap();
            let new = parse_document(&rewritten).unwrap();
            assert!(validate_update(&old, &new, &content, &rewritten)
                .iter()
                .any(|error| error.contains("Journal")));
        }
    }

    #[test]
    fn rejects_bad_path_profile_and_timestamp() {
        assert!(validate_document(
            "activities/2026/12/Timothy/activity-a1.md",
            VALID,
            &schema()
        )
        .is_err());
        let bad = VALID.replace("profile: \"Timothy\"", "profile: \"Alexis\"");
        assert!(validate_document(PATH, &bad, &schema()).is_err());
        let bad = VALID.replace(
            "updated_at: \"2026-11-06T09:00:00Z\"",
            "updated_at: \"2026-11-06T08:59:00Z\"",
        );
        assert!(validate_document(PATH, &bad, &schema()).is_err());
    }

    #[test]
    fn rejects_invalid_yaml_sections_and_repository_name() {
        assert!(
            validate_document(PATH, &VALID.replace("## Journal", "## Notes"), &schema()).is_err()
        );
        let bad = VALID.replace("Rustkins-Project/RustkinsActivity", "owner/a b");
        assert!(validate_document(PATH, &bad, &schema()).is_err());
    }

    #[test]
    fn supports_direct_completed_creation_but_requires_finish() {
        let incomplete = VALID.replace("status: \"in_progress\"", "status: \"completed\"");
        assert!(validate_document(PATH, &incomplete, &schema()).is_err());
        let completed = incomplete
            .replace("finished_at: null", "finished_at: \"2026-11-06T10:00:00Z\"")
            .replace(
                "updated_at: \"2026-11-06T09:00:00Z\"",
                "updated_at: \"2026-11-06T10:00:00Z\"",
            )
            .replace("Tests en cours.", "Tests validés.");
        assert!(validate_document(PATH, &completed, &schema()).is_ok());
        let later = completed.replace("Tests validés.", "Autres tests.");
        assert!(!validate_update(
            &parse_document(&completed).unwrap(),
            &parse_document(&later).unwrap(),
            &completed,
            &later,
        )
        .is_empty());
    }

    #[test]
    fn change_of_goal_requires_journal_entry() {
        let new = VALID.replace("Corriger les références", "Corriger les cycles");
        assert!(validate_update(
            &parse_document(VALID).unwrap(),
            &parse_document(&new).unwrap(),
            VALID,
            &new,
        )
        .iter()
        .any(|e| e.contains("Résumé")));
    }

    #[test]
    fn adding_a_repository_preserves_previous_references() {
        let new = VALID.replace(
            "repositories: [\"Rustkins-Project/RustkinsActivity\"]",
            "repositories: [\"Rustkins-Project/RustkinsActivity\", \"Rustkins-Project/RustkinsDocs\"]",
        );
        assert!(validate_document(PATH, &new, &schema()).is_ok());
        assert!(validate_update(
            &parse_document(VALID).unwrap(),
            &parse_document(&new).unwrap(),
            VALID,
            &new,
        )
        .is_empty());
    }

    #[test]
    fn rejects_invalid_yaml_and_schema_values() {
        let validator = schema();
        for invalid in [
            VALID.replace("id: \"activity-a1\"", "id: ["),
            VALID.replace("id: \"activity-a1\"", "id: null"),
            VALID.replace(
                "repositories: [\"Rustkins-Project/RustkinsActivity\"]",
                "repositories: []",
            ),
            VALID.replace(
                "repositories: [\"Rustkins-Project/RustkinsActivity\"]",
                "repositories: [\"owner/repo\", \"owner/repo\"]",
            ),
            VALID.replace(
                "started_at: \"2026-11-06T09:00:00Z\"",
                "started_at: \"not-a-date\"",
            ),
            VALID.replace("pull_requests: []", "pull_requests: [\"not a URI\"]"),
        ] {
            assert!(
                validate_document(PATH, &invalid, &validator).is_err(),
                "{invalid}"
            );
        }
        let multiple_repositories = VALID.replace(
            "repositories: [\"Rustkins-Project/RustkinsActivity\"]",
            "repositories: [\"Rustkins-Project/RustkinsActivity\", \"Rustkins-Project/RustkinsDocs\"]",
        );
        assert!(validate_document(PATH, &multiple_repositories, &validator).is_ok());
    }

    #[test]
    fn checks_path_identity_and_utc_start_month() {
        let validator = schema();
        for path in [
            "activities/2026/11/Timothy/activity-wrong.md",
            "activities/2026/11/Alexis/activity-a1.md",
            "activities/2026/11/Timothy/extra/activity-a1.md",
            "activities/2026/13/Timothy/activity-a1.md",
        ] {
            assert!(
                validate_document(path, VALID, &validator).is_err(),
                "{path}"
            );
        }
        let utc_previous_month = VALID.replace(
            "started_at: \"2026-11-06T09:00:00Z\"",
            "started_at: \"2026-11-01T00:30:00+01:00\"",
        );
        assert!(validate_document(PATH, &utc_previous_month, &validator).is_err());
        assert!(validate_document(
            "activities/2026/10/Timothy/activity-a1.md",
            &utc_previous_month,
            &validator
        )
        .is_ok());
    }

    #[test]
    fn validates_open_state_transitions_and_terminal_immutability() {
        let validator = schema();
        for old_status in ["in_progress", "paused", "blocked"] {
            let before = VALID.replace(
                "status: \"in_progress\"",
                &format!("status: \"{old_status}\""),
            );
            for new_status in ["in_progress", "paused", "blocked", "completed", "abandoned"] {
                let mut after = before.replace(
                    &format!("status: \"{old_status}\""),
                    &format!("status: \"{new_status}\""),
                );
                after = after.replace(
                    "- Début de l'intervention.",
                    "- Début de l'intervention.\n- Changement documenté.",
                );
                after = after.replace(
                    "updated_at: \"2026-11-06T09:00:00Z\"",
                    "updated_at: \"2026-11-06T10:00:00Z\"",
                );
                if matches!(new_status, "completed" | "abandoned") {
                    after =
                        after.replace("finished_at: null", "finished_at: \"2026-11-06T10:00:00Z\"");
                    after = after.replace("Tests en cours.", "Vérifications consignées.");
                }
                let before_activity = parse_document(&before).unwrap();
                let after_activity = validate_document(PATH, &after, &validator).unwrap();
                assert!(
                    validate_update(&before_activity, &after_activity, &before, &after).is_empty(),
                    "{old_status} -> {new_status}"
                );
                if matches!(new_status, "completed" | "abandoned") {
                    let modified = after.replace("Vérifications consignées.", "Autre résultat.");
                    assert!(!validate_update(
                        &after_activity,
                        &parse_document(&modified).unwrap(),
                        &after,
                        &modified,
                    )
                    .is_empty());
                }
            }
        }
    }

    #[test]
    fn goal_change_requires_a_new_journal_entry() {
        let modified = VALID.replace(
            "Corriger les références de jobs.",
            "Corriger les cycles de jobs.",
        );
        let journaled = modified.replace(
            "- Début de l'intervention.",
            "- Début de l'intervention.\n- Objectif modifié : corriger les cycles.",
        );
        assert!(!validate_update(
            &parse_document(VALID).unwrap(),
            &parse_document(&modified).unwrap(),
            VALID,
            &modified,
        )
        .is_empty());
        assert!(validate_update(
            &parse_document(VALID).unwrap(),
            &parse_document(&journaled).unwrap(),
            VALID,
            &journaled,
        )
        .is_empty());
    }
}
