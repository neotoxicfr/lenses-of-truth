# Security

## What the tool does

Lenses of Truth reads the game's saves and its catalogue, and writes a single file: `lenses-of-truth-reglages.txt`
(plus backup copies in `lenses-of-truth-copies` if *Change the save* is turned on locally). By default it makes only
one HTTPS request to GitHub at start to check for updates (which can be turned off in the settings), opens no listening
socket, and never changes a save.

When you explicitly start **network mode** for a session (in **Settings › Network** or with `--serve`), Lenses of Truth
listens on TCP port `24742` (or the port you pick), generates a random 128-bit pairing token, and silently closes any
connection that does not present that token in its first frame. Network mode is strictly read-only and shares only the
save's progress data (`progress.sav`), slot label (e.g. `save/slot_00/progress.sav`, never full local paths), current
location name, timestamp, and profile colour. It is never started automatically on the next launch.

## Reporting a vulnerability

Do not open an issue: use GitHub's private reporting (**Security** tab, **Report a vulnerability**), or write to the
repository owner ([@neotoxicfr](https://github.com/neotoxicfr)). Describe the problem, how to reproduce it and the
version affected. You will get an answer within a week.

## Supported versions

Only the latest commit on `main` gets fixes. Dependencies are checked by `cargo deny check` (known vulnerabilities,
licences, sources) in `scripts/ci.sh`.
