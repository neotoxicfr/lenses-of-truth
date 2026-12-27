<div align="center">

<img src="assets/icone.png" width="140" alt="Lenses of Truth icon: golden spectacles">

# Lenses of Truth

**Everything left to find in your *Ocarina of Time* remake playthrough, live: where it is, what it takes,
and what you can do right now.**

[![Release](https://img.shields.io/github/v/release/neotoxicfr/lenses-of-truth?color=d8a840)](https://github.com/neotoxicfr/lenses-of-truth/releases/latest)
[![CI](https://github.com/neotoxicfr/lenses-of-truth/actions/workflows/ci.yml/badge.svg)](https://github.com/neotoxicfr/lenses-of-truth/actions/workflows/ci.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?logo=windows&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-Wayland%20%7C%20X11-fcc624?logo=linux&logoColor=black)
![Read only by default](https://img.shields.io/badge/saves-read%20only%20by%20default-7f9d53)
[![License](https://img.shields.io/badge/license-MIT-56643a)](LICENSE)

<img src="docs/screenshot.png" width="860" alt="The Lenses of Truth window: progress bars at the top, areas on the left, what you can do now on the right">

**[Download](#download)** · **[Getting started](#getting-started)** · **[Using it](#using-it)** · **[FAQ](#faq)** · **[Building](#building)**

</div>

---

## What it does

Keep it open next to the game. Lenses of Truth reads your most recent Longshot
save the moment the game writes it, and lists everything still out there, each with where it is and what you need
for it.

| | |
|---|---|
| 📦 **The whole 100 %** | 428 items: every chest one by one, Gold Skulltulas, Pieces of Heart and Heart Containers, Great Fairies, Big Poes, magic beans, the Skulltula House and minigame rewards, the trading sequences, the story and the side quests. |
| ● 🔒 ✓ **Feasible now** | Each item checks its requirements against your save: what you can get (an item, a song, the adult age, a place reached, story progress), not what you hold right now, so a line does not hide just because you need to buy something or plant a bean first. The default view shows only what you can do now. |
| 🔎 **Checked against the game** | Every item, its place, requirements and reward were checked against the game's own data. What only playing can settle is listed in [docs/in-game-checks.md](docs/in-game-checks.md). |
| 📊 **Done / feasible / total** | Double progress bars and counts such as `7/13 +2`: what you have done out of the total, and what you could do right now. |
| 🧭 **By area** | The next story steps come first, then one group per area (the one you are in on top, then those with something to do, then in the order the story leads there), each grouped by kind (chests, Skulltulas, quests…). A line that is not feasible yet says what is missing. |
| ✨ **Just done** | What you picked up since the window opened, always in view, plus your hearts, magic, Skulltulas, rupees and current location. |
| 🌐 **English or French** | Auto follows the Longshot launcher's language, else the system's; or pick one in the settings. Names are the game's own. |
| 🎨 **Longshot's look** | The launcher's colours, fonts and colour stripe, edged in your profile colour. |
| 🔒 **Read only by default** | It never touches a save unless you turn on *Change the save* in the settings. Otherwise it writes only its own settings file (and, run as an AppImage, its menu entry and icon); with it on, a ticked line also writes the save, through a temporary `.sav.lenses` file, after a copy in the `lenses-of-truth-copies` folder. |

## Download

Take the file for your system from the [latest release](https://github.com/neotoxicfr/lenses-of-truth/releases/latest).
Each one is complete: the catalogue is built in, nothing else to download.

| System | File | |
|---|---|---|
| Windows 10 / 11 (64-bit) | `lenses-of-truth-vX.Y.Z-windows-x86_64.exe` | the window, a single program to run |
| Linux, any distribution | `lenses-of-truth-vX.Y.Z-linux-x86_64.AppImage` | the window, a single file to run, no install |
| Debian, Ubuntu, Mint, Pop!_OS… | `lenses-of-truth-vX.Y.Z-linux-x86_64.deb` | installs it with its menu entry |
| Fedora, openSUSE, RHEL… | `lenses-of-truth-vX.Y.Z-linux-x86_64.rpm` | installs it with its menu entry |
| Windows, text version | `lenses-of-truth-console-vX.Y.Z-windows-x86_64.exe` | the same overview in a terminal (also in the Linux packages) |

`SHA256SUMS.txt` lists the checksum of each file.

## Getting started

**Windows.** Put `lenses-of-truth-….exe` where you like (your Desktop, a Games folder) and run it. Windows SmartScreen
may warn about an unknown publisher the first time: **More info**, then **Run anyway**.

**Linux.**
- AppImage: make it executable (`chmod +x lenses-of-truth-*.AppImage`, or *Properties › Allow executing* in your file
  manager) and run it. On first start it adds *Lenses of Truth* to your applications menu (its icon shows in the panel
  on Wayland too); to remove it, delete `~/.local/share/applications/lenses-of-truth.desktop`.
- `.deb`: `sudo apt install ./lenses-of-truth-*.deb`, or open it with your software centre.
- `.rpm`: `sudo dnf install ./lenses-of-truth-*.rpm` (Fedora), `sudo zypper install ./lenses-of-truth-*.rpm`
  (openSUSE).
- Arch and others: the AppImage, or build it (below).

Then play: the window finds your saves on its own and refreshes each time the game saves.

| | Where it looks |
|---|---|
| Windows | `%APPDATA%\Longshot`, and the Longshot launcher's profiles (`%LOCALAPPDATA%\LongshotLauncher\profiles`, or `LONGSHOT_LAUNCHER_HOME` if set) |
| Linux | `~/.local/share/longshot/profiles` (or `$XDG_DATA_HOME/longshot/profiles`), and the profiles of `LONGSHOT_LAUNCHER_HOME` if set |

Saves somewhere else? Click **Settings** and paste your profile's `saves` folder, or the folder that holds the
`slot_00`, `slot_01`… folders (the search goes four folder levels down, no further): the window tells you at once how
many slots it found.

It follows the most recent save. To follow another slot, click the slot name at the top of the window and pick it;
**Most recent** goes back to following the last one saved.

## Using it

- **Feasible / Left / All**, above the list: what you can do now, everything not done (what is behind a magic bean
  waits until the bean is planted), or the whole game, what is done last in each group.
- **Rewards filter**, next to them: tick the kinds of reward to list (one-off items, Pieces of Heart and containers, Gold
  Skulltulas, Great Fairy gifts, rupees, keys and dungeon items, ammo and upgrades, everything else); all are ticked at
  start, and the button shows how many are.
- **Areas**, left: an area shows only its lines, with `done/total` and `+feasible`, and a bar. One mark at most: ✓
  when it is finished, *here* when you are in it. **Follow** (on by default) keeps the list on the area you are in;
  choosing an area turns it off.
- **A line**: a mustard dot when it is feasible, a padlock when it is not yet, ✓ when done; its name, then one line of
  text (what is missing, what it gives, how to get it); a click opens it in full.
- **The header**: the save followed, when it was saved, hearts, magic, Skulltulas, rupees, where you are, and a gear
  for the settings; the bar under it says in words what is done, feasible now and not yet.
- **Search**: by item, place or anything in the description.
- **Settings** (the gear): language (Auto, English, French), what chests hold (shown, or hidden so that a chest shows by
  its place alone), updates, network mode, the save folder, and *Change the save*.
- **Network mode** (strictly read-only, opt-in per session): run a server on the machine playing Longshot and follow
  your saves live from another machine on the network (default TCP port `24742`). The server generates a random pairing
  token that clients must present; unauthenticated connections receive no answer and full local paths are never sent.
  - **In the window**: open **Settings › Network** — click **Start server** on the Longshot machine (it displays its
    network address `IP:24742` and pairing token), then enter both on the remote machine and click **Connect**. The
    server does not restart automatically on the next launch.
  - **From the command line**: run `lenses-of-truth-console --serve` (or `lenses-of-truth --serve`) on the Longshot
    machine (optional `[ADDR]`, `--dossier PATH`, `--token SECRET`), and
    `lenses-of-truth --connect IP:24742 --token SECRET` (or `lenses-of-truth-console --connect IP:24742 --token SECRET`)
    on the remote machine.
- **Change the save** (off by default, local only, game closed only): a click on the mark of a feasible line ticks it in
  the save, as the game itself would: the reward or the content is given (rupees within your wallet, a Piece of Heart
  that makes a heart at four, a quest that moves on…), the same as the Longshot launcher does. There is no going back,
  and a line already done or not feasible yet cannot be ticked. A copy of the save as it was is kept each time in the
  `lenses-of-truth-copies` folder next to the settings.
- **Updates**: when a newer version is out, a button appears at the top. The Windows program and the AppImage update
  themselves (downloaded from the release, checksum checked, started again); with a .deb or .rpm it opens the release page.

The window remembers its place and size. Settings live in `lenses-of-truth-reglages.txt`: next to the program on
Windows, in `~/.config/lenses-of-truth/` on Linux (or next to the program, if a copy of the file is there).

`lenses-of-truth-console` prints the same overview as text in a terminal, redrawn as you play (`--une-fois` for a
single print, `--lignes N` for a longer list, `--serve [ADDR]` to share saves read-only, `--connect HOST[:PORT] --token SECRET`
to follow a remote server).

## FAQ

**Can it break my save?** Not as it comes: it only reads `progress.sav` and `caption.sav` and keeps working while the
game writes. *Change the save* writes them only when you ask locally, with the game closed, after keeping a copy.

**Does it spoil the game?** It names every item left and how to get it, as a walkthrough would. *Feasible*
keeps to what your save can do now; *Left* and *All* show what comes later too.

**Where do the requirements come from?** From the game's own data: what each place holds, what each event gives and
asks for. Each of the 428 items was checked this way, and what was seen in game comes first. What the data cannot
settle (often what the program decides as you play) waits in [docs/in-game-checks.md](docs/in-game-checks.md),
place by place, each point saying where to go and what to look at.

**An item says "not feasible yet" but I can get it.** Open an issue with the item and what you saw in game, or tick the
matching point of [docs/in-game-checks.md](docs/in-game-checks.md): the catalogue is fixed line by line.

**Does it need the internet, or the game files?** No game file: everything it needs is built into the program. At start it
asks GitHub once whether a newer version is out (turn it off in the settings). Nothing else goes out unless you
explicitly start network mode for that session (TCP port `24742`, protected by a random pairing token, read-only,
sharing only the save's progress data, slot label, location name and timestamp — never full local paths).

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
GitHub Actions runs the same checks on Windows and Linux for each pull request, and a `vX.Y.Z` tag builds the Windows
programs, the AppImage, the .deb and the .rpm, and publishes the release.

## How it works

```text
progress.sav ──► src/lib.rs ──► what is done ──────────┐
                   │                                    ├──► src/main.rs (window) · src/bin/…-console.rs (text)
catalogue.tsv ─────┴──────────► what is feasible now ───┘
```

- **Saves.** A header, then (hash, value) pairs grouped in sections, then the 64-bit keys of the objects already
  taken in the world. `src/lib.rs` picks the most recently written `progress.sav`, reads it, and tells for each item
  whether it is done and whether it is feasible.
- **Catalogue.** `catalogue.tsv` holds the 428 items, one per line: chapter, area, name and how to get it (French and
  English), the "done" test (a save flag, a quest step, a placed object), the "feasible" tests (paths, each a list
  of requirements, each a set of alternatives) and what the game writes when it is done (the same catalogue as the
  Longshot launcher's). It is built into the program; `--catalogue PATH` loads another one,
  to try a change without rebuilding.
- **Window.** [egui](https://github.com/emilk/egui) through eframe; `src/theme.rs` holds the launcher's palette, read
  from its source.

| Path | |
|---|---|
| `src/lib.rs` | Save and catalogue reading, done and feasible checks, settings |
| `src/reseau.rs` | Network mode: TCP server on the Longshot machine and background polling client |
| `src/rangement.rs` | The list: the story first, then area by area; Feasible, Left or All; the reward filter; each line's text |
| `src/main.rs` | The window |
| `src/theme.rs` | Longshot launcher look |
| `src/bin/lenses-of-truth-console.rs` | Text version |
| `catalogue.tsv` | The 428 items, their requirements and the kind of reward each gives (last column) |
| `assets/` | Icon (`.png`, `.ico`, `.res`), Linux menu entry, Inter fonts |
| `scripts/` | Local checks, Linux install, icon drawing |

## Contributing

Bug reports, catalogue fixes and ideas are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Security issues go
through [private reporting](SECURITY.md).

## Credits

UI ideas and mockups by [TEC10101](https://github.com/TEC10101), [issue #34](https://github.com/neotoxicfr/lenses-of-truth/issues/34).

## License

[MIT](LICENSE). The Inter fonts are under the SIL Open Font License 1.1
([`assets/Inter-LICENSE.txt`](assets/Inter-LICENSE.txt)).

No game file, asset or save is included: the catalogue holds names, facts and the save identifiers to read.
*The Legend of Zelda* and *Ocarina of Time* are trademarks of Nintendo. This project is not affiliated with or endorsed
by Nintendo or by the Longshot project.
