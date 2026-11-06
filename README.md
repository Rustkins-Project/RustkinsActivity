# RustkinsActivity

Journal d'activités partagé de l'équipe de développement Rustkins. Ce dépôt conserve **ce qui a été fait, par qui, dans quel contexte et avec quels résultats**, que le travail dispose ou non d'un ticket Azure Boards.

Ce dépôt **ne remplace pas Azure Boards** : les User Stories, Tasks, Bugs, états officiels, itérations et indicateurs de sprint restent gérés dans Azure DevOps. Les sources de code et les pull requests restent sur GitHub ; la documentation et les décisions durables sont conservées dans RustkinsDocs.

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
- Aucun outil exécutable de publication, hook Git ou skill n'est encore fourni par ce dépôt : leur réalisation est décrite dans le plan d'implémentation.
