# Format et cycle de vie des activités

## 1. Périmètre et sources de vérité

RustkinsActivity journalise des **interventions effectives**, non des work items. Azure Boards porte le backlog, les User Stories, Tasks, Bugs, sprints, états et validations officiels ; GitHub porte code, commits et PR ; RustkinsDocs porte spécifications, ADR et conventions ; RustkinsDiscordBot publie des récapitulatifs depuis `main`.

Une activité = une intervention cohérente, un responsable humain, un objectif évolutif et un résultat identifiable. Elle peut concerner **plusieurs dépôts et plusieurs PR**, plusieurs sessions IA et plusieurs jours. Elle n'est pas une session, un ticket Azure ni une PR. Une Task Azure peut avoir plusieurs activités, y compris de personnes différentes. Une activité peut n'avoir aucun ticket.

## 2. Format, identité et emplacement

- Chemin stable : `activities/YYYY/MM/<Profil>/<id>.md` ; `YYYY/MM` = mois de **début UTC**. Ne jamais déplacer une activité lors du changement de mois.
- `profile` : identifiant humain du dossier (`Timothy`, `Alexis`, `Loick`), `author` : login GitHub de ce responsable, différent de l'identité de l'agent. `agent` désigne le client de création (`codex`, `claude-code` ou `manual`) ; un autre agent peut poursuivre sans le remplacer.
- `id` globalement stable (`activity-<UUID>` ou `activity-<ULID>`), nom du fichier = `<id>.md`.
- `repositories` : **tableau obligatoire non vide**, contenant les dépôts `owner/repo` concernés ; modifier cette liste pendant l'intervention si son périmètre évolue. Aucun dépôt principal imposé.
- `work_item_id` : identifiant du work item Azure principal ou `null` ; privilégier la Task, puis le Bug, ou l'US directement en l'absence de Task.
- `pull_requests` et `related_docs` : listes d'URL. Les commits additionnels peuvent être référencés dans le journal ; une même PR peut être liée à plusieurs activités.
- `tracked_minutes` : `null` sans mesure réelle ; aucune durée déduite de l'écart entre timestamps.
- Le schéma `schemas/activity.schema.json` valide le **frontmatter après parsing YAML**. Le contrôle du chemin, de l'unicité, des sections Markdown, des timestamps entre eux et des transitions est complémentaire.

Sections existantes à conserver : `Résumé`, `Journal`, `Blocages et dépendances`, `Résultat et vérifications`. Dans le Résumé, préciser l'objectif actuel, le périmètre et la condition de fin (forme courte pour une quick task). Une évolution d'objectif modifie le Résumé **et** ajoute une entrée au Journal expliquant le changement.

## 3. Types et états

Types existants : `quick_task`, `feature`, `bugfix`, `maintenance`, `documentation`, `research`, `other`.

| Statut | Sens et condition |
| --- | --- |
| `in_progress` | Intervention engagée ; une fin de session IA ne change pas cet état |
| `paused` | Suspension volontaire, motif et condition de reprise consignés |
| `blocked` | Dépendance bloquante, action/réponse attendue consignée |
| `completed` | Objectif **du périmètre de cette activité** atteint, livrable publié et vérifications factuelles documentées |
| `abandoned` | Intervention arrêtée avant d'atteindre son objectif, motif et bilan documentés |

Transiter entre `in_progress`, `paused` et `blocked` selon la situation réelle ; ces trois états peuvent mener à `completed` ou `abandoned`. Pour les deux états terminaux, `finished_at` est obligatoire ; il doit rester `null` autrement. `updated_at` reflète une publication significative et doit être chronologiquement cohérent.

**Immutabilité totale** : après publication de `completed` ou `abandoned`, aucune édition, ajout de référence, correction, réouverture ou changement de statut n'est permis par le workflow normal. Une nouvelle intervention ou un erratum exige une nouvelle activité liée à l'ancienne. Les incidents légaux/sécurité relèvent d'une procédure administrative exceptionnelle hors cycle normal.

## 4. Recherche, création et reprise

1. Identifier le profil humain, les dépôts et l'objectif. Synchroniser le clone de lecture quand il est dans un état sûr.
2. **Avant de créer**, rechercher d'abord les brouillons locaux non publiés du profil, puis les activités publiées et non terminales ; les activités terminales sont consultables comme contexte mais non réutilisables.
3. Critères de rapprochement : ID explicite, même responsable, objectif/périmètre, contexte récent, dépôts, work item et PR associés. **Ni le même work item, ni le même dépôt ne signifient automatiquement la même activité.**
4. Une correspondance claire est **reprise automatiquement** par Codex ou Claude Code, même si l'agent de création est différent ; plusieurs correspondances crédibles nécessitent une question humaine ; aucune correspondance : créer.
5. Une activité significative est créée et publiée `in_progress` au démarrage ; une intervention très courte peut être publiée directement `completed` avec les dates et preuves réelles. La fin d'une conversation IA n'est pas une clôture.
6. Lors d'une reprise de `paused`, revenir à `in_progress` si le travail reprend ; pour `blocked` vérifier le déblocage avant transition. Si le blocage demeure, conserver `blocked` et enregistrer la situation utile.
7. Une modification d'objectif **cohérente** est autorisée tant que l'activité est ouverte, avec trace dans le journal. Un objectif indépendant mérite une nouvelle activité.
8. Ne pas créer de nouvelle User Story Azure sans validation humaine explicite. Une petite activité peut rester sans ticket. La clôture d'une activité ne change **jamais automatiquement** l'état du work item.

