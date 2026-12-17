## What and why

<!-- What changes and why. Link the issue, if any (Closes #...). -->

## How it was tested

<!-- Commands run, screens checked, fake root used. -->

## Checklist

- [ ] The title is a Conventional Commit (`feat: ...`, `fix: ...`); it becomes the squash commit on `main`.
- [ ] `cargo fmt`, `cargo clippy -D warnings`, `cargo test --workspace` and `npm run typecheck` pass.
- [ ] No new dependency, GitHub Action or download origin, or the maintainer approved it.
- [ ] Nothing needs administrator rights (or it is a `*-ADMIN.ps1` script with simulation, `-Apply` and `-Undo`).
- [ ] No secrets, `.env` values or personal paths in the code, logs or screenshots.
- [ ] `CLAUDE.md`, the README or the docs are updated if the change affects them.
