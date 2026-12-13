# LarpChess

Un mod pour [LARP](https://github.com/larpcity/larp) (GTA 6 sur PC) : propose une partie d'échecs à
presque n'importe quel passant, et joue-la sur place pendant que le monde continue de vivre autour.

*A mod for LARP (GTA 6 on PC): challenge almost any pedestrian to a game of chess, played on the
spot while the world goes on around you. The in-game texts are in French for now; the code and its
comments are in English.*

![L'échiquier pendant une partie](apercu/partie.png)

**État : v0.2.1, expérimental.** Testé avec LARP v1.3.1 et la version 1.0.2.1 du jeu. La réservation
de la manette dépend de cette version du jeu ; avec une autre, le mod se rabat sur une lecture
simple de la manette et ton personnage bouge en même temps que le curseur.

## Jouer

1. Vise un passant avec **LT**, à quelques mètres.
2. Appuie sur la **croix directionnelle droite** (ou **F11** au clavier) pour lui proposer une partie.
3. Il accepte ou refuse. Il refuse toujours si tu es armé, recherché, ou s'il est pressé.
4. S'il accepte, l'échiquier s'affiche à droite de l'écran, avec les deux pendules (10 min + 1 s).

| Manette | Effet |
|---|---|
| Croix ou stick gauche | déplacer le curseur |
| A | prendre une pièce, puis la poser |
| B | reposer la pièce |
| Y, deux fois | abandonner |

La partie s'interrompt si toi ou ton adversaire êtes attaqués, ou s'il s'enfuit. Un pion qui arrive
au bout devient toujours une dame pour l'instant.

## L'adversaire

Avec [Maia](https://github.com/CSSLab/maia-chess), le passant joue comme un humain d'un niveau
donné, de 1100 à 1900 Elo ; chaque passant a le sien. Maia tourne dans
[Lc0](https://github.com/LeelaChessZero/lc0), que le mod lance à côté du jeu le temps d'une partie.

Sans Maia, un petit adversaire intégré joue à sa place. Il est nettement moins bon.

## Installer

Il faut [Rust](https://rustup.rs) et les outils de compilation de Visual Studio (MSVC).

```powershell
.\installer.ps1 -Larp "C:\Games\larp"
```

Le script compile le mod et son chargeur, puis les copie dans le dossier `mods` de LARP. Il refuse
de tourner tant que le jeu est ouvert. Pour tout enlever : `.\installer.ps1 -Desinstaller`.

### Ajouter Maia (facultatif)

Lc0 et les réseaux Maia ne sont pas dans ce dépôt. Avant de lancer l'installateur, crée un dossier
`maia` à la racine et mets-y :

- depuis l'archive `lc0-v0.32.1-windows-cpu-dnnl.zip` des
  [versions de Lc0](https://github.com/LeelaChessZero/lc0/releases) : `lc0.exe`, `dnnl.dll`,
  `mimalloc-override.dll` et `mimalloc-redirect.dll` ;
- depuis la [version 1.0 de Maia](https://github.com/CSSLab/maia-chess/releases/tag/v1.0) : les neuf
  fichiers `maia-1100.pb.gz` à `maia-1900.pb.gz`.

L'installateur les copie alors avec le mod.

## Réglages

Tout se règle dans `mods\LarpChess\mods\larp_chess.toml`, lu au lancement du jeu : chances qu'un
passant accepte, cadence, place et taille de l'échiquier, Maia ou non, touche du clavier. Chaque
réglage y est expliqué.

En cas de souci, mets `debug = true` et regarde `mods\LarpChess\zrox.log`.

## Ce que contient le dépôt

| Dossier | Contenu |
|---|---|
| `core` | Les échecs sans le jeu : règles, déroulement d'une partie, dessin de l'échiquier, dialogue avec Lc0. Se teste seul avec `cargo test`. |
| `mod` | Le mod lui-même : passants, manette, affichage dans le jeu. |
| `loader` | `LarpChess.dll`, que LARP charge et qui branche le mod dans le jeu. |
| `zrox` | Une copie de Z-ROX 0.2.7, le cadre sur lequel le mod est construit. |
| `CONCEPTION.md` | Les idées et la feuille de route. |

## Crédits et licence

- **Z-ROX** (GPL-3.0-or-later) : le cadre de mods, copié dans `zrox` avec une petite addition
  (`ui::extent`, la taille de l'interface du jeu).
- **LarpFPV** (GPL-3.0-or-later) : le chargeur et la réservation de la manette en sont adaptés.
- **Lc0** (GPL-3.0) et **Maia** (GPL-3.0) : l'adversaire, à télécharger à part.

LarpChess est distribué sous licence **GPL-3.0-or-later** (voir `LICENSE`).

Le code a été écrit en grande partie avec l'aide d'une IA (Claude), puis essayé en jeu.

Ce projet n'est lié ni à Rockstar Games ni à Take-Two Interactive, et ne contient aucun fichier
du jeu.
