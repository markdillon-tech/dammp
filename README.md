# DAMMP

An experimental local development stack manager for Apple silicon Macs. Built in Rust with a compact native desktop interface. PHP-FPM, MariaDB, Caddy and phpMyAdmin remain separate, independently maintained components.

This repository contains source and documentation only. Databases, SQL exports, credentials, backups, application bundles and build output are excluded. DAMMP is designed for single-user development on loopback. Setup uses Homebrew and a source build. Support is best effort on the tested macOS configuration.

See [contributing and verification](CONTRIBUTING.md) and [security reporting](SECURITY.md). DAMMP’s source is licensed under the [MIT License](LICENSE). [Third-party components](THIRD_PARTY_NOTICES.md) retain their own license terms.

## Why DAMMP exists

DAMMP started as a personal tool for developing PHP and Laravel apps on an Apple silicon Mac. The goal was to make everyday work simple: open one compact window, start the services a project needs, and see which ones are ready.

Database changes were another reason to build it. DAMMP imports and restores into separate databases so you can try a change or verify a backup while keeping your working database in place.

## What it does

- Starts and stops PHP-FPM, MariaDB and Caddy individually, or together.
- Shows installed component versions, owned-process status and service readiness.
- Serves a built-in PHP welcome page or a separate project's `public` directory, with Laravel front-controller routing.
- Exposes a separately configured phpMyAdmin instance with cookie authentication.
- Imports trusted SQL into fresh `sandbox_` databases.
- Backs up a sandbox database and site files, including `.env`, with SHA256 manifests.
- Restores into a fresh sandbox and a separate recovered-files directory.
- Applies request-time public-path checks and bounded, private archive extraction.
- Displays private diagnostic logs and checks Homebrew's cached catalog for updates.
- Rotates diagnostic logs at 5 MiB and retains up to three archives per log for seven days.

The compact Overview, Databases, Sites and Settings pages fit without page scrolling at the supported window size. Activity retains scrolling for actual log content. Native file and folder choosers are available for imports, restores and site selection.

## Requirements

- Apple-silicon macOS. The installed build is validated on the owner's macOS 26.7.1; earlier macOS versions have not been acceptance-tested.
- Homebrew under `/opt/homebrew`.
- Rust and Cargo for building; Xcode Command Line Tools for packaging the icon and app bundle.
- Python 3 and Composer to prepare the runtime dependency bundle.
- No subscription or paid service is required.

Install the components:

```sh
HOMEBREW_NO_INSTALL_CLEANUP=1 brew install rust php mariadb@11.8 caddy phpmyadmin
```

Homebrew may install or upgrade shared dependencies and initialize its default database directory as part of installation. DAMMP runs its own private database directory and does not use that default directory. Do not enable `brew services` for these components on DAMMP's behalf.

Validated runtime versions for this release are PHP 8.5.12, MariaDB 11.8.9, Caddy 2.11.9 and phpMyAdmin 5.2.3. Actual installed versions are read by the app. The `mariadb@11.8` formula preserves the hosting-compatible series; check the exact patch before upgrading.

## Build and run

To compile the manager and run its automated tests, use the locked Rust build. These checks require no local stack services:

```sh
cargo test --manifest-path manager/Cargo.toml --locked
cargo build --manifest-path manager/Cargo.toml --release --locked
```

To launch the desktop app with the runtime components installed, prepare its PHP dependency bundle first:

```sh
python3 scripts/prepare-phpmyadmin.py
cargo run --manifest-path manager/Cargo.toml --locked
```

On first use, open Settings and select **Repair configuration** to initialize the private runtime. Start services from Overview. Existing installation data is retained when updating the app.

Create the locally signed macOS bundle:

```sh
./scripts/package.sh
```

The bundle appears at `outputs/DAMMP.app`. To install it in the main `/Applications` folder, first close DAMMP, then run:

```sh
./scripts/package.sh --install
```

This uses ad-hoc local signing. The app is not notarized for distribution. Previous output/install bundles are moved to ignored `work/` recovery folders when replaced.

