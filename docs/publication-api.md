# Publication Git locale

Le module `rustkins_activity::publication::Publisher` publie un brouillon de phase 2 sur `origin/main`. Codex et Claude Code doivent recevoir **la même racine de clone et le même dossier de brouillons** pour un développeur. Le dossier de brouillons doit être persistant, configurable et situé hors du working tree. L'identité humaine (`profile`, `author`) et le client créateur (`agent`) restent dans la fiche préparée ; Git utilise `user.name` et `user.email` du clone pour le commit.

```rust
use rustkins_activity::publication::Publisher;

let publisher = Publisher::new(clone_root, drafts_root)?;
let commit = publisher.publish(operation_id)?; // SHA confirmé sur origin/main
// Après une interruption : publisher.recover()?;
# Ok::<(), rustkins_activity::publication::PublishError>(())
```

Depuis un clone partagé **sur `main`**, avec `git config user.name/user.email` renseignés, le hook installé par `cargo activity setup` et `RUSTKINS_DRAFTS_DIR` ([définition](../README.md#commandes-de-la-cli)) pointant vers le dossier persistant hors clone (sinon, ajouter `--drafts-dir <dossier>`) :

```bash
cargo activity publish <operation_id>
cargo activity recover
```

`publish` reprend d'abord toute transaction locale `publishing` ou `committed_local` dans le même dossier. `recover` reprend toutes ces transactions ; un brouillon encore `prepared` se relance avec `publish <operation_id>`. `needs_resolution` conserve le brouillon et demande une décision explicite ; après correction de l'intention, le contrat de phase 2 permet `set_state(operation_id, Prepared)`. Une erreur réseau ne signifie jamais « publié » : relancer la même commande après retour du réseau. La sortie n'annonce un SHA que lorsque le commit portant l'ID d'opération est trouvé dans `origin/main` après `fetch`.

Le moteur ouvre un verrou OS dans le répertoire Git commun au clone, avec deux secondes d'attente au maximum. Il vérifie `main`, le hook, l'identité Git, l'arbre de travail et les commits locaux avant de créer une publication. Il n'accepte aucune modification ni aucun commit local inconnu. En reprise, il ne restaure un fichier/index que si **l'unique changement** correspond exactement au candidat recalculé depuis le brouillon et la version `HEAD`. Les autres changements restent intacts et bloquent la transaction. Le verrou est libéré par l'OS si le processus meurt.

Après `fetch`, le moteur avance `main` uniquement en fast-forward, applique `Draft::apply` sur la dernière version, indexe uniquement le chemin de la fiche, lance le validateur de phase 1 sur l'index, crée un commit avec le hook actif et pousse sans force. Une avance distante entre le commit et le push provoque une reconstruction depuis le brouillon, avec trois tentatives de push au maximum. Un refus de push sans avance distante conserve `committed_local` pour une nouvelle tentative. Le SHA du blob de base signale un changement de version ; les préconditions ciblées de la phase 2 tranchent ensuite sa compatibilité. Le commit local est identifié par `Rustkins-Activity-Operation: <operation_id>` ; il peut être poussé ou reconstruit après interruption.

Les états durables sont `prepared`, `publishing`, `committed_local`, `published` et `needs_resolution`. `published` exige la présence confirmée de l'ID de commit sur le distant. Le moteur ne recherche pas de doublons sémantiques d'activités ; cette étape reste avant la préparation, dans le skill RustkinsActivity de [RustkinsSkills](https://github.com/Rustkins-Project/RustkinsSkills). Il ne publie que les fiches `activities/**` ; les changements de schéma, documentation, code et hook passent toujours par PR. Le hook local ne protège pas contre un push manuel qui le contourne. L'écriture du document est atomique lorsque le répertoire Git et le working tree sont sur le même système de fichiers ; une modification manuelle concurrente non coopérative peut encore imposer une résolution manuelle.
