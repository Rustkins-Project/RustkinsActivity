# API Rust des brouillons (phase 2)

Le module public `rustkins_activity::drafts` prépare, conserve et applique une intention sur une seule activité. `DraftStore::new(drafts_root, repository_root)` exige un répertoire de brouillons hors du working tree. Il crée `drafts_root/<operation_id>/operation.json` et, pour `create`, `content.md`. Un appel ultérieur à `load(operation_id)` retrouve les mêmes identifiants, dates et changements ; `list()` permet de retrouver les brouillons conservés. Les états locaux sont `prepared`, `publishing`, `committed_local`, `published` et `needs_resolution` ; `set_state` écrit leur transition de façon atomique. Les états autres que `prepared` sont réservés au futur moteur de publication.

`prepare_create(CreateInput)` génère un `activity-<UUID v4>`, un `operation_id` UUID v4, un chemin fondé sur le mois de début UTC, les dates de création et le document complet. Une création directe en `completed` est possible avec un résultat et des vérifications réels. `prepare_patch(path, current, changes)` enregistre le SHA du blob Git de `current`, prévalide les changements et les conserve. Le SHA est calculé localement par `git hash-object --stdin`, sans synchronisation Git.

L'enveloppe JSON version 1 contient `contract_version`, `operation_id`, `kind`, `activity_id`, `path`, `base`, `changes`, `created_at` et `state`. Pour `create`, `base` est `null` et `changes` est vide. Pour `patch`, `base.blob_sha` est le SHA du fichier lu. Les changements sont sérialisés avec un champ `type` : `append_journal`, `add_reference`, `add_repository`, `set_status`, `replace_section` ou `set_metadata`. Le format est défini par les types Rust sérialisables et leurs tests. Les dates et marqueurs d'événements sont dérivés de l'opération persistée ; un retry ne les régénère pas.

```rust
use rustkins_activity::drafts::{Change, DraftStore, ReferenceField};

let store = DraftStore::new(drafts_root, repository_root)?;
let draft = store.prepare_patch(
    "activities/2026/11/Timothy/activity-uuid.md",
    current_markdown,
    vec![Change::AddReference {
        field: ReferenceField::PullRequests,
        url: "https://github.com/Rustkins-Project/RustkinsActivity/pull/42".into(),
    }],
)?;
let resumed = store.load(&draft.operation.operation_id)?;
let candidate = resumed.apply(Some(latest_markdown))?;
// Le futur moteur Git validera l'état du clone, écrira candidate.path/content,
// puis effectuera la transaction de publication de phase 3.
# Ok::<(), rustkins_activity::drafts::DraftError>(())
```

`apply` est une fonction sans effet sur le disque. Elle renvoie `AppliedDocument { path, content, changed }` ou une erreur typée `Invalid`, `Conflict` ou `Storage`. La phase 3 lui passera la version la plus récente du document ; un blob différent de `base.blob_sha` déclenche une réévaluation des préconditions ciblées, et non un écrasement du fichier. Un patch échoue entièrement dès qu'une précondition ou la validation de phase 1 échoue. Le caller n'écrit le candidat que si l'application réussit.

Le rendu d'un patch conserve le Markdown placé entre le frontmatter et la première section `##`, y compris les commentaires et le texte libre. Si `title` change, son titre Markdown `#` est ajusté lorsqu'il correspond à l'ancienne valeur.

- `append_journal` ajoute une entrée avec un marqueur `operation_id:position` ; une entrée déjà marquée est ignorée.
- `add_reference` et `add_repository` fusionnent les listes sans doublons. `add_reference` initialise `related_docs` si ce champ facultatif est absent.
- `set_status` vérifie `expected`, refuse les états terminaux et conserve `reason` dans le Journal. Un passage à `completed` ou `abandoned` renseigne `finished_at`.
- `replace_section` accepte seulement `Résumé`, `Blocages et dépendances` et `Résultat et vérifications`. `expected_sha256` se calcule avec `section_sha256`, qui normalise CRLF et CR en LF. Une section déjà identique à la cible est un no-op ; sinon un hash différent est un conflit.
- `set_metadata` exige `expected` pour `title`, `type` ou `work_item_id` et refuse toute divergence, y compris lors d'un retry déjà appliqué.

`updated_at` prend la date de l'opération, sans reculer si une mise à jour concurrente est plus récente. Le validateur existant vérifie le schéma, le chemin, les sections, les transitions, le journal append-only et l'immutabilité terminale. Un patch contre une activité déjà `completed` ou `abandoned` est toujours refusé. L'unicité de l'ID parmi les autres fichiers sera contrôlée par le validateur du dépôt pendant la transaction Git de phase 3.
