# Security

## What the tool does

Lenses of Truth reads the game's saves and its catalogue, and writes a single file: `lenses-of-truth-reglages.txt`, next
to the program. It connects to nothing and never changes a save.

## Reporting a vulnerability

Do not open an issue: use GitHub's private reporting (**Security** tab, **Report a vulnerability**), or write to the
repository owner ([@neotoxicfr](https://github.com/neotoxicfr)). Describe the problem, how to reproduce it and the
version affected. You will get an answer within a week.

## Supported versions

Only the latest commit on `main` gets fixes. Dependencies are checked by `cargo deny check` (known vulnerabilities,
licences, sources) in `scripts/ci.sh`.
