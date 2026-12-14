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
| **v0.2.2** ✅ (à valider en jeu) | Personnage du joueur entièrement immobilisé pendant la partie (le blocage de la manette expirait entre deux passages du mod). Le personnage se tourne vers son adversaire au début. Arme sortie pendant la partie : le PNJ s'enfuit, partie interrompue. |
| **v0.2.3** ✅ (à valider en jeu) | Messages en anglais par défaut, dans le style des aides du jeu (`language = "fr"` pour le français). Chaque message disparaît à son heure : le mod le retire lui-même au lieu de s'en remettre au jeu. Les répliques du passant passent en sous-titres. Touche F11 retirée : au clavier, ce sont les touches de LARP pour LT et la croix (clic droit + flèche droite). Échiquier à la bonne taille après un changement de personnage. |
| **v0.2.4** ✅ (à valider en jeu) | Un passant assis reste assis pendant la partie : le mod le reconnaît à sa hauteur au-dessus du sol et ne lui donne aucune tâche tant qu'il ne se lève pas de lui-même. Le passant qui s'éloigne est rappelé de nouveau s'il n'obéit pas. Le passant retrouve son groupe (civils) après la rencontre. |
| **v0.3** | Choix assis/debout, animations. **Bloqué** : Z-ROX 0.2.7 n'expose aucune commande d'animation ni de scénario ; il faut d'abord retrouver ces commandes dans le jeu (rétro-ingénierie, résultat incertain). |
| **v0.4** ✅ (à valider en jeu) | Choix de la pièce de promotion (dame, cavalier, tour, fou) à la croix. Réactions de fin de partie selon le caractère du passant, toujours le même pour un passant donné : beau joueur, fanfaron s'il gagne, boudeur ou mauvais perdant qui attaque s'il perd (`sore_losers = false` pour l'éviter). Clavier : par les touches de LARP. Reste à faire : jouer à la souris. |
| **v0.4.1** ✅ (à valider en jeu) | Passants plus faibles, de 600 à 1000 Elo : Maia 1100 rendue étourdie, par paliers d'environ 100 points mesurés sur mille parties chacun. Réglages `weakest` / `strongest` pour borner les niveaux, `hint = false` pour ne plus afficher l'aide en visant. |
| **v0.4.2** ✅ (à valider en jeu) | Ligne « CHESS » + croix droite ajoutée au-dessus de la liste des touches du jeu, en bas à droite, quand on vise un passant (`prompt`) ; l'aide en haut à gauche devient facultative (`hint`). Assis : le joueur assis reste assis, et le passant assis est reconnu même quand le joueur l'est aussi. Le groupe des civils s'appelle `CIV` dans ce jeu. |
| **v0.5.0** ✅ (à valider en jeu) | L'adversaire abandonne une partie perdue : très en retard en matériel, la partie vue comme perdue par Maia, plusieurs tours de suite (les forts plus tôt que les faibles ; mesuré sur 600 parties : 1 partie abandonnée sur ~300 aurait été gagnée). Un passant sur quatre n'abandonne jamais (`stubborn_percent`), `resigns = false` coupe tout. Les répliques du passant passent dans l'aide en haut à gauche (les sous-titres du jeu ne se voient que s'ils sont activés : `subtitles = true`). |
| **v0.5.1** (à valider en jeu) | Seuils d'abandon assouplis après une vraie partie (Maia 1100 ne descend guère sous -850 même avec une dame de retard). Un passant qui s'est levé de son siège puis s'éloigne est rappelé près du joueur plutôt que vers son siège (la marche vers le siège ne démarrait jamais). |
| **v0.5.2** (à valider en jeu) | Mise en page (échiquier, pendules, ligne « CHESS ») sortie dans `core/src/layout.rs` et testée : mêmes proportions de 720p à 8K, et tout tient dans l'écran du 4:3 au 32:9. Essai `phone = true` : le personnage du joueur sort son téléphone pendant la partie (le mod appuie sur la touche téléphone du jeu). Le téléphone du passant reste bloqué comme la v0.3 (aucune commande d'animation ni de scénario dans Z-ROX). |
| **v1.x** | Choix/négociation de la cadence, paris. |
| **v2** | Parties en ligne via **Lichess** (jeton API ; vérifier que le réseau n'est pas bloqué par LARP). |
| **plus tard** | Échiquier 3D modélisé, vrai téléphone du jeu. |

---

## Questions ouvertes

- Comment détecter « le PNJ a été attaqué » de façon fiable (santé qui baisse ? tâche de combat ?).
- Quelles animations du jeu utiliser pour « assis en train de réfléchir » / « debout, bras croisés ».
- Liste des modèles de bancs/tables utilisables pour s'asseoir.
- Licence et distribution de Lc0 (GPL-3) et des poids Maia avec le mod.
