use std::fs;

use rustkins_activity::drafts::{
    git_blob_sha, section_sha256, ActivityStatus, Change, CreateInput, Draft, DraftError,
    DraftState, DraftStore, MetadataField, ReferenceField, Section,
};
use rustkins_activity::validation::parse_document;
use serde_json::json;
use tempfile::TempDir;

fn store() -> (TempDir, DraftStore) {
    let temp = tempfile::tempdir().unwrap();
    let repository = temp.path().join("repository");
    fs::create_dir(&repository).unwrap();
    let store = DraftStore::new(&temp.path().join("drafts"), &repository).unwrap();
    (temp, store)
}

fn input(status: ActivityStatus) -> CreateInput {
    CreateInput {
        title: "Corriger le moteur".into(),
        profile: "Timothy".into(),
        author: "T-Rogier".into(),
        agent: "codex".into(),
        repositories: vec!["Rustkins-Project/RustkinsActivity".into()],
        activity_type: "bugfix".into(),
        status,
        work_item_id: None,
        pull_requests: vec![],
        related_docs: vec![],
        summary: "Corriger le moteur et vérifier les tests.".into(),
        journal: "- Intervention commencée.".into(),
        blockers: "Aucun.".into(),
        result: "Tests en cours.".into(),
    }
}

fn created(store: &DraftStore) -> Draft {
    store
        .prepare_create(input(ActivityStatus::InProgress))
        .unwrap()
}

#[test]
fn creates_completed_activity_and_resumes_same_draft() {
    let (temp, store) = store();
    let mut request = input(ActivityStatus::Completed);
    request.result = "Tests exécutés et validés.".into();
    let draft = store.prepare_create(request).unwrap();
    let id = draft.operation.operation_id.clone();
    let directory = temp.path().join("drafts").join(&id);
    assert!(directory.join("operation.json").is_file());
    assert!(directory.join("content.md").is_file());
    assert_eq!(
        draft.operation.activity_id,
        draft
            .operation
            .path
            .split('/')
            .next_back()
            .unwrap()
            .trim_end_matches(".md")
    );
    let first = draft.apply(None).unwrap();
    assert!(first.changed);
    let activity = parse_document(&first.content).unwrap();
    assert_eq!(activity.field("status"), Some("completed"));
    assert_eq!(activity.field("finished_at"), activity.field("updated_at"));

    let repository = temp.path().join("repository");
    let reopened = DraftStore::new(&temp.path().join("drafts"), &repository).unwrap();
    let loaded = reopened.load(&id).unwrap();
    assert_eq!(loaded.operation, draft.operation);
    assert!(!loaded.apply(Some(&first.content)).unwrap().changed);
    assert_eq!(reopened.list().unwrap().len(), 1);
    assert!(matches!(
        loaded.apply(Some("different")),
        Err(DraftError::Conflict(_))
    ));

    reopened.set_state(&id, DraftState::Publishing).unwrap();
    assert_eq!(
        reopened.load(&id).unwrap().operation.state,
        DraftState::Publishing
    );
    assert!(reopened.set_state(&id, DraftState::Published).is_err());
}

