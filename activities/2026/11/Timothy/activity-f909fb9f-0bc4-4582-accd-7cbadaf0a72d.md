---
agent: codex
author: T-Rogier
finished_at: 2026-11-08T18:43:14Z
id: activity-f909fb9f-0bc4-4582-accd-7cbadaf0a72d
profile: Timothy
pull_requests:
- https://github.com/Rustkins-Project/RustkinsSkills/pull/8
related_docs: []
repositories:
- Rustkins-Project/RustkinsSkills
started_at: 2026-11-08T18:35:03Z
status: completed
title: 'Jalon 5 : skill rustkins-ask-team'
tracked_minutes: null
type: feature
updated_at: 2026-11-08T18:43:14Z
work_item_id: null
---

# Jalon 5 : skill rustkins-ask-team

## Résumé

Implémenter rustkins-ask-team et un client HTTP durable pour les questions au bot, avec reprise idempotente, tests simulés et PR normale. Fin : tests Windows/Linux réussis et PR ouverte sans fusion.

## Journal

- PR #7 fusionnée ; contrat QuestionsController, records C# et spécification du jalon 5 relus.
<!-- rustkins:event:9bf1027d-5ac3-4f21-9759-043f57a1c75b:0 -->
- 2026-11-08T18:43:14Z — Skill rustkins-ask-team et client HTTP durable ajoutés, avec tests simulés et documentation. Commit e2f992f publié sur feat/rustkins-ask-team-skill ; PR #8 ouverte sur main.
<!-- rustkins:event:9bf1027d-5ac3-4f21-9759-043f57a1c75b:3 -->
- 2026-11-08T18:43:14Z — Statut : in_progress → completed. Client, skill, documentation et tests livrés ; PR #8 ouverte sans fusion.

## Blocages et dépendances

Aucun.

## Résultat et vérifications

PR #8 ouverte, non draft, sur main ; description distante identique au fichier UTF-8. 46 tests Windows et 46 tests Linux réussis, validation du skill et compilation Python réussies, git diff --check réussi. install.py --check reconnaît rustkins-ask-team ; extension azure-devops absente localement pour rustkins-boards. Aucun check GitHub publié sur la branche. Aucune question réelle envoyée au bot ; recette humaine de bout en bout à conduire ultérieurement.

