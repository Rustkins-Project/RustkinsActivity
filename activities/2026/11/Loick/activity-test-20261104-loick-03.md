---
id: "activity-test-20261104-loick-03"
title: "[TEST] Vérifier l'ordre des steps et les codes de retour"
profile: "Loick"
author: "SOSZYNSKI"
agent: "test-fixture"
repository: "Rustkins-Project/RustkinsDocs"
type: "bugfix"
status: "in_progress"
work_item_id: null
started_at: "2026-11-02T09:03:00Z"
updated_at: "2026-11-04T16:03:00Z"
finished_at: null
tracked_minutes: null
pull_requests: []
related_docs: ["https://github.com/Rustkins-Project/RustkinsDocs/blob/main/docs/architecture/components/worker/09-worker-architecture.md"]
---

# [TEST] Vérifier l'ordre des steps et les codes de retour

## Résumé

Scénario fictif Rustkins : Exécuter les steps dans l'ordre et arrêter le job au premier échec bloquant. Référence : https://github.com/Rustkins-Project/RustkinsDocs/blob/main/docs/architecture/components/worker/09-worker-architecture.md. Aucun travail réel n'est déclaré.

## Journal

- 2026-11-02T09:03:00Z — Préparation simulée : Exécuter les steps dans l'ordre et arrêter le job au premier échec bloquant.
- 2026-11-04T16:03:00Z — Vérification envisagée : Chaque StepRun conserve son exit code et les steps non lancées restent visibles.

## Blocages et dépendances

Aucun blocage réel ; cette fiche est un jeu de test.

## Résultat et vérifications

Résultat attendu dans ce scénario : Règles d'exécution séquentielle précisées. Aucun travail réel n'est déclaré.
