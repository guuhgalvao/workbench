# Workbench

*[Leia em português](README.pt-BR.md)*

A local development environment manager for Windows: PHP, Composer, Node, Python, Git, MySQL, PostgreSQL, SQLite, Nginx with HTTPS sites, a local DNS for `.test` and `.localhost`, and project tools, all in one folder (`C:\workbench` by default), without Windows services. It asks for administrator only for a few steps, one at a time, and only when you click them.

Workbench runs in the system tray with a native menu. Its window (React, styled like Windows 11 Settings) exists only while it is open. Everything the window does is also available from the `wb` command line.

> Open source under the [MIT license](LICENSE). The interface is in English and Brazilian Portuguese: it follows the Windows display language, and Settings > Appearance changes the language and the theme (Windows, light or dark). The screenshots below come from the browser mode with sample data, in the theme GitHub shows you.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/dashboard-dark.png"><img alt="Dashboard" src="docs/images/en/dashboard-light.png"></picture>

## What it does

| Area | What Workbench manages |
|---|---|
| **PHP** | NTS x64 versions from `windows.php.net`, switched through a junction (`bin\php\current`) on the user PATH. A profile (`etc\php\profile.json`) generates every `php.ini`, with per-version overrides; extensions, PECL, the Composer home. |
| **Composer** | Versions from `getcomposer.org` (stable and the 2.2 LTS), switched through `bin\composer\current`; fixed launchers that refuse `self-update`; the SHA-256 published by getcomposer.org is checked. |
| **Node, pnpm, Yarn, Bun, Deno** | Versions from `nodejs.org`, the pnpm releases, the npm registry (Yarn 1 and 2+ side by side, each project runs the version it asks for) and the Bun and Deno releases, switched like PHP; the caches inside `data\`; a default package manager for new projects. |
| **Python, uv** | `python-build-standalone` builds, one junction per minor line, PEP 514 registration, the uv releases, venv checks and fixes. |
| **Java (JDK)** | Eclipse Temurin from Adoptium (the LTS lines), switched like PHP, with `JAVA_HOME`; the Android SDK and Gradle only shown; the JDK each project asks for, read only. |
| **Git** | The PortableGit of Git for Windows (Bash, git-lfs, Credential Manager, OpenSSH), one version at a time, updated by Workbench. A Git page for the identity, defaults, signing, the global ignore file and the SSH keys: every write shows a diff and keeps a dated backup, and a private key is never read. |
| **Services** | MySQL 8.4, PostgreSQL 18 (with PostGIS), Mailpit and Nginx run as children of the tray in a Job Object, bound to loopback only. |
| **Sites** | Every folder in `www` becomes `<folder>.test` and `<folder>.localhost`, with HTTPS from a local CA trusted only by the current user and `php-cgi` pools per PHP line. |
| **Databases** | Create, import, export, back up, empty and delete databases, with one shared local user or one user per database. The SQLite files of the projects too (back up, export, import, empty, delete), with the 64-bit `sqlite3` from `sqlite.org`. |
| **Projects** | New Laravel, WordPress, Next.js, Expo and Vite projects; a project list with pending issues; run, open, share through a Cloudflare Quick Tunnel, delete. |
| **Dashboard** | The services, active versions, sites, projects with pending items, the job queue, Diagnostics and space at a glance, with quick actions; the cards can be moved and hidden. |
| **Project versions and terminal** | The versions each project asks for (its own files, or an optional `.workbench.json`), in the project list, in the project terminal and, with an opt-in PowerShell hook (`wb shell hook`), in your own terminal, for that session only. |
| **Conflicts** | What is in front of Workbench or holds its ports (other services, Laragon, Chocolatey, Scoop, Docker, reserved ports), shown with what to do; nothing is stopped or changed. |
| **Cleanup and diagnostics** | Dependency, build and cache cleanup (only what you select), and a doctor that checks the whole environment and offers fixes. |

Every download comes from a fixed list of official origins and is checked by SHA-256 (or the checksum the project publishes). Everything that changes the system shows a plan first and keeps a backup.

| Projects | Sites |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/projects-dark.png"><img alt="Projects" src="docs/images/en/projects-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/sites-dark.png"><img alt="Sites" src="docs/images/en/sites-light.png"></picture> |
| **PHP** | **Databases** |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/php-dark.png"><img alt="PHP" src="docs/images/en/php-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/en/databases-dark.png"><img alt="Databases" src="docs/images/en/databases-light.png"></picture> |

## Install

1. From the [releases](../../releases), download `workbench-<version>.zip`. To check it, compare `Get-FileHash .\workbench-<version>.zip` with its line in `SHA256SUMS`.
2. The executables are not code-signed yet. Before extracting, open the zip's **Properties** and tick **Unblock**, or choose **More info > Run anyway** when SmartScreen warns.
3. Extract it into an empty folder, `C:\workbench` recommended. It holds `Workbench.exe` and `bin\wb\wb.exe`. Do not run it from inside the zip.
4. Open `Workbench.exe`. It asks where Workbench lives; then the window offers to **start from scratch** (pick the stack; what is already on the PC is detected and marked) or to **import** the settings exported on another PC.

The folder must be on a local NTFS disk, with a path of at most 80 characters and no accents; the root of a disk, `Windows`, `Program Files`, OneDrive and `%TEMP%` are refused. The steps that need administrator (the DNS rule, the `hosts` file, the VC++ runtime, taking a system-wide tool out of the way) show the plan first and then ask through Windows (UAC); for the steps done by a script, `wb admin script <id> --out <folder>` writes it to read or run by hand (`wb admin list`).

**Updating:** in Settings > About, **Check now** looks at the releases of this repository; with **Check automatically** (off by default) it looks when it opens and once a day, and only tells you. An update you confirm is checked before it is used (`SHA256SUMS`, the product and version of the executable and, once the releases are signed, the publisher). The services stop, the executables in use are copied to `data\backup`, and Workbench opens again; if the new one does not answer, the old one comes back by itself. **Go back** (or `wb self rollback`) returns to the version of before. From the terminal: `wb self status --refresh` and `wb self update`, simulated without `--apply`. Versions before 0.24 are updated by hand, once: quit Workbench and replace the two executables with the ones of the zip.

**Another PC, or another folder:** export the settings (Settings, or `wb export <file>`) and import them there. The file has no passwords, keys, databases or projects. After moving or copying the folder itself, Diagnostics offers to repair the integration (`wb root status`, `wb root repair`). To copy it, or move it to another disk, use `robocopy <from> <to> /E /SJ`: Explorer and `Copy-Item` turn the `current` junctions into folders, which the repair then only lists.

## Requirements

- **To run:** Windows 10 or 11, x64, with the WebView2 runtime (included in Windows 11).
- **To build:** Rust stable with the MSVC toolchain (`rust-toolchain.toml` selects it), the Visual Studio C++ build tools, Node.js 20.19+ or 22.12+ (`.nvmrc` says 24), and Git.

## Build and test

In the repository root, in PowerShell:

```powershell
npm ci                                                 # front-end dependencies and the Tauri CLI
cargo fmt --all --check                                # formatting
cargo clippy --workspace --all-targets -- -D warnings  # lint, no warnings allowed
cargo test --workspace                                 # tests (fake registry keys and folders under %TEMP%)
npm run typecheck                                      # TypeScript
npm run dev                                            # the window in a browser, with sample data
npx tauri dev                                          # the app in development
npx tauri build --no-bundle                            # target\release\Workbench.exe
cargo build --release -p wb                            # target\release\wb.exe
```

- In PowerShell, use `npx tauri ...`, not `npm run tauri -- ...` (`npm.ps1` drops the `--`).
- The tests never touch the real PATH, `C:\workbench` or the Recycle Bin: they use keys under `HKCU\Software\WorkbenchTest` and roots under `%TEMP%\workbench-tests`.
- After changing the icons in `src-tauri\icons`, run `cargo clean --release -p workbench-app` before building; Cargo does not notice the change.

The app lives at `<root>\Workbench.exe` and the CLI at `<root>\bin\wb\wb.exe` (on the user PATH once integrated).

## Repository layout

| Folder | What it is |
|---|---|
| `crates/workbench-core` | All the logic, no UI, with the tests, in one folder per domain: `platform` (Windows), `install` (downloads), `php`, `git` (the user's Git config and SSH keys), `tools` (Node, pnpm, Yarn, Bun, Deno, Java, Python, uv, Composer, Git, MySQL, PostgreSQL, SQLite, Nginx, Mailpit, cloudflared), `services`, `web`, `db`, `projects`, `doctor`, `integration`, `cleanup`. |
| `crates/wb` | The `wb` command line: `main.rs` dispatches to one module per command group in `cmd/`. |
| `src-tauri` | The `Workbench.exe` app (Tauri 2): tray, window, native dialogs, the job queue; one file per area. |
| `src` | The window's front end (React 19, Vite, Tailwind v4, shadcn/ui, TanStack Query). Each screen lives in `src/features/<area>` with its `api.ts` and the `mock.ts` sample data of the browser mode; the shared parts are in `src/components` and `src/lib`. The texts of the interface are catalogs in `src/locales/<language>/<area>.json` (the i18next JSON v4 format); `app.json` holds the texts of the tray and the native dialogs, read by the app. |
| `scripts` | PowerShell scripts: `release` (version and release notes), `phaseN` (fake roots for testing each phase, elevated `*-ADMIN.ps1` scripts), `maintenance`. |
| `docs` | The phase plan (`plan.md`), phase reports and prompts, the default PHP profile (`spec/profile.json`), the icon sources. In Portuguese. |

## Data

Workbench keeps everything under its folder (`bin`, `etc`, `data`, `tmp`, `www`, `apps`) and writes nothing to `%APPDATA%` or `%LOCALAPPDATA%`. In the registry it writes only to the user's environment (`HKCU\Environment`, always with a backup first), its own `Run` value (off by default) and the PEP 514 keys of its Python versions. Outside its folder it writes only the global `.gitconfig`, the global Git ignore file, new SSH keys in `.ssh` (made by `ssh-keygen`, never overwriting) and one marked block in the PowerShell profile (the terminal hook, only when you install it), each after a diff and a backup. The system `PATH` and variables change only through the administrator steps, which only take out what gets in the way of Workbench, with a backup and an undo.

## Versions and releases

The version follows SemVer and lives in `Cargo.toml` (`[workspace.package]`); `package.json` follows it. `scripts/release/bump-version.ps1` changes it everywhere. A tag `v*` builds `Workbench.exe` and `wb.exe` on GitHub Actions and publishes a release with them, the zip, the third-party notices (`THIRD-PARTY-NOTICES.txt`, made by `scripts/release/notices.mjs`; also in the zip, next to `wb.exe`) and `SHA256SUMS`. The executables are not code-signed yet, so Windows SmartScreen warns when a downloaded copy is opened.

## Code signing policy

The executables of the releases are to be signed through the [SignPath Foundation](https://signpath.org) program (requested; until it is approved, the releases are unsigned). Once signed: free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Committers and reviewers:** the [contributors](../../graphs/contributors) of this repository. Every change reaches `main` through a pull request with green CI. A contribution from anyone else needs the maintainer's review ([CODEOWNERS](.github/CODEOWNERS)); the maintainer merges their own changes, and those an AI agent prepares at the maintainer's request, on green CI.
- **Approvers:** the maintainer ([@guuhgalvao](https://github.com/guuhgalvao)) approves each signing request, one release at a time.
- Only what GitHub Actions builds from a tag of this repository is signed; never a local build.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. Workbench goes to the network only for what you use: the page of a tool reads its list of versions from the official origin (cached for 12 hours), the first start in an empty folder downloads the `cacert.pem` of curl.se, and installs, updates and downloads happen when you ask. To check the local DNS, the Dashboard asks Windows for two fixed test names (`wb-check.test` and `wb-check.localhost`); until the DNS rule is in place, Windows may pass them to your network's DNS. The check for a new Workbench version is off until you turn it on, and a site is reachable from outside only while you share it. Nothing about you or your projects is sent, and there is no telemetry.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). The rules for anyone changing the code, including AI agents, are in [CLAUDE.md](CLAUDE.md). To report a vulnerability, see [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE), © 2026 the Workbench contributors. The licenses of the crates and npm packages in the executables are in `THIRD-PARTY-NOTICES.txt` of each release.

## Memory and window opening

Measured on 13/11/2026 (phase 3) and 16/11/2026 (phase 4) with `scripts\phase3\measure-idle.ps1` (release build, Windows 11, WebView2 157; median of 3 samples):

| Scenario | Processes | `msedgewebview2` | Working set | Private |
|---|---|---|---|---|
| 60 s after start, window never opened | 1 | 0 | 15.6 MB | 2.8 MB |
| Window open (phase 4) | 7 | 6 | 395.4 MB | 180.9 MB |
| After closing the window (phase 4) | 1 | 0 | 33.4 MB | 7.7 MB |

Opening the window takes a median of 373 ms from the click to the first screen with data; no WebView2 process keeps running after the window closes. The Portuguese README has the full table.
