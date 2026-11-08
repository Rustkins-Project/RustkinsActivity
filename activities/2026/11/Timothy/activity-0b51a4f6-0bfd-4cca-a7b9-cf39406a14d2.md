---
agent: codex
author: T-Rogier
finished_at: 2026-11-08T19:07:44Z
id: activity-0b51a4f6-0bfd-4cca-a7b9-cf39406a14d2
profile: Timothy
pull_requests:
- https://github.com/Rustkins-Project/RustkinsSkills/pull/9
related_docs: []
repositories:
- Rustkins-Project/RustkinsSkills
started_at: 2026-11-08T19:02:26Z
status: completed
title: 'Jalon 6 : skill rustkins-knowledge'
tracked_minutes: null
type: feature
updated_at: 2026-11-08T19:07:44Z
work_item_id: null
---

# Jalon 6 : skill rustkins-knowledge

## Résumé

Implémenter rustkins-knowledge pour rechercher les sources canoniques et proposer les contributions documentaires par PR selon les statuts et la gouvernance de RustkinsDocs. Fin : skill installable, vérifications et PR normale ouverte sans fusion.

## Journal

- PR #8 fusionnée ; spécification du jalon 6, conventions, templates, schémas et index RustkinsDocs relus.
<!-- rustkins:event:c2dbf803-0670-4cb7-9911-6125dfc603d5:0 -->
- 2026-11-08T19:07:44Z — Skill rustkins-knowledge, deux guides et coordination Work/Ask team ajoutés. Commit cbe1776 publié sur feat/rustkins-knowledge-skill ; PR #9 ouverte sur main.
<!-- rustkins:event:c2dbf803-0670-4cb7-9911-6125dfc603d5:3 -->
- 2026-11-08T19:07:44Z — Statut : in_progress → completed. Skill et guides livrés, vérifications réussies et PR #9 ouverte sans fusion.

## Blocages et dépendances

Aucun.

## Résultat et vérifications

PR #9 ouverte, non draft, sur main ; corps distant identique au fichier UTF-8. 47 tests Windows et 47 tests Linux réussis ; validation du skill réussie ; 16 liens locaux vérifiés, git diff --check réussi. Lecture du clone RustkinsDocs propre et à jour ac21e01, recherche Scheduler effectuée ; aucune ADR indépendante dans decisions/ à cette révision. install.py --check reconnaît rustkins-knowledge ; extension azure-devops absente localement pour rustkins-boards. Aucun check GitHub publié sur la branche. Aucune contribution ADR réelle ni mutation Azure pour ce jalon ; recette documentaire de bout en bout à conduire sur une demande précise.

