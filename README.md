# LarpChess

A mod for [LARP](https://github.com/larpcity/larp) (GTA 6 on PC): challenge almost any pedestrian
to a game of chess, and play it on the spot while the world goes on around you.

*Un mod pour LARP (GTA 6 sur PC) : propose une partie d'échecs à presque n'importe quel passant.
Les messages du jeu sont en anglais par défaut ; mets `language = "fr"` dans les réglages pour les
avoir en français.*

![The board during a game](apercu/partie.png)

**Status: v0.5.2, experimental.** Tested with LARP v1.3.1 and game build 1.0.2.1. Keeping the
controller away from your character depends on that game build; with another one the mod falls
back to simply reading the controller, and your character moves along with the cursor.

## How to play

1. Aim at a pedestrian a few metres away with **LT**.
2. Press **D-pad Right** to challenge them to a game. A "CHESS" line shows above the game's own
   list of buttons at the bottom right while you can.
3. They accept or turn you down. They always refuse if you are armed, if you have a Wanted Level,
   or if they are in a hurry.
4. If they accept, the board comes up on the right of the screen with both clocks (10 min + 1 s).
   A pedestrian who was sitting is left seated, and so are you if you sat down before asking
   (sit next to someone on a bench, then challenge them).

| Controller | Keyboard and mouse (LARP's Classic PC keys) | What it does |
|---|---|---|
| LT + D-pad Right | Right Mouse Button (or `Z`) + Right Arrow | challenge the pedestrian you aim at |
| D-pad or Left Stick | Arrow keys or `W` `A` `S` `D` | move the cursor |
| A | `Enter` or `Space` | pick up a piece, then place it |
| B | `Ctrl` or `Backspace` | put the piece back |
| Y, twice | `F` or `E`, twice | resign |

The mod has no keys of its own: on the keyboard it follows whatever you bound to those controller
buttons in LARP (`F10` → Controls). The keyboard has not been tried in game yet.

When a pawn reaches the last rank, choose what it becomes with the D-pad (queen, knight, rook or
bishop), then confirm with A; B takes the move back.

The game is called off if you or your opponent are attacked, if you draw a weapon, or if your
opponent runs away.

Pedestrians do not all take the result the same way. Most are good sports; some gloat when they
win, some walk off in a huff when they lose, and a few sore losers go for you. Set
`sore_losers = false` in the settings if you would rather not be attacked.

An opponent who is far behind and sees no way back resigns, as people do: strong players once
they are a rook down, weak ones only a queen down and after a few more moves. One pedestrian in
four never resigns (`stubborn_percent`); `resigns = false` has every game played to the end.

What a pedestrian says is shown in the hint box at the top left. Set `subtitles = true` to have it
as a subtitle instead (the game only shows subtitles if they are turned on in its settings).

## The opponent

With [Maia](https://github.com/CSSLab/maia-chess) the pedestrian plays the way people of a given
strength do, from 600 to 1900 Elo; each pedestrian has its own. Maia itself starts at 1100: a
weaker pedestrian is Maia 1100 made careless, so that it plays the rarer, worse moves people play
more often. Those lower ratings are estimates (steps of about 100 points, measured over a thousand
games each against Maia 1100). The `weakest` and `strongest` settings narrow the range. Maia runs in
[Lc0](https://github.com/LeelaChessZero/lc0), which the mod starts beside the game for the length
of a game.

Without Maia a small built-in opponent plays instead. It is clearly weaker.

## Installing

You need [Rust](https://rustup.rs) and the Visual Studio build tools (MSVC).

```powershell
.\installer.ps1 -Larp "C:\Games\larp"
```

The script builds the mod and its loader, then copies them into LARP's `mods` folder. It refuses to
run while the game is open. To remove everything: `.\installer.ps1 -Uninstall`.

### Adding Maia (optional)

Lc0 and the Maia networks are not in this repository. Before running the installer, create a `maia`
folder at the root and put in it:

- from the `lc0-v0.32.1-windows-cpu-dnnl.zip` archive of the
  [Lc0 releases](https://github.com/LeelaChessZero/lc0/releases): `lc0.exe`, `dnnl.dll`,
  `mimalloc-override.dll` and `mimalloc-redirect.dll`;
- from [Maia v1.0](https://github.com/CSSLab/maia-chess/releases/tag/v1.0): the nine files
  `maia-1100.pb.gz` to `maia-1900.pb.gz`.

The installer then copies them along with the mod.

## Settings

Everything is set in `mods\LarpChess\mods\larp_chess.toml`, read when the game starts: how often a
pedestrian accepts, the clock, where the board is and how large, Maia or not, the language of the
messages (`"en"` or `"fr"`). Each setting is explained there.

If something goes wrong, set `debug = true` and look at `mods\LarpChess\zrox.log`.

## What is in the repository

| Folder | Contents |
|---|---|
| `core` | Chess without the game: the rules, how a game goes, drawing the board, talking to Lc0. Tested on its own with `cargo test`. |
| `mod` | The mod itself: pedestrians, controller, display in the game. |
| `loader` | `LarpChess.dll`, which LARP loads and which links the mod into the game. |
| `zrox` | A copy of Z-ROX 0.2.7, the framework the mod is built on. |
| `CONCEPTION.md` | Design notes and the roadmap (in French). |

## Credits and licence

- **Z-ROX** (GPL-3.0-or-later): the mod framework, copied into `zrox` with one small addition
  (`ui::extent`, the size of the game's interface).
- **LarpFPV** (GPL-3.0-or-later): the loader and the controller hold are adapted from it.
- **Lc0** (GPL-3.0) and **Maia** (GPL-3.0): the opponent, to be downloaded separately.

LarpChess is distributed under the **GPL-3.0-or-later** licence (see `LICENSE`).

Most of the code was written with the help of an AI (Claude), then tried in game.

This project is not affiliated with Rockstar Games or Take-Two Interactive, and contains no game
files.
