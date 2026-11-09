# Interface CLI pour les skills Codex et Claude Code

Les commandes ci-dessous complètent `validate`, `setup`, `publish` et `recover`. Elles s'exécutent depuis le clone RustkinsActivity configuré pour le développeur. Le dossier de brouillons est persistant et **hors du clone**. Codex et Claude Code utilisent le même clone et ce même dossier. `--drafts-dir` et `--profile` peuvent être omis si `RUSTKINS_DRAFTS_DIR` et `RUSTKINS_PROFILE` sont définies ; une option passée explicitement reste prioritaire.

```text
cargo activity discover --drafts-dir <dossier> --profile <Timothy|Alexis|Loick>
cargo activity prepare-create --drafts-dir <dossier> --input <fichier.json>
cargo activity prepare-patch --drafts-dir <dossier> --input <fichier.json>
cargo activity publish --drafts-dir <dossier> <operation_id>
cargo activity recover --drafts-dir <dossier>
```

`discover` récupère `origin/main` sans toucher à la branche de travail. Son JSON contient les brouillons du profil (opérations et contenu pour `create`) et les activités publiées du profil avec métadonnées, sections, texte et SHA-256 de chaque section. Il inclut les fiches terminales comme contexte. Aucune recherche sémantique ou décision de reprise n'est codée dans la CLI ; le skill compare objectif, responsable, dépôts et références avant de créer. Si le `fetch` échoue, la découverte échoue : ne pas créer une activité depuis une vue distante périmée. Les brouillons demeurent sur disque.

`prepare-create` désérialise un `CreateInput` JSON (voir `src/drafts.rs`) et renvoie l'opération avec ID stable. `prepare-patch` accepte `{ "path": "activities/.../<id>.md", "changes": [...] }` ; il relit la fiche depuis `origin/main` après `fetch`, prévalide avec le moteur de brouillons existant et renvoie son opération. Les champs `expected_sha256` de `replace_section` proviennent de `discover`. La préparation ne modifie pas le clone. La publication sous verrou revalide les préconditions ciblées contre la dernière version, sans refaire une recherche de doublons.

Après erreur de publication, relancer `recover`, inspecter les brouillons, puis reprendre le même `operation_id` si la cause est résolue. Le moteur conserve les états `prepared`, `publishing`, `committed_local`, `published` et `needs_resolution` et ne déclare le succès qu'après confirmation distante. Pour les exemples de JSON et le workflow d'agent, voir `RustkinsSkills/skills/rustkins-activity/`.