La recherche s'effectue lors de la création ou de la reprise. **Aucune deuxième recherche sémantique de doublons sous verrou à la publication** n'est prévue. La transaction conserve néanmoins ses contrôles techniques de version et de non-écrasement.

## 5. Fin d'intervention, reviews et dépendances

La condition de fin est définie au démarrage et peut évoluer avec un journal explicatif. **Par défaut**, `completed` signifie que le travail de l'intervention est accompli, ses vérifications ont réellement eu lieu (ou leurs limites sont déclarées), et le livrable attendu a été publié (par exemple une PR ouverte) ; **merge et review ne sont pas attendus** sauf si explicitement inclus dans l'objectif.

- Si la review intervient **après** clôture et demande un nouveau travail : nouvelle activité, référence à l'ancienne et éventuellement à la même PR/work item. Ne jamais modifier la fiche terminale.
- Si review et merge faisaient partie du périmètre initial : conserver l'activité ouverte durant l'attente, puis compléter le journal jusqu'au livrable convenu.
- La simple approbation d'une PR ne nécessite pas systématiquement une activité. Une revue technique significative peut faire l'objet d'une activité du reviewer.
- Une question Discord bloquante entraîne `blocked` si l'intervention ne peut pas avancer ; consigner la question et le prochain geste. Réponse reçue ≠ transition automatique si elle n'est pas vérifiée.
- `abandoned` nécessite une justification et le bilan du travail déjà réalisé, sans prétendre avoir livré l'objectif.

La validation d'une Task/US suit les règles de RustkinsDocs/Azure Boards ; les statuts d'activité sont indépendants et ne constituent jamais une preuve suffisante de DoD ou de Sprint Review.

## 6. Publication Git : politique hybride retenue

- Les membres de `rustkins-team` poussent les fiches sous `activities/**` directement sur `main` après validation locale. Les modifications structurelles (`schemas/`, `templates/`, `docs/`, `README.md`, scripts, hooks) passent par une branche dédiée et une PR avec revue humaine.
- Sur `main`, la fusion standard utilise le squash et requiert le check GitHub Actions `Validate RustkinsActivity`. Un push de fiches sur `main` ne rend pas les PR existantes obsolètes pour ce check.
- Le check exécute les tests Rust sur Linux et Windows lorsque la PR modifie des fichiers utiles au build ou à la validation. Une PR qui touche uniquement aux fiches, à `docs/`, au `README.md` ou à `.gitignore` passe le check de chemins sans lancer les tests Rust.
- GitHub applique l’exception de push direct à l’équipe entière. La publication des releases vérifie la réussite des tests même lorsqu’un membre utilise cette exception pour fusionner une PR.
- Après la fusion d’une PR couverte par la CI, la CD vérifie que les tests de son dernier commit ont réussi. Elle compile le commit fusionné et publie deux releases x86-64, `pr-<numéro>-linux-x86_64` (`.tar.gz`) et `pr-<numéro>-windows-x86_64` (`.zip`). Les publications directes de fiches ne déclenchent aucun workflow.
- Un clone RustkinsActivity par développeur, partagé par Codex et Claude Code. Préparation des brouillons **en dehors du clone** ; verrou interprocessus **court**, unique au clone, détenu pour toute la transaction `fetch/pull → application → validation → commit → push → confirmation`. Pas de pull automatique toutes les minutes.
- Ne pas éditer directement le clone pour les opérations ordinaires. Prévalidation hors verrou ; sous verrou, vérifier un état Git utilisable, récupérer `origin/main`, effectuer le fast-forward, contrôler la version ciblée, appliquer l'opération, stage ciblé, valider puis commit et push immédiat.
- Pas de `git add .` aveugle, `--no-verify`, `reset --hard` automatique ni `push --force`. En cas de modifications locales inconnues ou rebase/merge en cours : arrêt conservateur ; en cas de push concurrent entre postes : récupération contrôlée ou conflit explicite.
- Les hooks Git locaux sont facultatifs pour Git, **obligatoires par convention pour les agents** une fois installés par le setup ; les contrôles doivent être appelables aussi directement, notamment après récupération de push. Une GitHub Action après push ne bloquerait pas ce push ; ce compromis est assumé.
- Un commit local n'est pas une publication. Seule la présence vérifiée du commit sur `origin/main` permet d'annoncer `published` et la visibilité par le bot Discord.

Voir [contrat des opérations et de la transaction](publication-contract.md), [API des brouillons](drafts-api.md), [publication Git](publication-api.md) et [interface CLI des agents](agent-cli.md). La CLI Rust et les skills Codex/Claude Code sont disponibles ; leur installation et leur configuration sont documentées dans [RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills).

## 7. Confidentialité et restitution

Ne pas enregistrer de tokens, secrets, détails personnels inutiles, données sensibles ni transcription privée. Journaliser des faits, tests exécutés et résultats réels ; ne pas inventer les preuves. Le bot Discord lit actuellement `main` à heure configurée (09:00 Europe/Paris par défaut), publie les activités actives et les clôtures récemment mises à jour : une fiche uniquement locale ou sur une branche PR n'apparaît pas dans ce récapitulatif.