#[test]
fn patch_merges_unrelated_changes_and_deduplicates_events_and_links() {
    let (_temp, store) = store();
    let create = created(&store);
    let original = create.apply(None).unwrap().content;
    let path = create.operation.path.as_str();
    let summary_hash = section_sha256(parse_document(&original).unwrap().section("Résumé"));
    let patch = store
        .prepare_patch(
            path,
            &original,
            vec![
                Change::ReplaceSection {
                    section: Section::Summary,
                    expected_sha256: summary_hash,
                    value: "Corriger le moteur et les reprises.".into(),
                },
                Change::AppendJournal {
                    text: "Objectif étendu aux reprises.".into(),
                },
                Change::AddReference {
                    field: ReferenceField::PullRequests,
                    url: "https://github.com/Rustkins-Project/RustkinsActivity/pull/42".into(),
                },
                Change::AddReference {
                    field: ReferenceField::PullRequests,
                    url: "https://github.com/Rustkins-Project/RustkinsActivity/pull/42".into(),
                },
                Change::AddRepository {
                    repository: "Rustkins-Project/RustkinsDocs".into(),
                },
                Change::AddRepository {
                    repository: "Rustkins-Project/RustkinsDocs".into(),
                },
            ],
        )
        .unwrap();
    assert_eq!(
        patch.operation.base.as_ref().unwrap().blob_sha,
        git_blob_sha(original.as_bytes()).unwrap()
    );
    let unrelated = original.replace("Aucun.", "Attente de revue.");
    let applied = patch.apply(Some(&unrelated)).unwrap();
    let activity = parse_document(&applied.content).unwrap();
    assert_eq!(
        activity.section("Blocages et dépendances"),
        "Attente de revue."
    );
    assert_eq!(activity.metadata["work_item_id"], json!(null));
    assert_eq!(
        activity.metadata["repositories"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        activity.metadata["pull_requests"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        activity
            .section("Journal")
            .matches("rustkins:event:")
            .count(),
        1
    );
    assert_eq!(
        patch.apply(Some(&applied.content)).unwrap().content,
        applied.content
    );
    assert!(!patch.apply(Some(&applied.content)).unwrap().changed);

    let reloaded = store.load(&patch.operation.operation_id).unwrap();
    assert_eq!(
        reloaded.apply(Some(&unrelated)).unwrap().content,
        applied.content
    );
}

#[test]
fn patch_conflict_does_not_mutate_input_or_apply_earlier_changes() {
    let (_temp, store) = store();
    let create = created(&store);
    let original = create.apply(None).unwrap().content;
    let path = create.operation.path.as_str();
    let patch = store
        .prepare_patch(
            path,
            &original,
            vec![
                Change::AddRepository {
                    repository: "Rustkins-Project/RustkinsDocs".into(),
                },
                Change::SetMetadata {
                    field: MetadataField::Title,
                    expected: json!("Corriger le moteur"),
                    value: json!("Corriger le moteur et le journal"),
                },
            ],
        )
        .unwrap();
    let changed = original.replace("Corriger le moteur", "Moteur déjà corrigé");
    let copy = changed.clone();
    assert!(matches!(
        patch.apply(Some(&changed)),
        Err(DraftError::Conflict(_))
    ));
    assert_eq!(changed, copy);
    assert!(!changed.contains("RustkinsDocs"));

    let hash = section_sha256(parse_document(&original).unwrap().section("Résumé"));
    let section_patch = store
        .prepare_patch(
            path,
            &original,
            vec![
                Change::ReplaceSection {
                    section: Section::Result,
                    expected_sha256: section_sha256("Tests en cours."),
                    value: "Tests validés.".into(),
                },
                Change::ReplaceSection {
                    section: Section::Summary,
                    expected_sha256: hash,
                    value: "Nouvel objectif.".into(),
                },
                Change::AppendJournal {
                    text: "Objectif ajusté.".into(),
                },
            ],
        )
        .unwrap();
    let concurrent = original.replace(
        "Corriger le moteur et vérifier les tests.",
        "Objectif concurrent.",
    );
    assert!(matches!(
        section_patch.apply(Some(&concurrent)),
        Err(DraftError::Conflict(_))
    ));
    assert!(concurrent.contains("Tests en cours."));
}

#[test]
fn transition_closes_atomically_and_terminal_activity_rejects_every_patch() {
    let (_temp, store) = store();
    let create = created(&store);
    let original = create.apply(None).unwrap().content;
    let path = create.operation.path.as_str();
    let result_hash = section_sha256(
        parse_document(&original)
            .unwrap()
            .section("Résultat et vérifications"),
    );
    let close = store
        .prepare_patch(
            path,
            &original,
            vec![
                Change::ReplaceSection {
                    section: Section::Result,
                    expected_sha256: result_hash,
                    value: "Tests cargo exécutés avec succès.".into(),
                },
                Change::SetStatus {
                    expected: ActivityStatus::InProgress,
                    value: ActivityStatus::Completed,
                    reason: "Livrable prêt.".into(),
                },
            ],
        )
        .unwrap();
    let closed = close.apply(Some(&original)).unwrap().content;
    let activity = parse_document(&closed).unwrap();
    assert_eq!(activity.field("status"), Some("completed"));
    assert!(activity
        .field("finished_at")
        .is_some_and(|value| !value.is_empty()));
    assert!(activity.section("Journal").contains("Livrable prêt."));
    assert!(matches!(
        close.apply(Some(&closed)),
        Err(DraftError::Conflict(_))
    ));
    assert!(matches!(
        store.prepare_patch(
            path,
            &closed,
            vec![Change::AppendJournal {
                text: "Après clôture".into()
            }]
        ),
        Err(DraftError::Conflict(_))
    ));

    let wrong = original.replace("status: in_progress", "status: blocked");
    assert!(matches!(
        close.apply(Some(&wrong)),
        Err(DraftError::Conflict(_))
    ));
}

#[test]
fn invalid_documents_and_goal_changes_are_rejected() {
    let (_temp, store) = store();
    let mut invalid = input(ActivityStatus::Completed);
    invalid.result = "En cours. Décrire encore.".into();
    assert!(matches!(
        store.prepare_create(invalid),
        Err(DraftError::Invalid(_))
    ));

    let create = created(&store);
    let original = create.apply(None).unwrap().content;
    let path = create.operation.path.as_str();
    let hash = section_sha256(parse_document(&original).unwrap().section("Résumé"));
    assert!(matches!(
        store.prepare_patch(
            path,
            &original,
            vec![Change::ReplaceSection {
                section: Section::Summary,
                expected_sha256: hash,
                value: "Un autre objectif.".into(),
            }]
        ),
        Err(DraftError::Invalid(_))
    ));
    assert!(matches!(
        store.prepare_patch(
            path,
            &original,
            vec![Change::AddRepository {
                repository: "invalid repo".into(),
            }]
        ),
        Err(DraftError::Invalid(_))
    ));
}

#[test]
fn section_hash_normalizes_line_endings_and_matches_known_vector() {
    assert_eq!(
        section_sha256("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(section_sha256("a\r\nb"), section_sha256("a\nb"));
    assert_eq!(section_sha256("a\rb"), section_sha256("a\nb"));
}

#[test]
fn storage_inside_worktree_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    assert!(matches!(
        DraftStore::new(&temp.path().join("drafts"), temp.path()),
        Err(DraftError::Invalid(_))
    ));
}

#[test]
fn metadata_requires_exact_expected_value_even_on_retry() {
    let (_temp, store) = store();
    let create = created(&store);
    let original = create.apply(None).unwrap().content;
    let patch = store
        .prepare_patch(
            &create.operation.path,
            &original,
            vec![Change::SetMetadata {
                field: MetadataField::WorkItemId,
                expected: json!(null),
                value: json!(123),
            }],
        )
        .unwrap();
    let applied = patch.apply(Some(&original)).unwrap().content;
    assert_eq!(
        parse_document(&applied).unwrap().metadata["work_item_id"],
        json!(123)
    );
    assert!(matches!(
        patch.apply(Some(&applied)),
        Err(DraftError::Conflict(_))
    ));
}

#[test]
fn related_docs_and_type_changes_are_validated_and_replay_safely() {
    let (_temp, store) = store();
    let create = created(&store);
    let original = create.apply(None).unwrap().content;
    let patch = store
        .prepare_patch(
            &create.operation.path,
            &original,
            vec![
                Change::AddReference {
                    field: ReferenceField::RelatedDocs,
                    url: "https://github.com/Rustkins-Project/RustkinsDocs/blob/main/README.md"
                        .into(),
                },
                Change::SetMetadata {
                    field: MetadataField::Type,
                    expected: json!("bugfix"),
                    value: json!("maintenance"),
                },
            ],
        )
        .unwrap();
    let applied = patch.apply(Some(&original)).unwrap().content;
    let activity = parse_document(&applied).unwrap();
    assert_eq!(activity.metadata["type"], json!("maintenance"));
    assert_eq!(
        activity.metadata["related_docs"].as_array().unwrap().len(),
        1
    );
    assert!(matches!(
        patch.apply(Some(&applied)),
        Err(DraftError::Conflict(_))
    ));
}

#[test]
fn patch_preserves_introductory_markdown_and_updates_title_heading() {
    let (_temp, store) = store();
    let create = created(&store);
    let original = create
        .apply(None)
        .unwrap()
        .content
        .replace(
            "# Corriger le moteur\n\n## Résumé",
            "# Corriger le moteur\n\n<!-- note importante -->\nContexte libre avant les sections.\n\n## Résumé",
        );
    let before = parse_document(&original).unwrap();
    assert!(before.preamble.contains("Contexte libre"));
    let patch = store
        .prepare_patch(
            &create.operation.path,
            &original,
            vec![
                Change::AddReference {
                    field: ReferenceField::PullRequests,
                    url: "https://github.com/Rustkins-Project/RustkinsActivity/pull/42".into(),
                },
                Change::SetMetadata {
                    field: MetadataField::Title,
                    expected: json!("Corriger le moteur"),
                    value: json!("Corriger le moteur et son journal"),
                },
            ],
        )
        .unwrap();
    let applied = patch.apply(Some(&original)).unwrap().content;
    let after = parse_document(&applied).unwrap();
    assert_eq!(
        after.preamble,
        before.preamble.replace(
            "# Corriger le moteur\n",
            "# Corriger le moteur et son journal\n"
        )
    );
    assert!(applied.contains("<!-- note importante -->\nContexte libre avant les sections."));
}

#[test]
fn add_reference_initializes_optional_related_docs() {
    let (_temp, store) = store();
    let create = created(&store);
    let original = create
        .apply(None)
        .unwrap()
        .content
        .replace("related_docs: []\n", "");
    assert!(parse_document(&original)
        .unwrap()
        .metadata
        .get("related_docs")
        .is_none());
    let patch = store
        .prepare_patch(
            &create.operation.path,
            &original,
            vec![Change::AddReference {
                field: ReferenceField::RelatedDocs,
                url: "https://github.com/Rustkins-Project/RustkinsDocs".into(),
            }],
        )
        .unwrap();
    let applied = patch.apply(Some(&original)).unwrap().content;
    let after = parse_document(&applied).unwrap();
    assert_eq!(
        after.metadata["related_docs"],
        json!(["https://github.com/Rustkins-Project/RustkinsDocs"])
    );
    assert!(!patch.apply(Some(&applied)).unwrap().changed);

    let invalid = create
        .apply(None)
        .unwrap()
        .content
        .replace("related_docs: []", "related_docs: 42");
    assert!(matches!(
        store.prepare_patch(
            &create.operation.path,
            &invalid,
            vec![Change::AddReference {
                field: ReferenceField::RelatedDocs,
                url: "https://github.com/Rustkins-Project/RustkinsDocs".into(),
            }],
        ),
        Err(DraftError::Invalid(_))
    ));
}

#[test]
fn status_transitions_allow_open_states_and_abandonment() {
    for from in [
        ActivityStatus::InProgress,
        ActivityStatus::Paused,
        ActivityStatus::Blocked,
    ] {
        for to in [
            ActivityStatus::InProgress,
            ActivityStatus::Paused,
            ActivityStatus::Blocked,
            ActivityStatus::Completed,
            ActivityStatus::Abandoned,
        ] {
            if from == to {
                continue;
            }
            let (_temp, store) = store();
            let create = store.prepare_create(input(from)).unwrap();
            let original = create.apply(None).unwrap().content;
            let changes = if matches!(to, ActivityStatus::Completed | ActivityStatus::Abandoned) {
                vec![
                    Change::ReplaceSection {
                        section: Section::Result,
                        expected_sha256: section_sha256("Tests en cours."),
                        value: "Bilan et vérifications consignés.".into(),
                    },
                    Change::SetStatus {
                        expected: from,
                        value: to,
                        reason: "Décision documentée.".into(),
                    },
                ]
            } else {
                vec![Change::SetStatus {
                    expected: from,
                    value: to,
                    reason: "Décision documentée.".into(),
                }]
            };
            let patch = store
                .prepare_patch(&create.operation.path, &original, changes)
                .unwrap();
            let applied = patch.apply(Some(&original)).unwrap();
            let activity = parse_document(&applied.content).unwrap();
            assert_eq!(activity.field("status"), Some(to.as_str()));
            assert_eq!(
                activity
                    .field("finished_at")
                    .is_some_and(|value| !value.is_empty()),
                matches!(to, ActivityStatus::Completed | ActivityStatus::Abandoned)
            );
        }
    }
}
