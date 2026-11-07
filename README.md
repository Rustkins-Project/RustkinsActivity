# RustkinsActivity

Journal d'activités partagé de l'équipe de développement Rustkins. Ce dépôt conserve **ce qui a été fait, par qui, dans quel contexte et avec quels résultats**, que le travail dispose ou non d'un ticket Azure Boards.

Ce dépôt **ne remplace pas Azure Boards** : les User Stories, Tasks, Bugs, états officiels, itérations et indicateurs de sprint restent gérés dans Azure DevOps. Les sources de code et les pull requests restent sur GitHub ; la documentation et les décisions durables sont conservées dans RustkinsDocs.

Le dépôt séparé `RustkinsSkills` installe le même skill pour Codex et Claude Code. Pour la phase 4, la CLI expose également `discover`, `prepare-create` et `prepare-patch` ; voir [l'interface des agents](docs/agent-cli.md). La recherche sémantique des activités et la décision de reprise restent aux agents, avant toute préparation.

## Structure

```text
RustkinsActivity/
├── activities/
│   └── 2026/
│       └── 11/
│           ├── Timothy/
│           │   └── activity-001.md       # Exemple de chemin, pas une activité réelle
│           ├── Alexis/
│           │   └── activity-002.md       # Exemple de chemin, pas une activité réelle
│           └── Loick/
│               └── activity-003.md       # Exemple de chemin, pas une activité réelle
├── schemas/
│   └── activity.schema.json
├── templates/
│   └── activity.md
└── docs/
    └── activity-workflow.md
```

Les répertoires `activities/2026/11/Timothy/`, `activities/2026/11/Alexis/` et `activities/2026/11/Loick/` sont initialisés avec un fichier `.gitkeep` : **aucune fausse activité n'est créée**. Ajouter automatiquement les autres mois et profils selon les besoins.

## Créer une activité

1. Copier `templates/activity.md` vers `activities/YYYY/MM/<Profil>/<id>.md`, avec l'année et le mois de **début** de l'activité en UTC.
2. Renseigner un identifiant stable `activity-...`, de préférence avec un UUID ou ULID pour éviter les collisions. Le fichier s'appelle exactement `<id>.md`.
3. Remplacer les valeurs d'exemple du frontmatter YAML : `profile` correspond exactement au dossier, `author` est le login GitHub, `repositories` est une liste non vide de dépôts `owner/repo`.
4. Consigner les événements significatifs et les blocages dans le corps Markdown ; mettre à jour `updated_at` et `status` au fil du travail.
5. Lier le work item Azure uniquement si nécessaire (`work_item_id: null` sinon). Ajouter les URLs de pull requests une fois connues.

Le schéma JSON dans `schemas/activity.schema.json` décrit le **frontmatter YAML**, pas le fichier Markdown complet. Un validateur doit extraire ce frontmatter, le convertir en objet puis le valider. Il doit aussi vérifier le chemin, le nom de fichier et les rubriques Markdown, qui ne peuvent pas être contrôlés par ce schéma seul.

Voir [les conventions de suivi et le cycle de vie](docs/activity-workflow.md), le [contrat des brouillons et de publication](docs/publication-contract.md) et le [plan d'implémentation et de tests](docs/implementation-plan.md).

## Principes

- **Une activité = un fichier**, y compris pour les petites interventions sans ticket.
- **Un travail Azure peut avoir plusieurs activités**, éventuellement réalisées par plusieurs développeurs.
- **Fin de session IA ≠ activité terminée ≠ Task clôturée ≠ User Story validée.**
- Ne jamais enregistrer de secrets, de tokens ou de transcriptions privées dans le journal.
- Ne pas inventer des durées : `tracked_minutes` reste `null` sans suivi explicite.
- Un clone partagé par développeur, brouillons hors clone et publication séquentielle sous verrou local ; jamais de `git push --force`.
- Les activités sont publiées directement sur `main` après validation locale ; schéma, template, scripts et conventions passent par PR avec revue humaine.
- Le validateur Rust, le hook pre-commit, les brouillons et le moteur de publication Git sont fournis ; les skills ne sont pas encore développés.

## Validation locale en Rust (phase 1)

**Prérequis** : Git et toolchain Rust stable (Cargo). Sous Windows, installer aussi les outils de compilation adaptés à la cible Rust choisie (MSVC et Windows SDK pour `*-windows-msvc`, ou chaîne MinGW pour `*-windows-gnu`). L'installation du hook ne modifie que la configuration Git **de votre clone**, jamais GitHub.

```bash
# Depuis la racine du clone RustkinsActivity
cargo test
cargo run -- validate                  # fichiers Markdown du working tree
cargo run -- validate --staged         # fichiers Markdown de l'index Git
cargo run -- setup                     # active core.hooksPath=.githooks
git config --local --get core.hooksPath
```

Après `setup`, chaque `git commit` déclenche automatiquement `.githooks/pre-commit`. Le hook extrait l'index dans un dossier temporaire, y compile le validateur avec le `Cargo.lock` indexé, puis exécute `validate --staged` depuis le clone : il vérifie **les versions indexées** du code, du schéma et des activités, indépendamment des modifications non indexées, et refuse un commit invalide.

La validation inclut le schéma JSON Draft 2020-12 (formats dates/URI), l'organisation `activities/YYYY/MM/<Profil>/<id>.md`, le mois de début UTC, les quatre sections obligatoires, les timestamps, l'unicité de l'ID et les transitions Git, notamment l'**immutabilité totale** des activités `completed` et `abandoned`. Les suppressions et déplacements de fiches sont refusés dans le mode `--staged`.

Le setup **refuse de remplacer** un `core.hooksPath` personnalisé ou de désactiver un hook `.git/hooks/pre-commit` existant : il faut résoudre manuellement cette situation avant de poursuivre. Si Cargo manque ou si la compilation échoue, le hook bloque le commit. Ce mécanisme est une **convention locale des agents**, pas une validation serveur : Git permet de contourner un hook local ; **les agents n'ont pas le droit** de le faire.

Le projet ne contient pas de pipeline CI. `Cargo.lock` fige les versions résolues et fait partie du dépôt. Les moteurs de brouillons et de publication réutilisent ce validateur.

## Brouillons locaux en Rust (phase 2)

Le module public `rustkins_activity::drafts` prépare des opérations `create` ou `patch` dans un répertoire configurable **hors du clone**. Il fournit `DraftStore::prepare_create`, `prepare_patch`, `load`, `list`, `set_state` et `Draft::apply`. L'application renvoie un document en mémoire ; elle ne modifie pas le working tree et n'effectue aucun commit ou push. Les détails du contrat, les changements pris en charge et un exemple d'utilisation figurent dans [docs/drafts-api.md](docs/drafts-api.md).

## Publication Git locale (phase 3)

`Publisher` publie un brouillon sur `origin/main` depuis le clone `main` partagé par les agents du développeur. Utiliser un dossier de brouillons persistant hors du clone. Les commandes `publish --drafts-dir <dossier> <operation_id>` et `recover --drafts-dir <dossier>`, leurs garanties et leurs limites sont décrites dans [docs/publication-api.md](docs/publication-api.md).
