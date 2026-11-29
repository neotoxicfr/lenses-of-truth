# Contributing

Thanks for helping. Changes go through a branch and a pull request into `dev`; GitHub Actions checks it, and it is reviewed by hand before it is merged. `dev` goes into `main` for a release.

## Before opening a pull request

1. One branch per change, named after what it does (`fix/…`, `feat/…`, `docs/…`).
2. Run the checks and fix what they report:

   ```sh
   sh scripts/ci.sh
   ```

3. A change to the window is checked in the window (attach a screenshot to the pull request).
4. Commit messages in English, following [Conventional Commits](https://www.conventionalcommits.org/)
   (`fix(ui): …`, `feat(catalogue): …`), with a body that explains the scenario.

## The catalogue

`catalogue.tsv` is fixed line by line. A requirement (column 4) must be checked: say how in the pull request (seen in
game, or a reference). Column 6 (the "feasible" tests) must stay consistent with the requirement.

## Never in the repository

- Game files, keys, saves (`progress.sav`, `caption.sav`).
- Secrets, personal e-mail addresses, paths or machine names specific to your PC.
