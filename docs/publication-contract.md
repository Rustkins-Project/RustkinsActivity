# Contrat des brouillons ciblés et de la transaction de publication

> **État : phase 3 livrée**. La bibliothèque Rust fournit les brouillons, leur application ciblée, le verrou interprocessus et la publication Git. Le fichier Markdown et son frontmatter YAML restent la source de vérité partagée. Voir [l'API des brouillons](drafts-api.md), [la publication Git](publication-api.md) et le format concret de `operation.json`.

## 1. Responsabilités et stockage local

- **Skill / agent** : comprendre la demande, chercher une activité, préparer l'intention et les faits ; pas de commandes Git d'écriture improvisées.
- **CLI RustkinsActivity (implémentée)** : préparation persistante, verrou interprocessus, opérations ciblées, validation, transaction Git et récupération ; la configuration des profils et l'installation des skills relèvent de [RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills).
- **Clone local** : une seule copie Git RustkinsActivity par développeur, branchée sur `main` pour le journal quotidien ; Codex et Claude Code utilisent le même outil et le même verrou.
- **Données locales hors working tree** : `drafts/<operation_id>/operation.json` et, pour `create`, `content.md`. Métadonnées techniques et brouillons ne sont pas committés dans RustkinsActivity. L'emplacement est configurable et persistant ; écriture atomique des états d'opération.

Le verrou doit être **interprocessus et atomique**, libéré par l'OS à la mort du processus ; un simple drapeau écrit dans un fichier ne suffit pas. Ne pas confondre avec `.git/index.lock`. Le verrou couvre seulement la transaction courte de publication, pas les longues phases de rédaction de l'IA. En cas de contention : attente brève et bornée, puis retour explicite sans perte du brouillon.

## 2. Enveloppe des opérations

Contrat conceptuel versionné :

```json
{
  "contract_version": 1,
  "operation_id": "UUID-stable",
  "kind": "patch",
  "activity_id": "activity-UUID",
  "base": { "blob_sha": "SHA-Git-complet-du-fichier-lu" },
  "changes": [
    { "type": "append_journal", "text": "Tests exécutés.", "occurred_at": "2026-11-06T12:00:00Z" },
    { "type": "add_reference", "field": "pull_requests", "url": "https://github.com/Rustkins-Project/Rustkins/pull/42" },
    { "type": "set_status", "expected": "in_progress", "value": "completed", "reason": "Livrable publié." }
  ]
}
```

Le JSON ci-dessus est un **exemple conceptuel**. Le schéma exact des opérations sera figé dans la phase d'implémentation et validé par tests. `operation_id` et les dates d'événements sont générés/conservés une fois ; ne pas les régénérer au retry. `base.blob_sha` sert à détecter les modifications concurrentes du fichier, pas à calculer une deuxième correspondance sémantique d'activité.

Deux kinds : `create` (Markdown complet selon le template, ID/chemin figés ; peut démarrer directement `completed`) et `patch` (une seule activité cible, liste d'opérations ciblées). **Tout le patch réussit ou aucun changement n'est publié.** Plusieurs patches distincts peuvent viser la même activité au cours de son existence.

## 3. Opérations ciblées

| Opération | Effet | Règle de concurrence / idempotence |
| --- | --- | --- |
| `append_journal` | Ajout à `## Journal`, sans réécriture des entrées existantes | ID d'événement stable dérivé de `operation_id` + position ; ignorer un événement déjà présent |
| `add_reference` | Ajout unique dans `pull_requests` ou `related_docs` | URI déjà présente = no-op ; conserver les autres |
| `add_repository` | Ajout unique à `repositories` | Dépôt déjà présent = no-op ; tableau non vide |
| `set_status` | Transition explicite, raison conservée dans le journal | Le statut courant doit égaler `expected`, transition autorisée ; aucune transition hors état terminal |
| `replace_section` | Remplace une section autorisée : Résumé, Blocages et dépendances, Résultat et vérifications | Comparer le SHA-256 de la section source ; si différent : conflit, sauf contenu déjà égal à la cible |
| `set_metadata` | Mise à jour de `title`, `type` ou `work_item_id` | Valeur `expected` obligatoire ; refus si autre valeur courante |

Le `Journal` n'est pas remplaçable par `replace_section`. `id`, `profile`, `author`, `started_at` et `agent` ne sont pas modifiables par une opération ordinaire. `repositories` se complète par `add_repository` ; `updated_at` et `finished_at` sont gérés par l'outil. Une intervention exceptionnellement mal catégorisée pourra faire l'objet d'une **nouvelle activité**, pas d'une édition d'une fiche clôturée.

Pour un changement d'objectif, combiner **`replace_section(Résumé)` + `append_journal`** dans un même patch. Pour un blocage, combiner `set_status` avec un motif et une section expliquant l'action attendue. Pour une clôture, joindre résultat, vérifications et `set_status` dans **le même commit**.

Le marqueur d'événement peut être un commentaire Markdown non rendu, par exemple :

```md
<!-- rustkins:event:550e8400-e29b-41d4-a716-446655440001:0 -->
- 2026-11-06T12:00:00Z — Tests d'intégration réellement exécutés.
```

Normaliser les fins de ligne avant hash de section pour ne pas inventer un conflit Windows/Linux. Les marqueurs techniques ne doivent pas apparaître dans les résumés Discord.

## 4. Matrice de fusion métier

| Brouillon préparé | Fichier mis à jour entre-temps | Décision |
| --- | --- | --- |
| `append_journal` | Nouvel événement, activité encore ouverte | Réappliquer automatiquement, sans doublon |
| `add_reference` ou `add_repository` | Autre référence/dépôt ajouté | Fusion par union sans doublons |
| `replace_section(X)` | Seules d'autres sections ont changé | Réappliquer après vérification du hash de X |
| `replace_section(X)` | Même section modifiée | Conflit, sauf cible déjà identique |
| `set_metadata(X)` | Autre métadonnée modifiée | Réappliquer si `expected` reste identique |
| `set_metadata(X)` | Champ X changé | Conflit |
| `set_status` | Statut différent de `expected` | Conflit, même s'il ressemble à l'état voulu |
| Toute opération `patch` | Activité `completed` ou `abandoned` | **Refus absolu** |
| `create` | Même ID/chemin existant | Vérifier l'idempotence ; contenu divergent = conflit |

Les conflits s'appliquent à **tout le patch** : une référence compatible n'est pas publiée si le changement de statut du même patch est invalide. En dehors des cas sûrs, demander l'arbitrage de l'utilisateur ; ne jamais réécrire un fichier entier par défaut.

## 5. Transaction Git sous verrou

1. Prévalider et sauvegarder le brouillon **hors verrou**, avant de toucher au clone.
2. Acquérir le verrou interprocessus ; vérifier que le clone est sur `main` et que l'état Git est connu. Si un brouillon/commit précédent est à récupérer, traiter **d'abord** son état. Toute modification locale inconnue entraîne un arrêt.
3. `git fetch origin main`, puis `git pull --ff-only` uniquement dans un working tree propre et synchronisable ; **pas de pull automatique toutes les minutes**.
4. Relire la fiche cible et le `blob_sha`. Si la version a avancé, **réévaluer seulement l'applicabilité des opérations ciblées**, pas la recherche sémantique de doublons.
5. Appliquer **une opération** à **un fichier** ; ajouter à l'index seulement le chemin attendu. Contrôler YAML, JSON Schema, sections Markdown, unicité ID/chemin, dates, statut terminal, identité/profil et modifications indexées.
6. Commettre avec le hook local `pre-commit` activé via `cargo activity setup`. Le commit inclut le marqueur `Rustkins-Activity-Operation: <operation_id>` pour la récupération.
7. Pousser immédiatement vers `origin/main`. Si le push est rejeté par avance concurrente entre développeurs, `fetch`, revérifier et **reconstruire** le commit depuis le brouillon sur la nouvelle tête si les changements restent applicables ; au plus trois tentatives.
8. Confirmer que le commit résultant est bien dans l'historique de `origin/main` avant de marquer `published`, puis libérer le verrou dans tous les chemins de sortie.

Un hook pré-commit **ne peut pas** protéger le serveur si quelqu'un utilise `--no-verify` ou publie manuellement ; les agents ont l'interdiction de le contourner et le compromis sans CI est assumé. Après reconstruction ou récupération distante, appeler explicitement le validateur, même si le hook ne s'est pas relancé.

## 6. États locaux et interruptions

États d'opération locale, **distincts** de `status` de l'activité : `prepared`, `publishing`, `committed_local`, `published`, `needs_resolution`. Enregistrer leur transition durablement avant/au plus près des effets Git.

| Incident | Récupération |
| --- | --- |
| Session IA interrompue avant commit | Conserver brouillon ; relancer la publication |
| Crash pendant la transaction | Verrou OS libéré ; inspecter opération et état Git avant toute mutation |
| Index/working tree modifié par outil connu | Restaurer **seulement ses propres changements prouvés** puis réappliquer |
| Commit local connu non poussé | Vérifier le distant, puis tenter push ou reconstruction contrôlée |
| Timeout après push | Vérifier présence du commit ou de l'ID d'opération sur `origin/main` avant retry |
| Clone modifié sans opération connue | Arrêt, aucun stash/reset destructeur |
| Conflit métier / refus répété | `needs_resolution`, brouillon préservé, erreur claire |

Une validation échouée doit revenir à une préparation hors verrou après remise en état sûre de la tentative, afin que l'agent corrige le brouillon sans immobiliser le clone. Ne jamais annoncer `published` avant confirmation distante ; pas de `git push --force`, `git reset --hard` aveugle, `git add .` ni `git commit --no-verify`.

## 7. Publication des changements structurels

`schemas/`, `templates/`, `docs/`, `README.md`, hooks et scripts passent par branche et **PR avec revue humaine**, sans CI ni branch protection complexes pour l'instant. Un `git worktree` séparé est envisageable pour maintenir `main` propre pendant une PR structurelle. Le dépôt [RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills) contient désormais les instructions et l'installation Codex/Claude Code ; il ne réimplémente pas les règles Git de cette CLI.

Références : [cycle de vie](activity-workflow.md), [API des brouillons](drafts-api.md), [API de publication](publication-api.md), [CLI pour agents](agent-cli.md).