Packaging also requires Composer and runs `scripts/prepare-phpmyadmin.py`. It installs the reviewed `components/phpmyadmin/composer.lock` with plugins/scripts disabled and verifies the deterministic compressed vendor bundle against its tracked SHA256. Only the compressed bundle is added to the app; vendor sources and build caches are ignored. Set `COMPOSER_BIN` if Composer is outside PATH. Dependencies are pinned for the phpMyAdmin 5.2.3 application; a different base version requires review. At startup DAMMP migrates only its private vendor directory, preserving phpMyAdmin configuration, cookie secret and session/temp files. Shared Homebrew files are not updated.

## Use

- **Overview:** compact service rows, versions, Start/Stop controls and browser shortcuts. Other services remain unchanged when one is stopped. Caddy needs PHP-FPM for PHP pages; phpMyAdmin additionally needs MariaDB.
- **Databases:** choose a trusted `.sql` file, select a managed database for backup, or select a DAMMP backup folder for restore. Database actions require MariaDB.
- **Sites:** choose a separate project's `public` folder. Stop PHP and Caddy before saving. A blank path uses the welcome page.
- **Activity:** select a service log. Logs can contain request details.
- **Settings:** inspect/refresh versions, check the cached update catalog, reveal/copy the existing local administrator password, open data storage or repair configuration while stopped.

The sidebar button collapses or expands navigation. Closing the app requests graceful service shutdown. Nothing starts automatically at login.

Website requests pass through an owner-only Unix-socket path guard before Caddy serves static files or invokes PHP. Sensitive `.env`, `.git` and `vendor` segments are denied at every depth. Canonical targets must stay inside public, or inside Laravel's `storage/app/public` reached through its standard `public/storage` link. Intentional additional public folders can be listed as absolute `public_link_roots` in private `config/settings.json`; restart DAMMP after changing that list. Those folders are explicitly public, so review them before granting access. The guard rejects new outside-root links on subsequent requests and fails closed when unavailable. This is a web-serving boundary, not an OS sandbox for trusted PHP or protection from same-user filesystem races.

Restore limits are configurable under `restore_limits` in private `config/settings.json`: `max_expanded_bytes` (default 4 GiB including archive headers), `max_file_bytes` (1 GiB), `max_entries` (100,000) and `max_seconds` (120). Raise them for a reviewed, larger trusted backup before restarting. Limits must be nonzero, and the file limit cannot exceed the total. Extraction is validated in a new private staging folder before SQL import; failure removes only that staging folder. Restored directories use 0700 and regular files 0600, or 0700 when the archive marked owner execution. Existing backups and active databases are never selected as overwrite destinations.

Health appears in the existing rows: **Starting**, **Ready**, **Degraded** or **Stopped**. Hover for details. Checks run about every two seconds while idle: MariaDB must answer an authenticated `SELECT 1`, PHP-FPM must answer its private FastCGI ping, and both Caddy listeners must return their expected HTTP identity. Each probe has a 700 ms budget and bounded output. Caddy readiness is independent of PHP; these checks do not validate your application. Database actions and browser shortcuts require their services to be Ready.

Checks pause during manager operations. A Ready result older than six seconds displays Degraded until refreshed, including after sleep. The private PHP pool gains `ping.path` on update; credentials and databases are retained. `/__dammp_fpm_ping` and `/__dammp/health` are reserved diagnostic paths. The Caddy route returns only a fixed readiness string on its loopback listeners.

## Local addresses and storage

### Log retention

DAMMP checks its named diagnostic logs at startup and every five seconds on a separate maintenance thread, including during imports/backups. Manager, MariaDB, PHP-FPM, PHP console/errors, Caddy console and initialization logs rotate at 5 MiB into `.1`–`.3` archives; archives older than seven days are removed. Inactive nonempty logs older than seven days are also rotated. Caddy request logs use native 5 MiB rotation, three archives and a seven-day archive limit; DAMMP also prunes its exact timestamped archive filenames while Caddy is stopped. Unrelated files are excluded. New archives use owner-only permissions.

