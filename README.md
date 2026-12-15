# RustkinsActivity

Journal Git partagé des interventions de l'équipe Rustkins. Chaque intervention possède une fiche Markdown sous `activities/YYYY/MM/<Profil>/<id>.md`, avec son responsable humain, ses dépôts, son objectif, son journal et ses résultats.

RustkinsActivity **ne remplace pas Azure Boards** (backlog, états et sprints), GitHub (code et PR) ou [RustkinsDocs](https://github.com/Rustkins-Project/RustkinsDocs) (architecture, conventions et décisions). [RustkinsDiscordBot](https://github.com/Rustkins-Project/RustkinsDiscordBot) lit les fiches publiées sur `main` pour les récapitulatifs.

**L'implémentation est disponible** : validateur et hook Git, moteur de brouillons ciblés, publication/récupération Git, CLI de découverte. Le dépôt distinct [RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills) installe le même skill pour Codex et Claude Code.

## Démarrage pour un développeur

Installez Git et [rustup](https://rustup.rs/) et vérifiez votre accès GitHub à ce dépôt. À la première commande `cargo` dans le clone, rustup installe la version de Rust fixée dans `rust-toolchain.toml`. Sur Windows, installez aussi une chaîne de compilation adaptée à la cible Rust (MSVC + Windows SDK ou MinGW).

Chaque développeur utilise **un clone RustkinsActivity partagé entre ses agents**, sur `main`, et un répertoire persistant de brouillons **hors du clone**.

Pour un usage courant avec les agents, privilégier [l'installateur RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills#installation-windows-et-linux), qui configure le profil humain, les chemins, le hook Git et les deux skills.

Pour initialiser ou contrôler manuellement le clone (`cargo activity` est un alias de `cargo run --quiet --`, défini dans `.cargo/config.toml`) :

```bash
cargo test
cargo activity setup
cargo activity validate
cargo activity validate --staged
```

`setup` configure `core.hooksPath=.githooks` dans ce clone **sans écraser un hook personnalisé existant**. Lors d'un commit, le hook pré-commit compile avec Cargo le validateur issu de l'index Git et valide le contenu indexé, indépendamment des modifications non indexées. Ce hook s'applique aussi aux publications de fiches depuis un binaire de release. La CI GitHub teste les changements de code sur Linux et Windows avant la fusion des PR.

## Commandes de la CLI

Les commandes suivantes s'exécutent depuis le clone RustkinsActivity. Le [binaire de release `rustkins-activity`](https://github.com/Rustkins-Project/RustkinsActivity/releases) accepte les mêmes sous-commandes que `cargo activity`. La CLI lit `profile`, `author` et `drafts_dir` dans `~/.rustkins-skills/config.json`, créé par [l'installateur RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills#installation-windows-et-linux). Pour utiliser un autre fichier, passer `--config <fichier>`. `--drafts-dir` et `--profile` restent des options explicites prioritaires. Sans configuration, ces options restent nécessaires. `validate` et `setup` fonctionnent sans configuration.

Le JSON passé à `prepare-create` peut omettre `profile` et `author` si la configuration les fournit. La CLI les renseigne depuis le fichier et rejette une valeur contradictoire.

```text
cargo activity discover
cargo activity prepare-create --input <creation.json>
cargo activity prepare-patch --input <modification.json>
cargo activity publish <operation_id>
cargo activity recover
cargo activity validate [--staged]
cargo activity setup
```

L'agent recherche les brouillons et activités **avant toute création** et reprend automatiquement une intervention correspondante si elle est clairement identifiable. Les commandes `prepare-*` enregistrent une intention sans modifier le clone ; `publish` applique, valide, committe et pousse cette intention sur `origin/main` sous verrou local. `recover` traite les publications interrompues. **Seule la confirmation distante vaut publication réussie.**

Une activité significative est ouverte en `in_progress` ; une intervention courte peut être créée directement en `completed`. Les activités `completed` et `abandoned` sont immuables : tout travail ultérieur devient une nouvelle fiche. Le champ `repositories` contient un ou plusieurs dépôts concernés ; `work_item_id` reste facultatif.

## Documentation de référence

| Besoin | Référence |
| --- | --- |
| Format, états, granularité, reviews et relations Azure | [Workflow des activités](docs/activity-workflow.md) |
| Frontmatter YAML et structure des fiches | [JSON Schema](schemas/activity.schema.json) et [template](templates/activity.md) |
| Opérations ciblées, compatibilité et idempotence | [Contrat de publication](docs/publication-contract.md) |
| Types Rust et stockage des brouillons | [API des brouillons](docs/drafts-api.md) |
| Verrou, commit/push, erreurs et reprise | [API de publication Git](docs/publication-api.md) |
| Commandes `discover` et `prepare-*` | [Interface CLI pour agents](docs/agent-cli.md) |
| Installation et instructions Codex/Claude Code | [RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills) |

## Règles essentielles

- **Une activité = une intervention cohérente par responsable humain**, pas une session IA, un dépôt, une PR ou un ticket.
- Le même travail peut traverser plusieurs sessions et plusieurs dépôts. Le changement d'objectif est autorisé uniquement avant clôture et doit être journalisé.
- Par défaut, `completed` signifie travail vérifié et livrable publié (une PR ouverte peut suffire) ; review/merge uniquement si prévus dans le périmètre.
- La fin d'une activité n'entraîne **aucune** transition automatique du work item Azure.
- Ne jamais inventer des durées ni des preuves de tests, stocker des secrets, retranscrire les conversations privées, ou pousser de force pour résoudre un conflit Git.
- Fiches quotidiennes : push direct sur `main` par la CLI ; modifications de code, schéma, templates, conventions et scripts : **PR avec revue**.
