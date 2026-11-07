# Plan d'implémentation et de tests — RustkinsActivity

> **Mise à jour phase 2** : le validateur Rust et le hook local de phase 1 sont disponibles. Le moteur de brouillons ciblés de phase 2 est implémenté dans la bibliothèque Rust (voir [API des brouillons](drafts-api.md)). La transaction Git, le dépôt de skills et toute CI restent à développer.

## 1. Découpage des responsabilités

**RustkinsActivity (source canonique du format)** : `schemas/activity.schema.json`, `templates/activity.md`, `docs/activity-workflow.md`, `docs/publication-contract.md`, futur validateur et publication locale. **RustkinsDocs (plan transverse)** : gouvernance/liaisons Azure, workflow des agents à haut niveau et plan d'intégration. **RustkinsDiscordBot** : lecture de `main` inchangée dans ce chantier ; robustesse du digest à améliorer séparément. **Futur dépôt de skills** : adaptateurs Codex / Claude Code, non créé à ce stade.

## 2. Phase 0 — Harmoniser le format et les décisions

- Remplacer `repository` par `repositories` (tableau de 1+ `owner/repo`, `uniqueItems`) dans le schéma et le template.
- Documenter les profils, les états, l'immutabilité totale des états terminaux, la condition de fin, les modifications d'objectif et la publication hybride.
- Conserver les autres propriétés actuelles et les sections Markdown. Les dossiers initialement vides ne nécessitent aucune migration d'activité.
- **Recette** : le JSON Schema est syntaxiquement valide, un exemple mono/multidépôts est conforme et `repository` seul est refusé par le nouveau schéma.

## 3. Phase 1 — Validateur local et hook (implémentation Rust)

- **Choix acté : Rust**, outil CLI dans ce dépôt. Commandes `validate`, `validate --staged` et `setup`; tests unitaires et intégration Git locale.
- Parser correctement le frontmatter YAML, valider l'objet contre le JSON Schema Draft 2020-12 et contrôler sections/chemins/nom de fichier/profil, identité, unicité, dates, transitions et gel terminal.
- Analyser **les versions indexées** des fichiers lors du pré-commit, et les comparer à la révision parente pour interdire toute modification d'une activité déjà terminale.
- Fournir un setup explicite activant `core.hooksPath` ; appeler le même validateur explicitement dans le futur outil de publication.
- **Recette** : commit refusé pour frontmatter, chemin, dates, transition ou modification terminale invalides ; commit correct accepté ; aucun besoin de CI.

## 4. Phase 2 — Brouillons ciblés et application

**Livrée** : format `operation.json` version 1, stockage configurable hors clone, application pure et atomique des opérations ciblées, validation de phase 1, tests unitaires et d'intégration. Aucune écriture dans le clone ni publication Git n'est effectuée par cette API.

- Créer le format local versionné `operation.json` et sa persistance hors clone ; `create` et `patch`, enveloppe `contract_version/operation_id/activity_id/base/changes`.
- Implémenter d'abord `create`, `append_journal`, `add_reference`, `add_repository`, `set_status`, `replace_section` et `set_metadata` ; chaque patch vise une fiche et reste atomique.
- Générer dates et identifiants réels, marqueurs idempotents et comparaisons attendues ; normaliser les fins de ligne pour les hash de section.
- **Recette** : reprise du même ID après retry, aucun doublon d'événement ou de lien, modification de Résumé accompagnée d'une trace, clôture cohérente dans une seule publication.

## 5. Phase 3 — Transaction Git, verrou et récupération

- Détecter/configurer le clone partagé du responsable, identifier l'utilisateur humain et le client IA, utiliser un verrou interprocessus unique tenu seulement pendant la transaction.
- Vérifier `main`, état local et publications en attente ; `fetch`/`pull --ff-only`, contrôle de version de fiche, application, indexation ciblée, validation, commit, push puis confirmation distante.
- En cas de rejet distant : relire et reconstruire un commit sur la tête distante seulement lorsque l'opération ciblée est compatible ; retries bornés.
- En cas de crash : sauvegarde durable du brouillon, états locaux `prepared/publishing/committed_local/published/needs_resolution`, aucune suppression d'un état inconnu.
- **Recette** : deux agents même clone ne peuvent pas publier simultanément ; deux développeurs modifiant des fichiers différents conservent leurs publications ; collision même fiche non compatible signalée ; push confirmé ou opération récupérable.

## 6. Phase 4 — Intégration agent et recherche/reprise

- Exposer au futur dépôt de skills les opérations logiques `find`, `prepare`, `validate`, `publish`, `recover`, `status` (noms définitifs à confirmer lors de la conception).
- Avant toute création : rechercher brouillons locaux et activités non terminales du profil, puis examiner objectifs, `repositories`, work items, PR et journal ; reprise automatique si correspondance claire, question uniquement si ambiguë.
- **Ne pas refaire une deuxième recherche sémantique de doublons sous verrou** ; conserver seulement les contrôles techniques de concurrence.
- Publication initiale pour les interventions significatives ; publication directe `completed` autorisée pour les tâches courtes. Ne pas créer/fermer automatiquement de work items Azure.
- **Recette** : reprise multi-session et changement d'agent, modification d'objectif tracée, distinction entre deux travaux liés à une même Task, review après clôture => nouvelle activité.

## 7. Scénarios de tests E2E prioritaires

| Scénario | Vérification attendue |
| --- | --- |
| Petite correction sans ticket | Un `create completed`, `finished_at` cohérent, publication sur `main` |
| US sur plusieurs jours | `create in_progress`, updates, PR, clôture à la condition de fin annoncée |
| Codex interrompu avant commit | Brouillon récupéré par Claude Code, aucun ID en double |
| Échec du hook | Refus commit, brouillon préservé, correction et nouveau commit |
| Deux agents sur le même poste | Verrou effectif ; pas d'index partagé corrompu |
| Timothy et Alexis poussent depuis deux postes | Le second reconstruit sa publication compatible, sans force push |
| Deux mises à jour compatibles même activité | Journal et références fusionnés, aucune perte |
| Deux transitions contradictoires | Conflit, aucun patch partiel |
| Activité terminale déjà publiée | Toute mise à jour refusée, nouvelle activité possible |
| Attente question Discord | `blocked`, puis reprise explicite après réponse vérifiée |
| Timeout après push | Recherche sur distant puis succès idempotent |
| Arbre de travail inconnu | Arrêt sans `stash` ou `reset` destructeur |
| PR de structure | Branche + revue humaine, pas de push direct via l'outil d'activité |

## 8. Hors périmètre initial

Pas de nouveau service, base de données, scheduler/pull minute, moteur générique de workflow, protection de branche complexe, CI GitHub pour le journal, mise à jour automatique des états Azure, deuxième recherche sémantique sous verrou ou dépôt de skills immédiatement. Le bot Discord est déjà capable de lire les fiches ; la tolérance à une fiche invalide et les liens enrichis seront des améliorations **optionnelles ultérieures**.

## 9. Critères de sortie globaux

Un agent peut créer/reprendre/publier sans question superflue, toute fiche publiée est valide selon le contrat, une clôture est définitive, les collisions et interruptions n'écrasent pas de modifications, une publication non confirmée n'est pas annoncée, et `origin/main` reste consommable par le bot.