These are sampled size limits, not disk quotas: active logs can exceed the threshold between checks. Oversized existing logs retain their latest 5 MiB when rotated. Open service logs use copy-and-truncate so services can continue writing without restarting; concurrent diagnostic writes in that brief window can be lost. Logs are best-effort diagnostics, not an audit archive. Caddy request logs retain its native rotation behavior. A pending interrupted rotation is preserved for inspection, and maintenance failures appear in the existing footer with full hover details; failure never intentionally truncates an unarchived active log.

Activity reads bounded tails (up to 80 lines from the current and latest archive, including compressed request archives), rather than loading an entire log. Select the same log again to refresh. Older retained files remain available through **Open log folder**. No additional page controls or scrolling are introduced.

### Runtime paths

- Website: `http://127.0.0.1:8741`
- phpMyAdmin: `http://127.0.0.1:8742`
- MariaDB: `127.0.0.1:3307`
- PHP-FPM: private Unix socket
- Runtime: `~/Library/Application Support/Dillon Local Stack`

The legacy runtime directory name is intentional: renaming the app to DAMMP did not move databases or credentials.

## Security and recovery boundaries

See [SECURITY.md](SECURITY.md) for the X.800 security profile, verification commands and limits. DAMMP is not OSI certified and does not claim encryption, authenticated backup provenance or non-repudiation.

The design applies authentication, access control, confidentiality, integrity and availability principles to a personal development environment; it is not a claim of formal OSI/X.800 certification.

All listeners bind to loopback. Services run as the owner without root privileges, a login agent or a network control API. The manager holds an exclusive OS lock and guardians own the child processes. If the manager exits unexpectedly, its control pipes close and the guardians request graceful shutdown. Unknown PIDs are never adopted or terminated; occupied ports block startup.

Directories are owner-only and generated configuration files are permission-restricted. SQL and passwords are not passed in command-line arguments. phpMyAdmin uses generated-password cookie authentication and rejects empty passwords. Credentials currently live in private files, not Keychain. Other code running as the same macOS user can access them and local services. HTTP on loopback is used without installing a certificate authority.

Only trusted SQL dumps should be imported. A conservative statement filter is an early guardrail. A temporary account restricted to the new schema enforces import privileges; local client commands and local-infile are disabled. Backups are private but **not encrypted**. Keep a verified copy on another protected disk to cover disk failure.

Backups pause the web tier and use a transactional database dump. Avoid direct database writes during a backup. Restore verifies checksums, creates a new sandbox and extracts regular files into `recovered-sites/`; it does not overwrite an active site. Archived symlinks are skipped and may need to be recreated when adopting a restored Laravel site. The app does not alter APP_KEY or migrate application code.

## Validation

### Generated self-tests and compact UI checks (v0.6.4)

Stop normal DAMMP services first. The runner refuses occupied service ports; it never stops normal services. No owner's SQL backup is needed:

```sh
cargo build --manifest-path manager/Cargo.toml --release --locked --target-dir work/build-v064
python3 scripts/test-self.py --release-suites
cargo test --manifest-path manager/Cargo.toml --locked --target-dir work/build-v064
```

The generated `self-test` requires the runner's marked temporary HOME before constructing a runtime. Seven fixtures cover an empty schema, an empty table, Unicode/NULL/empty text, binary and 1 MiB values, foreign keys and indexes, generated columns, and commit/rollback. Each checks import, backup, a separate restore, schema/data fingerprints, source preservation and recovered-site contents; every restored fixture is checked again after restart. The runner also compares normal database, backup, credential and configuration content fingerprints, checks test shutdown and removes only its marked disposable HOME. Private results remain in ignored `work/testing-v064/`. `--release-suites` additionally runs a generated three-table supplied-file compatibility test, HTTP boundaries, health, control, security and guardian crash checks.

