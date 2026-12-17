# Contributing to Workbench

*[Leia em português](CONTRIBUTING.pt-BR.md)*

Workbench is open source under the [MIT license](LICENSE); by contributing, you agree that your contribution is licensed under it too. Anyone can contribute from a fork; collaborators with write access are invited by the maintainer. This guide is how we work together. The detailed project rules (architecture, the inviolable rules, the commands of each module) are in [CLAUDE.md](CLAUDE.md), which applies to people and AI agents alike.

## Workflow

1. **Fork the repository** (or, as a collaborator, branch in it) and **branch from `main`**, named `type/short-subject` (for example `feat/composer-versions`, `fix/junction-swap`, `docs/readme`).
2. **Commit small**, with messages in English in the [Conventional Commits](https://www.conventionalcommits.org/) format: `feat:`, `fix:`, `refactor:`, `test:`, `docs:`, `ci:`, `build:`, `chore:` (a scope is optional: `fix(nginx): ...`; `!` marks a breaking change). The release notes are generated from these subjects.
3. **Open a pull request to `main`** using the template. Keep it focused; say how you tested it.
4. **CI must be green.** It runs on every pull request (`.github/workflows/ci.yml`): formatting, TypeScript and the front-end build on Linux, then clippy and the tests on Windows. Changes only to `docs/` or Markdown files run only the first job (what changed and the public scan); the others are skipped and count as passed. A pull request from outside the repository's collaborators waits for the maintainer to approve each CI run.
5. **One review from the maintainer** (`CODEOWNERS`) before merging.
6. **Squash merge.** The pull request title becomes the commit on `main`, so it must be a Conventional Commit too. The branch is deleted after the merge.

GitHub enforces these rules on `main` (rulesets): a pull request is required, the CI checks must pass on a branch up to date with `main`, the history stays linear, and force pushes and deleting `main` are refused. Only the maintainer creates `v*` tags.

## Before opening a pull request

In the repository root, in PowerShell (see the [README](README.md) for the requirements):

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck
```

`npm run dev` shows the window in a browser with sample data (`src/lib/mock.ts`); `npx tauri dev` runs the real app.

## Rules for everyone

These come from `CLAUDE.md`, which has the complete list:

- **Language:** code, identifiers, file names, JSON keys, CLI output and commit messages in English; the app's interface, the plan, the reports and the phase prompts in Brazilian Portuguese. The README and this guide have an English and a Portuguese version.
- **No new dependency** (crate, npm package, GitHub Action) and **no new download origin** without the maintainer's approval. Downloads come only from the origins listed in `CLAUDE.md` (rule 5) and are checked by SHA-256 or the published checksum.
- **The stack and the architecture do not change without approval** (Tauri 2, React 19, the tray-first process, junctions for versions, everything under `C:\workbench`).
- **Never write to the system PATH (`HKLM`) or use `setx`.** The user PATH keeps its value type and unexpanded `%VARS%`, with a backup first.
- **Nothing in `C:\workbench` is deleted** outside the removals the app itself offers (cleanup, version removal, project deletion), which ask first and use the Recycle Bin where the rules say so.
- **Never edit a `php.ini` without a dated backup and showing the diff first.**
- **Administrator only for a closed list of actions:** the app asks Windows (UAC) only for the actions in `admin::Action`, each one when the user asks, with a simulation first, a backup and an undo; the elevated side runs only the scripts built into `Workbench.exe`. The same scripts exist as `scripts\phase*\*-ADMIN.ps1` (simulated by default, `-Apply`, `-Undo`). An AI agent never runs anything elevated: it prepares the plan and asks the person at the PC.
- **Tests use fake keys and folders**: registry keys under `HKCU\Software\WorkbenchTest\...` and roots under `%TEMP%\workbench-tests`, never the real PATH, `bin\php` or Recycle Bin (`--root`, `--trash-dir` and the other hidden test flags).
- **Scripts run on Windows PowerShell 5.1**, are ASCII only, and change the system only with `-Apply`.
- **No secrets and nothing personal** in the repository, in logs, in screenshots or in CI: passwords go through DPAPI, environment variables or standard input, never the command line; paths use `%USERPROFILE%`, and sample data uses made-up names. CI runs `scripts/phase24/public-scan.mjs` on every pull request.

## Versions and releases (maintainer)

- The version follows SemVer; each phase raises the minor version and fixes raise the patch. `scripts/release/bump-version.ps1 -Version x.y.z` simulates and `-Apply` changes `Cargo.toml`, `Cargo.lock`, `package.json` and `package-lock.json` together.
- A tag `v*` on `main` runs `.github/workflows/release.yml`: it builds `Workbench.exe` and `wb.exe`, zips them in the layout of a root (`workbench-<version>.zip`), writes the third-party notices (`scripts/release/notices.mjs`) and `SHA256SUMS`, and publishes the release with notes from `scripts/release/notes.ps1`. A tag with a hyphen (`v0.16.0-rc.1`) becomes a pre-release.

## Issues

Use the templates (bug report or idea). For a bug, `wb doctor` output and the steps to reproduce help most; remove passwords, tokens and personal paths before posting. A security problem goes through [SECURITY.md](SECURITY.md), not an issue.
