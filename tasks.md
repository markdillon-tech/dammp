# DAMMP tasks

Status as of 20 December 2026. Checked items describe delivered work; unchecked items are follow-up work, not promises of current functionality.

## Delivered

- [x] Inspect the legacy stack without changing it and plan a parallel runtime.
- [x] Build a native ARM64 Rust desktop application with local signing.
- [x] Install independent PHP-FPM, MariaDB 11.8, Caddy and phpMyAdmin components.
- [x] Use private configuration/data directories and loopback-only bindings.
- [x] Implement independent and whole-stack start/stop/status controls.
- [x] Handle port conflicts, repeated actions, rollback and guardian cleanup.
- [x] Add Laravel public-directory routing.
- [x] Provide cookie-authenticated phpMyAdmin and private administrator credentials.
- [x] Implement trusted-SQL import into fresh sandboxes.
- [x] Implement database/site backups, checksum verification and separate restore destinations.
- [x] Validate the reference SQL dump with schema/data fingerprints and restart/restore checks.
- [x] Add local logs, component-version display and cached update checks.
- [x] Rename the app DAMMP and retain existing runtime storage.
- [x] Compact Overview and add working sidebar collapse/expand.
- [x] Compact Databases, Sites and Settings with native file/folder choosers.
- [x] Keep update reports separate from installed component versions.
- [x] Add source-only Git exclusions, documentation and reproducible packaging.

## Follow-up

- [x] Remediate local VAPT sensitive-path exposure, private phpMyAdmin dependencies, restore budgets and restored permissions in v0.6.2.
- [x] Add request-time canonical-target checks with Laravel public-storage support and explicit additional public mounts.

- [x] Document the limited OSI/X.800 profile without claiming certification.
- [x] Restrict SQL import execution to its new schema with temporary accounts and disabled client-shell commands.
- [x] Attempt prior service-state recovery on ordinary backup failures.
- [x] Obtain owner acceptance of encryption, backup provenance and non-repudiation exclusions for private, local-only use (14 November 2026).

- [ ] Store generated secrets in macOS Keychain with a tested migration/rollback path.
- [ ] Offer encrypted backups and test recovery on a second protected disk.
- [x] Generalize self-test beyond the owner's 20-table reference fixture with seven generated, disposable table/data cases and restart checks (v0.6.4); preserve supplied-file mode without a fixed table count.
- [x] Persist automated UI regression checks for default/minimum window sizes and revealed-password states: 240 actual-renderer cases, navigation/password clicks and a clipping negative control (v0.6.4).
- [ ] Extend generated fixtures to stored routines, triggers, events and views; verify definition ownership and references after separate restore.
- [ ] Test actual sleep, reboot and power-loss recovery. Open transactions, long-running queries and owned process/server crashes are covered by v0.6.3 disposable tests.
- [x] Show health/readiness separately from owned-process liveness during normal operation (v0.6.0); verify independent probes, failures, recovery and unexpected exits.
- [x] Rotate named diagnostic logs at 5 MiB, retain three archives for seven days, bound Activity reads, and report maintenance failures without expanding the UI (v0.6.1).
- [x] Extend backup recovery tests to abrupt process crashes, simulated disk/file-capacity failures and service-resume failures; fix confirmed issues in v0.6.3. Physical disk exhaustion/power loss are not claimed.
- [ ] Separate phpMyAdmin administrator privileges further from routine application access.
- [ ] Investigate upstream maintenance notices in cross-platform accessibility dependencies.
- [ ] Add independently verified update metadata and component-advisory links.
- [ ] Test minimum macOS support before claiming compatibility below the validated host.
- [ ] Support multiple named sites.

## Explicitly outside current scope

- Home Inventory application changes, dependency remediation or migration.
- Public network hosting, subscriptions or paid services.

## Source repository

- [x] Add contributor guidance, a private security reporting route, third-party component references and automated source checks.
- [x] Confirm the DAMMP source license (MIT) and copyright holder (Mark Dillon).
- [x] Verify the hosted workflow and review GitHub branches, tags, commit identities, Actions logs and uploaded assets before publication.
- [x] Publish a clean source repository at `markdillon-tech/dammp`, retaining the original as private `dammp-private-archive`. The public repository has 11 noreply-attributed commits, a passing source-check run and a source-only v0.6.4 pre-release without uploaded assets. Anonymous checks found no pre-rewrite commit at the old ID in the public repository and could not access the private archive.

## Downloadable macOS app

- [ ] Choose the first download model: a smaller Apple silicon app with documented Homebrew runtime prerequisites, or a larger bundle/installer that includes the runtime components. The current `.app` includes the manager and phpMyAdmin vendor overlay but relies on external PHP, MariaDB, Caddy and phpMyAdmin installations.
- [ ] Inventory the exact distributed files and linked dependencies; provide applicable third-party notices and meet license and source-distribution obligations for the chosen package.
- [ ] Obtain a Developer ID Application signing identity, sign the app and any bundled executable code with hardened runtime and a secure timestamp, and verify the signatures. The current package script uses ad-hoc signing for local use.
- [ ] Notarize the final download with Apple's notary service, staple the ticket, and verify Gatekeeper acceptance on a clean Apple silicon Mac.
- [ ] Test fresh install, first-run setup, service controls, compact UI, database import/backup/restore, upgrade and rollback with disposable data; confirm existing user runtime data is preserved. Validate the stated macOS minimum version.
- [ ] Review download-specific security defaults, update trust and component advisory handling; publish a versioned package with checksums, requirements and release notes only after these checks pass.
