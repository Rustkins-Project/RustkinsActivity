# Format et workflow des activités

## 1. Rôle du dépôt

RustkinsActivity est le **journal des interventions** de l'équipe et des agents Codex / Claude Code. Il complète Azure Boards sans le dupliquer.

- **Azure Boards** : source de vérité pour Epics, Features, User Stories, Tasks, Bugs, états officiels, assignations, itérations et KPI.
- **GitHub** : source de vérité pour code, commits et pull requests.
- **RustkinsDocs** : spécifications, décisions validées et connaissances partagées.
- **RustkinsActivity** : contexte, chronologie, résultats et blocages des interventions.

Une activité peut être liée à un work item Azure, mais n'a pas besoin de l'être. Un work item peut être lié à plusieurs activités successives ou parallèles.

## 2. Chemin, profil et identifiant

Format : `activities/YYYY/MM/<Profil>/<id>.md`

Exemples de chemins : `activities/2026/11/Timothy/activity-001.md` et `activities/2026/11/Alexis/activity-002.md`. Ce sont des illustrations ; ne pas créer d'activités fictives.

- `YYYY/MM` représente le mois de **début** de l'activité, en UTC. Le fichier ne change pas de dossier si l'activité se prolonge un autre mois.
- `<Profil>` est le nom stable du dossier de la personne (ex. `Timothy`, `Alexis`) ; il doit correspondre exactement au champ `profile`.
- `author` contient le **login GitHub réel** de cette personne, qui peut être différent de son profil lisible.
- `id` ne change jamais. Pour éviter des doublons entre profils ou mois, utiliser de préférence `activity-<UUID>` ou `activity-<ULID>`. La forme courte `activity-001` est réservée aux exemples si l'unicité globale n'est pas assurée.
- Le nom du fichier doit être exactement `<id>.md`. Le chemin complet demeure la référence la plus fiable pour retrouver une activité.
- Les dossiers n'existent dans Git que s'ils contiennent un fichier ; les profils initiaux ont donc un `.gitkeep`.

## 3. Frontmatter et validation

Chaque fichier est un Markdown avec un **frontmatter YAML** délimité par `---`, suivi de sections libres.

Le contrat formel est `schemas/activity.schema.json` (JSON Schema Draft 2020-12). Il valide les métadonnées **après extraction/parsing du YAML** ; il ne valide pas à lui seul les sections Markdown, la correspondance chemin/profil/identifiant, l'ordre réel des timestamps ou l'existence des URLs et work items.

Champs principaux :

| Champ | Signification |
| --- | --- |
| `id`, `title`, `profile`, `author` | Identité de l'activité et responsable |
| `agent`, `repository`, `type` | Contexte de réalisation |
| `status` | État propre à l'activité, indépendant d'Azure |
| `work_item_id` | ID numérique Azure Boards ou `null` |
| `started_at`, `updated_at`, `finished_at` | Dates ISO 8601 avec fuseau horaire (UTC conseillé) |
| `tracked_minutes` | Durée réellement suivie, facultative (`null` par défaut) |
| `pull_requests`, `related_docs` | URLs de références, vides au départ |

`finished_at` reste `null` pour les états non terminaux. Il est requis pour `completed` et `abandoned`. Mettre à jour `updated_at` lors d'une modification significative.

## 4. Types et états

Types : `quick_task` (petite intervention), `feature`, `bugfix`, `maintenance`, `documentation`, `research`, `other`.

États et transitions recommandées :

| État | Usage |
| --- | --- |
| `in_progress` | Intervention en cours |
| `blocked` | Intervention bloquée par une dépendance ou une décision |
| `paused` | Intervention volontairement mise en attente |
| `completed` | Intervention achevée et vérifiée |
| `abandoned` | Intervention abandonnée avec raison documentée |

Une intervention `blocked` ou `paused` peut revenir à `in_progress`. Une activité terminée est normalement immuable, sauf correction justifiée du journal. Les critères exacts de *Definition of Done* Azure seront définis séparément.

## 5. Cycle de vie recommandé

1. **Démarrage** : rechercher une activité existante correspondant au travail et consulter Azure Boards si le sujet justifie un ticket. Le skill peut déterminer si une Task ou Bug est nécessaire, mais doit rechercher un élément existant avant d'en créer un.
2. **Besoin absent du backlog** : si une nouvelle User Story est proposée, demander explicitement une validation humaine avant de la créer.
3. **Création du journal** : générer une fiche à partir du template ; renseigner identité, contexte, dates et lien Azure éventuel. Les petites interventions peuvent rester sans ticket.
4. **Développement** : compléter le journal avec les étapes significatives, résultats de tests, décisions ou blocages ; référencer les PR. Ne pas publier une retranscription complète des échanges IA.
5. **Pause ou blocage** : conserver l'activité ouverte, expliciter la cause et les prochaines actions.
6. **Fin d'intervention** : vérifier le résultat et passer l'activité à `completed` ou `abandoned`, avec `finished_at`. La fin d'une conversation ou d'un tour d'agent ne déclenche pas automatiquement cette transition.
7. **Azure Boards** : ne clôturer une Task ou une User Story qu'après vérification de sa Definition of Done et des critères d'acceptation propres à ce work item. Une activité achevée ne suffit pas.
8. **Restitution** : le bot pourra lire les journaux et les données Azure pour produire des récapitulatifs sans considérer les journaux comme le backlog officiel.

## 6. Règles de publication et de synchronisation

- Utiliser des clones de lecture mis à jour par `git pull --ff-only` au début d'une session et éventuellement de façon périodique. Ne pas lancer de pull automatique dans un arbre de travail contenant des changements non publiés.
- Ne jamais pousser de force sur une branche partagée ni écraser silencieusement une modification concurrente.
- La politique de publication des activités (**PR systématique, PR ouverte pendant l'intervention, ou écriture contrôlée sur une branche commune**) reste à choisir avec l'équipe. Ce dépôt n'impose pas encore de politique automatique.
- Les scripts et skills devront éviter de créer deux fiches pour la même intervention, et gérer les conflits ou les échecs Git sans annoncer faussement une écriture réussie.
- Un contrôle CI pourra ultérieurement valider le YAML, le schéma, le profil, l'emplacement du fichier et les rubriques obligatoires.

## 7. Confidentialité et temps passé

Ne pas enregistrer de secrets, jetons, informations personnelles inutiles ou contenu confidentiel issu des conversations.

`tracked_minutes` indique uniquement du temps effectivement mesuré ou renseigné : la différence `finished_at - started_at` mesure le temps écoulé, **pas** nécessairement le temps de travail. En l'absence de mesure, conserver `null`.
