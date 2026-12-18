# Security policy

## Supported versions

Only the latest release gets fixes. Update to it before reporting.

## Reporting a vulnerability

Please do not open a public issue. Use **Report a vulnerability** on the repository's **Security** tab (GitHub private vulnerability reporting). Include the Workbench version (`wb --version`), what an attacker needs, and the steps to reproduce. Remove passwords, tokens and personal paths from logs and `wb doctor` output.

You should get an answer within a week. A fix ships in a new release, with a note in its release notes once it is out.

## What is most sensitive

- **The elevated side.** `Workbench.exe --admin` runs only the scripts built into the executable, for a closed list of actions, after checking the SHA-256 of a plan made without elevation. Before asking Windows (UAC), the app keeps its own executable open read-only, so it cannot be swapped until the elevated process ends.
- **Downloads and updates.** Downloads come only from a fixed list of hosts and paths, and each file is checked against the checksum its project publishes (or the SHA-256 recorded at the first download). The update of Workbench itself (from 0.24) checks the release's `SHA256SUMS`, the version resource of the new executable and, for a signed build, its Authenticode publisher. A `SHA256SUMS` only proves the file arrived whole, not who published it: someone who takes over the GitHub account can publish matching hashes. The releases are not code-signed for now, so that risk stays: code signing, with a manual approval of each release, would be the defense against it.
- **The local CA.** Its key is protected by DPAPI for the current user, and its certificates are limited to `.test` and `.localhost` by name constraints.
- **The local DNS and the services.** They listen only on loopback (`127.0.0.1`, `127.0.0.53`, `::1`); the DNS answers only `.test` and `.localhost` and never forwards.
- **The tray's pipe.** The `wb` command line talks to the tray through a local named pipe: remote clients are refused, the tray creates it first, and only the user (and administrators) can write to it.

## Out of scope

Workbench runs as the current user. Code that already runs as that user can change the user's files, registry and PATH without Workbench, and the UAC prompt is not a security boundary between processes of the same user. Reports that need such code first are welcome as hardening ideas, not as vulnerabilities.
