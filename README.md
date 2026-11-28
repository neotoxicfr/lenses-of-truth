<div align="center">

<img src="assets/icone.png" width="140" alt="Lenses of Truth icon: golden spectacles">

# Lenses of Truth

**Everything left to find in your *Ocarina of Time* remake playthrough, live: where it is, what it takes,
and what you can do right now.**

[![Release](https://img.shields.io/github/v/release/neotoxicfr/lenses-of-truth?color=d8a840)](https://github.com/neotoxicfr/lenses-of-truth/releases/latest)
[![CI](https://github.com/neotoxicfr/lenses-of-truth/actions/workflows/ci.yml/badge.svg)](https://github.com/neotoxicfr/lenses-of-truth/actions/workflows/ci.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?logo=windows&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-Wayland%20%7C%20X11-fcc624?logo=linux&logoColor=black)
![Read only](https://img.shields.io/badge/saves-read%20only-7f9d53)
[![License](https://img.shields.io/badge/license-MIT-56643a)](LICENSE)

<img src="docs/screenshot.png" width="860" alt="The Lenses of Truth window: progress bars at the top, chapters on the left, the items left in the current chapter on the right">

**[Download](#download)** · **[Getting started](#getting-started)** · **[Using it](#using-it)** · **[FAQ](#faq)** · **[Building](#building)**

</div>

---

## What it does

Keep it open next to the game. Lenses of Truth reads your most recent Longshot
save the moment the game writes it, and lists everything still out there, each with where it is and what you need
for it.

| | |
|---|---|
| 📦 **The whole 100 %** | 414 items: chests, Gold Skulltulas, Pieces of Heart, Great Fairies, Big Poes, magic beans, the Skulltula House rewards, the trading sequences, the story and the side quests. |
| ● ○ ✓ **Feasible now** | Each item checks its requirements against your save: items, songs, adult age, Epona, rupees, Gold Skulltula tokens, story progress and access to the area. One tick hides everything you cannot do yet. |
| 📊 **Done / feasible / total** | Double progress bars and counts such as `7/9/13`: what you have done, what you could do right now, and the total. |
| 🧭 **By chapter or by area** | Follow the story chapter by chapter, or browse the places in the order the story leads you there, each grouped by kind (chests, Skulltulas, quests…). An option follows the area you are in. |
| ✨ **Just done** | What you picked up since the window opened, always in view, plus your hearts, magic, tokens, rupees and current location. |
| 🌐 **English or French** | Auto follows the Longshot launcher's language, else the system's; or pick one in the settings. Names are the game's own. |
| 🎨 **Longshot's look** | The launcher's colours, fonts and colour stripe, framed in your profile colour. |
| 🔒 **Read only** | It never touches a save. The only file it writes is its own settings file. |

## Download

Take the archive for your system from the [latest release](https://github.com/neotoxicfr/lenses-of-truth/releases/latest):

| System | Archive | Inside |
|---|---|---|
| Windows 10 / 11 (64-bit) | `lenses-of-truth-vX.Y.Z-windows-x86_64.zip` | `lenses-of-truth.exe` (the window), `lenses-of-truth-console.exe` (text) |
| Linux (64-bit, Wayland or X11) | `lenses-of-truth-vX.Y.Z-linux-x86_64.tar.gz` | the two programs, the icon, a menu entry and `install-linux.sh` |

`SHA256SUMS.txt` lists the checksums of both archives. Each program is a single file: the catalogue is built in.

## Getting started

**Windows.** Unzip the folder anywhere you can write to (your Desktop or Documents, not `Program Files`) and run
`lenses-of-truth.exe`. Windows SmartScreen may warn about an unknown publisher the first time: **More info**, then
**Run anyway**.

**Linux.** Unpack the archive and run `./install-linux.sh`: it puts the programs in `~/.local/bin` and adds
*Lenses of Truth* to your applications menu, for your user only (no root needed). Or run `./lenses-of-truth` straight
from the folder.

Then play: the window finds your saves on its own and refreshes each time the game saves.

| | Where it looks |
|---|---|
| Windows | `%APPDATA%\Longshot`, and the Longshot launcher's profiles (`LONGSHOT_LAUNCHER_HOME`) |
| Linux | `~/.local/share/longshot/profiles` (or `$XDG_DATA_HOME/longshot/profiles`), and the profiles of `LONGSHOT_LAUNCHER_HOME` if set |

Saves somewhere else? Click **Settings** and paste your profile's `saves` folder, or the folder that holds the
`slot_00`, `slot_01`… folders (the search goes four folder levels down, no further): the window tells you at once how
many slots it found.

## Using it

- **Chapter / Area**, top left: by chapter, the story comes first, then each place; by area, each place is grouped
  by kind, what you can do now first.
- **Everything missing so far**: what is left from the past chapters up to the current one, in one list.
- **Only what is feasible**: hides what needs an item, a song or the adult age you do not have yet.
- **Also show what is done**: brings back the ticked items.
- **Search**: by item, place or anything in the description.
- **Settings**: language (Auto, English, French), *follow the area you are in*, and the save folder.

The window remembers its place and size. Settings live in `lenses-of-truth-reglages.txt`, next to the program.

`lenses-of-truth-console` prints the same overview as text in a terminal, redrawn as you play (`--une-fois` for a
single print, `--lignes N` for a longer list).

## FAQ

**Can it break my save?** No. It only reads `progress.sav` and `caption.sav`, never writes them, and keeps working
while the game writes.

**Does it spoil the game?** It names every item left and how to get it, as a walkthrough would. The story steps
show up chapter by chapter, and you choose what to look at.

**An item says "not feasible yet" but I can get it.** The requirements come from walkthroughs of the remake, and from
the 1998 game where the remake ones say nothing. Open an issue with the item and what you saw in game: the catalogue
is fixed line by line.

**Does it need the internet, or the game files?** No. Everything it needs is built into the program; it never
connects anywhere.

**Longshot's launcher lives somewhere unusual.** Add a line `lanceur=PATH` to the settings file, PATH being the folder
with `launcher-settings.json`: the language and the profile colour come from there.

## Building

Rust 1.95 or newer (edition 2024): on Windows with the MSVC toolchain, on Linux with the usual window libraries of a desktop
install (on Debian or Ubuntu: `libxkbcommon-dev` and the `libxcb-*-dev` packages).

```sh
cargo build --release
```

The programs land in `target/release`. On Windows, `build.rs` links the icon into both executables from
`assets/icone.res` (drawn by `scripts/icone.ps1`, no extra tool needed); on Linux the window sets its own icon, and
`scripts/install-linux.sh` installs a build from the repository too.

Before a commit, run every check (rustfmt, clippy with warnings denied, the tests, unused dependencies, licences,
known vulnerabilities and dependency sources):

```sh
sh scripts/ci.sh
```

GitHub Actions runs the same checks on Windows and Linux for each pull request, and a `vX.Y.Z` tag builds both
archives and publishes the release.

## How it works

```text
progress.sav ──► src/lib.rs ──► what is done ──────────┐
                   │                                    ├──► src/main.rs (window) · src/bin/…-console.rs (text)
catalogue.tsv ─────┴──────────► what is feasible now ───┘
```

- **Saves.** A header, then (hash, value) pairs grouped in sections, then the 64-bit keys of the objects already
  taken in the world. `src/lib.rs` picks the most recently written `progress.sav`, reads it, and tells for each item
  whether it is done and whether it is feasible.
- **Catalogue.** `catalogue.tsv` holds the 414 items, one per line: chapter, area, name and how to get it (French and
  English), the "done" test (a save flag, a quest step, a placed object) and the "feasible" tests (paths, each a list
  of requirements, each a set of alternatives). It is built into the program; `--catalogue PATH` loads another one,
  to try a change without rebuilding.
- **Window.** [egui](https://github.com/emilk/egui) through eframe; `src/theme.rs` holds the launcher's palette, read
  from its source.

| Path | |
|---|---|
| `src/lib.rs` | Save and catalogue reading, done and feasible checks, settings |
| `src/main.rs` | The window |
| `src/theme.rs` | Longshot launcher look |
| `src/bin/lenses-of-truth-console.rs` | Text version |
| `catalogue.tsv` | The 414 items and their requirements |
| `assets/` | Icon (`.png`, `.ico`, `.res`), Linux menu entry, Inter fonts |
| `scripts/` | Local checks, Linux install, icon drawing |

## Contributing

Bug reports, catalogue fixes and ideas are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Security issues go
through [private reporting](SECURITY.md).

## License

[MIT](LICENSE). The Inter fonts are under the SIL Open Font License 1.1
([`assets/Inter-LICENSE.txt`](assets/Inter-LICENSE.txt)).

No game file, asset or save is included: the catalogue holds names, facts and the save identifiers to read.
*The Legend of Zelda* and *Ocarina of Time* are trademarks of Nintendo. This project is not affiliated with or endorsed
by Nintendo or by the Longshot project.