Three automated UI tests exercise the actual egui renderer without a service worker. The layout matrix covers 240 cases: both 900 × 460 and 860 × 460 windows, expanded/collapsed navigation, all five screens, stopped/ready/degraded/busy/mixed service states and hidden/revealed generated passwords. It checks content/footer bounds with long paths, a long selected database name, update notices and populated Activity. Separate tests click navigation/password controls and confirm a deliberately undersized window is detected as clipped. Activity retains its intentional internal log scrolling. These are logical-size geometry and interaction checks, not native screenshots, macOS dialogs, accessibility certification or coverage of every display/font setting.

Stored routines, triggers, events and views need dedicated fixtures before claiming broad database-object compatibility. Sleep, reboot, physical power loss, encrypted backups and public distribution are separate follow-up work.

### Recovery tests

Version 0.6.3 writes new backups into reserved `.dammp-incomplete-*` staging directories. After successful dump/archive creation, checksum manifest and sync, it publishes the backup by directory rename. Ordinary failures attempt to remove only that operation's new staging directory. A killed manager leaves a clearly marked incomplete directory; startup reports it in the existing footer without deleting any previous backup. Incomplete stages cannot be restored, even if they contain a manifest. Existing verified backups remain compatible.

PHP and Caddy are each resumed only when previously selected, and both are attempted even if one fails. If a verified backup completed but service recovery failed, the error includes its published path. Backup helper processes use guardians too: manager termination closes their control pipes and requests termination of their owned process groups. An explicit Start checks readiness before returning success and waits briefly for a dying guardian. A still-live unready service is preserved and reported; restarting it requires an explicit Stop first.

Run the permanent isolated recovery suite while normal DAMMP services are stopped:

```sh
cargo build --manifest-path tests/recovery/Cargo.toml --locked --target-dir work/build-v063
python3 scripts/test-recovery.py
```

The runner requires the installed checksum-pinned vendor resource and installed local components. It creates a short temporary HOME with an ownership marker, verifies its database datadir, uses generated SQL/sentinel fixtures, and compares normal database/backup content fingerprints. Tests inject a file-size limit (EFBIG/SIGXFSZ) without filling a disk; unit tests inject ENOSPC. A FIFO stalls only a new disposable archive for crash testing. Signals target only its own manager, verified descendants and test server. The suite also checks selected-state recovery, transaction rollback, a 60-second query interrupted by graceful shutdown and committed-data recovery after an owned server crash. It removes the disposable runtime after services stop; private JSON results are in ignored `work/recovery-v063/`.

These checks do not reboot/sleep the Mac, fill a physical disk, establish power-loss durability or exercise every filesystem failure. Keep an independent protected backup for disk failure.

### Existing validation commands

Unit tests cover loopback/port restrictions, managed database-name boundaries and private-file integrity. The desktop interface has been tested manually on the owner's Mac.

Additional integration commands require installed components and exclusive access to the new private stack. Close DAMMP first:

```sh
cargo run --manifest-path manager/Cargo.toml --locked -- control-test
cargo run --manifest-path manager/Cargo.toml --locked -- health-test
cargo run --manifest-path manager/Cargo.toml --locked -- crash-test
cargo run --manifest-path manager/Cargo.toml --locked -- self-test /absolute/path/to/trusted.sql
```

`control-test` verifies independent and mixed service states, repeat actions, occupied-port handling and rollback. `crash-test` deliberately terminates its own test manager and checks guardian cleanup. The optional `self-test /absolute/path/to/trusted.sql` mode remains available: it creates new sandboxes, records the actual imported table/view count, compares schema/data dump fingerprints after restore, checks HTTP boundaries and verifies restart. It no longer assumes 20 tables. It is not a general validator for arbitrary schemas; supplied SQL is never committed. Prefer the isolated generated runner above for routine regression testing.

See [tasks.md](tasks.md) for remaining work and [changelog.md](changelog.md) for the release history.

`health-test` verifies independent readiness, live processes with failed database/PHP/Caddy probes, recovery, unexpected exit detection and explicit stops. It temporarily changes only DAMMP's own test configuration and socket path, restores them, and stops its services afterward.
