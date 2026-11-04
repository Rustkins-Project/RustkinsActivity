---
id: "activity-test-20261104-timothy-07"
title: "[TEST] Clarifier le contrat de l'outbox PostgreSQL"
profile: "Timothy"
author: "T-Rogier"
agent: "test-fixture"
repository: "Rustkins-Project/RustkinsDocs"
type: "feature"
status: "blocked"
work_item_id: null
started_at: "2026-11-02T09:07:00Z"
updated_at: "2026-11-04T16:07:00Z"
finished_at: null
tracked_minutes: null
pull_requests: []
related_docs: ["https://github.com/Rustkins-Project/RustkinsDocs/blob/main/docs/architecture/components/messaging/02-rabbitmq-architecture.md"]
---

# [TEST] Clarifier le contrat de l'outbox PostgreSQL

## Résumé

Scénario fictif Rustkins : Définir la publication durable des JobRun vers RabbitMQ sans perdre un dispatch. Référence : https://github.com/Rustkins-Project/RustkinsDocs/blob/main/docs/architecture/components/messaging/02-rabbitmq-architecture.md. Aucun travail réel n'est déclaré.

## Journal

- 2026-11-02T09:07:00Z — Préparation simulée : Définir la publication durable des JobRun vers RabbitMQ sans perdre un dispatch.
- 2026-11-04T16:07:00Z — Vérification envisagée : La transaction crée le JobRun et le message outbox avant toute publication au broker.

## Blocages et dépendances

Blocage simulé : La règle de reprise après publication sans confirmation reste à arbitrer. Aucune décision réelle n'est enregistrée.

## Résultat et vérifications

Résultat attendu dans ce scénario : Contrat de reprise et d'idempotence arrêté. Aucun travail réel n'est déclaré.
