# Changelog

All dates use Asia/Kuala_Lumpur. Versions describe local development milestones; they were not separate historical Git commits. The first Git import captures the current source.

## 0.6.4 — 2026-12-02

- Add a marked, disposable generated self-test runner with seven table/data fixtures, separate backup/restore and recovered-file verification, source preservation and restart checks. Preserve normal database/backup/credential/configuration contents and refuse occupied ports.
- Retain supplied-SQL self-test mode while replacing the fixed 20-table assumption with the actual imported count; cover compatibility with a generated three-table fixture.
- Add 240 automated compact UI layout cases using the real renderer, navigation/password click checks and a deliberately clipped-window negative control. Use generated credentials and no service worker.
- Keep all existing service controls and the compact interface. Database-object expansion, sleep/reboot/power-loss tests and public distribution remain follow-up work.

## 0.6.3 — 2026-11-18

- Recover PHP and Caddy independently after backups, preserving mixed selected states and reporting all resume errors. A completed backup's location remains available when service recovery fails.
- Publish verified backups by renaming a private incomplete staging folder only after file/directory sync. Remove only an operation's new partial staging on ordinary failure; reject interrupted stages during restore and show a read-only startup notice for review.
- Supervise database-dump and archive helpers with guardian control pipes so manager termination requests helper-process-group shutdown.
- Require readiness before treating a repeated Start as successful; wait for a dying guardian without silently restarting a still-live unready service.
- Add reusable disposable recovery tests covering occupied ports, capacity failures, interrupted archives, open transactions, a long-running query and owned-server crash recovery.
- Keep the native layout compact; normal data, existing backups and XAMPP remain separate.

## 0.6.2 — 2026-11-17

- Deny sensitive path segments at every depth, including encoded/case variants, before serving website files.
- Add a private request-time canonical-path guard for static files and PHP. Keep Laravel public storage working; permit intentional additional public mounts through explicit configuration. Fail closed if the guard is unavailable.
- Add configurable restore byte/file/count/time budgets and validate/extract into private staging before SQL import. Clean up only the new staging directory on failure.
- Normalize recovered directories to 0700 and files to 0600, preserving owner execution when archived; retain link/special-file skipping and path containment.
- Pin and bundle compatible patched phpMyAdmin libraries independently of Homebrew. Verify the overlay checksum and replace only private vendor files while retaining configuration and sessions.
- Retain the compact desktop layout and separate service controls.

## 0.6.1 — 2026-11-16

- Install DAMMP in the main `/Applications` folder; retain private runtime storage separately and preserve one previous-release rollback copy.
- Rotate manager, MariaDB, PHP-FPM, PHP console/errors, Caddy console and initialization logs at 5 MiB; retain three archives per log and expire archives after seven days.
- Run retention separately every five seconds, including during long operations; preserve live log descriptors and report failures in the existing footer.
- Set Caddy's native request-log archive age to seven days and prune only its exact archive filenames while stopped.
- Bound Activity reads and include the latest retained archive, including compressed request logs; retain the compact layout.
- Reject symlinked/hard-linked log targets and preserve active data when archive creation fails. Document sampled limits and the copy/truncate diagnostic-loss window.

## 0.6.0 — 2026-11-15

- Show Starting, Ready, Degraded and Stopped in the existing compact service rows, with diagnostic tooltips and separate ready/running counts.
- Check MariaDB with an authenticated SELECT 1, PHP-FPM with a private FastCGI ping and both Caddy listeners with an independent HTTP identity check.
- Bound probes by time and response size; mark stale results Degraded and distinguish unexpected exits from intentional stops.
- Enable database actions and browser shortcuts only when their required services are Ready.
- Migrate the private PHP ping configuration without replacing credentials or database data.
- Add readiness unit and live regression checks; repeat service-control, security and guardian crash checks.

## 0.5.1 — 2026-11-14

- Record owner acceptance of the documented security limits for private, local-only use and authorization to publish source/documentation with sensitive runtime data excluded.

- Hold GitHub publication for an explicit X.800 security architecture review.
- Add SECURITY.md with the local-owner threat model, control mapping and limits; no certification claim.
- Execute imports with temporary schema-scoped accounts, binary client mode and local-infile disabled.
- Clean up temporary import accounts/credential files after success or ordinary failure.
- Attempt prior web-service recovery on all ordinary backup failures.
- Reject symlinked private directories and final-component private-file symlinks.
- Pass four unit tests and targeted security, service-control, crash-cleanup and reference restore tests. Record the evidence and remaining exclusions in SECURITY.md.

## 0.5.0 — 2026-11-14

- Compact Databases into three action rows for import, backup and restore.
- Compact Sites into one public-folder form.
- Place component versions and database access side by side in Settings.
- Remove unnecessary page scrolling from Overview, Databases, Sites and Settings; retain scrolling for log content.
- Preserve installed version labels when checking available updates.
- Remove the owner-specific default SQL filename from the interface.
- Add README, task list, changelog, source-only Git exclusions and packaging instructions.

## 0.4.2 — 2026-11-14

- Replace tall Overview cards with a compact service-control grid.
- Keep versions, status, connections and individual controls visible together.
- Place website and phpMyAdmin shortcuts directly below the service rows.
- Remove the Overview scrollbar and reduce the default window size.

## 0.4.1 — 2026-11-14

- Rename Dillon Local Stack to DAMMP in the application, window, sidebar and welcome page.
- Preserve the original runtime directory and all existing data.
- Retain the previous app bundle as a recovery copy.

## 0.4.0 — 2026-11-14

- Add independent PHP-FPM, MariaDB and Caddy start/stop controls.
- Add dependency notices and retain whole-stack controls for mixed running states.
- Preserve preexisting running services when a later start fails.
- Preserve the web tier's selected service state after a successful backup.
- Test independent starts/stops, repeated actions, conflicts and rollback.

## 0.3.1 — 2026-11-14

- Reduce typography, padding and default window dimensions.
- Make the sidebar button functional.
- Show installed PHP, MariaDB, Caddy and phpMyAdmin versions directly on Overview.

## 0.3.0 — 2026-11-14

- Introduce dark slate styling, mint accents, native typography and sidebar navigation.
- Add native file/folder choosers and accessibility support.
- Organize services, databases, sites, logs and settings into separate workspaces.

## 0.2.0 — 2026-11-14

- Deliver the initial desktop stack manager and locally signed app bundle.
- Integrate PHP-FPM, MariaDB 11.8.9, Caddy and phpMyAdmin with private configuration.
- Add service guardians, exclusive manager locking and graceful shutdown.
- Add trusted-SQL import, database/site backup, checksummed restore, logs and component checks.
- Validate the reference SQL, complete schema/data restore fingerprints, HTTP boundaries, restart and crash cleanup.

## 0.1.0 — 2026-11-14

- Build a minimal Rust control prototype with a harmless test child.
- Test lifecycle, port restrictions and duplicate starts.
- Preserve a private project-file baseline before any stack migration.
