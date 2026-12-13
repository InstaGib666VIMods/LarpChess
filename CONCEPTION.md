# LarpChess — document de conception

Mod pour LARP (GTA 6 sur PC) : défier presque n'importe quel PNJ aux échecs, au milieu du monde vivant.

Framework visé : **Z-ROX** (celui de LarpFPV). Mod = DLL `cdylib` `no_std`, chargée depuis le dossier `mods` de LARP.

---

## Principes

- **Le monde continue autour.** Pas de pause : voitures, passants, police… tout vit pendant la partie.
- **Manette d'abord**, clavier/souris ensuite (indispensable pour les parties rapides).
- **Pour le fun** au début ; paris et argent plus tard.

---

## Déroulé d'une rencontre

1. **Viser** un PNJ avec **LT** (`g.is_aiming()`), à moins de ~4 m, dans l'axe de la caméra.
   - Exclus : personnages de mission (`!ped.is_ambient()`), PNJ morts, en voiture, en combat.
2. Une invite apparaît : **« Proposer une partie d'échecs »**.
3. Le PNJ **s'arrête et se tourne** vers le joueur.
4. Il **répond oui ou non** (voir « Acceptation »).
   - **Non** → réplique / geste, il reprend sa route. Fin.
   - **Oui** → choix du lieu, puis la partie commence.

### Acceptation (pas du hasard pur)

| Situation | Effet |
|---|---|
| PNJ qui court, fuit, conduit | refus |
| Le joueur l'a menacé avec une arme récemment | refus (et il fuit) |
| Joueur recherché par la police | forte baisse |
| Profil du PNJ (à définir : âge, type, quartier…) | plus ou moins enclin |
| Base | ~50 % (à régler) |

### Lieu de la partie

- **Assis** si un banc / une table / une chaise libre se trouve à proximité (`g.objects_near`), le PNJ et le joueur s'y rendent.
- **Debout** sinon : ils restent face à face sur place.
- Le joueur choisit quand les deux sont possibles.

---

## La partie

- **Cadence par défaut : 10 min + 1 s par coup.**
  - Plus tard : choix de la cadence, puis **négociation avec le PNJ** (certains veulent du blitz, d'autres du lent).
- **Affichage v1 : échiquier 2D en surimpression** (movie Scaleform du mod, comme l'OSD de LarpFPV), habillé comme une appli de téléphone.
  - Plus tard : vrai téléphone du jeu si on trouve comment ; échiquier 3D modélisé.
- **Commandes manette** : stick/croix pour déplacer le curseur, A pour prendre/poser, B pour annuler, menu pour abandonner/proposer nulle.
- **Commandes clavier/souris** : glisser-déposer à la souris.

### Interruptions

La partie s'arrête si :
- le joueur ou le PNJ est **attaqué** ou blessé ;
- l'un des deux **s'éloigne** trop ;
- le joueur **dégaine** une arme / monte dans un véhicule ;
- le PNJ meurt (😬).

Issue : partie **abandonnée**, pas de résultat (plus tard : le PNJ peut réclamer la victoire).

---

## L'adversaire : Maia

- **Maia** = réseau de neurones entraîné à jouer *comme un humain* d'un niveau donné (1100 → 1900 Elo).
- Tourne dans **Lc0** (`lc0.exe` + poids Maia), lancé comme processus séparé, piloté en **UCI**.
- Une seule évaluation par coup (« nodes 1 ») : très léger, pas d'impact sur les FPS.
- **Niveau par PNJ** : dérivé de son identifiant (même PNJ → même niveau), modulé par son profil.
  Le clochard du coin peut cacher un 1900.
- **Temps de réflexion simulé** : Maia répond instantanément ; on ajoute un délai humain
  (plus long dans les positions compliquées, plus court en zeitnot) pour que la pendule ait du sens.

---

## Feuille de route

| Version | Contenu |
|---|---|
| **v0.1** ✅ | Viser un PNJ + touche → il s'arrête, se tourne, répond oui/non (message à l'écran). Pas encore d'échecs. |
| **v0.2** ✅ | Échiquier 2D en surimpression, partie complète, pendule 10+1, commandes manette, manette réservée à l'échiquier pendant la partie. Adversaire **intégré** (petit moteur maison, niveau propre à chaque PNJ) en attendant Maia. Déjà là aussi : interruption si l'un des deux est blessé ou si le PNJ s'éloigne, PNJ rendu amical le temps de la rencontre. |
| **v0.2.1** ✅ (à valider en jeu) | Adversaire **Maia** (Lc0 lancé à côté du jeu par le mod, dialogue UCI), de 1100 à 1900 Elo selon le PNJ ; coup tiré parmi ceux que les humains jouent souvent. Le moteur maison reste en secours (Maia absente ou en panne). |
| **v0.3** | Choix assis/debout, animations, interruption sur arme sortie. |
| **v0.4** | Réactions de fin de partie (il s'énerve s'il perd), clavier/souris, choix de la pièce de promotion (aujourd'hui : toujours une dame). |
| **v1.x** | Choix/négociation de la cadence, paris. |
| **v2** | Parties en ligne via **Lichess** (jeton API ; vérifier que le réseau n'est pas bloqué par LARP). |
| **plus tard** | Échiquier 3D modélisé, vrai téléphone du jeu. |

---

## Questions ouvertes

- Comment détecter « le PNJ a été attaqué » de façon fiable (santé qui baisse ? tâche de combat ?).
- Quelles animations du jeu utiliser pour « assis en train de réfléchir » / « debout, bras croisés ».
- Liste des modèles de bancs/tables utilisables pour s'asseoir.
- Licence et distribution de Lc0 (GPL-3) et des poids Maia avec le mod.
