# Security policy and OSI/X.800 review

## Report a vulnerability

Use [GitHub private vulnerability reporting](https://github.com/markdillon-tech/dammp/security/advisories/new) when enabled. If the option is unavailable, contact the maintainer privately or ask for a private contact channel through a general issue without including vulnerability details. Include the version, affected component, impact and a sanitized description. Use generated data and remove credentials, database contents and private paths from attachments.

## Scope

The security profile covers single-user local development on macOS. The most recent validation is recorded below.

## Assurance statement

[ITU-T X.800](https://www.itu.int/rec/T-REC-X.800-199103-I/en) describes security services and mechanisms. The [ITU security handbook, section 4.1](https://www.itu.int/epublications/publication/itu-t-sec-manual-2024-09-security-in-telecommunications-and-information-technology-8th-edition) explains that it does not specify an implementation or provide a method for assessing product conformance.

DAMMP therefore must not be described as “OSI certified” or unconditionally “X.800 compliant.” Its controls can be mapped to a limited, documented X.800 security profile. Encryption, authenticated backup provenance and non-repudiation are not provided. Availability is reviewed additionally; it is an explicit X.805 dimension rather than a sixth basic X.800 service.

## Policy and threat model

- The owner is the only administrator. Protect private files from other macOS accounts and deny LAN access to runtime services.
- PHP projects and SQL dumps are selected by the owner and must be trusted. DAMMP does not isolate malicious PHP or other programs running as the same macOS user.
- SQL imports must be confined by database privileges to a fresh sandbox, not merely by a text filter.
- Restore must preserve active files and existing databases, verify backup checksums, and recover files into a fresh destination.
- Manage owned children only, handle port conflicts and ordinary failures safely, and request graceful database shutdown.
- Public hosting, multi-user security, regulatory assurance and evidentiary transaction processing are outside this profile.

## Authentication

Implemented: the logged-in macOS identity, OS-authenticated private database socket account, and generated-password phpMyAdmin cookie login. Empty passwords and root login in phpMyAdmin are disallowed.

Imports use temporary password-authenticated accounts. Their private credential files are removed, and their accounts are dropped after success or ordinary failure. An abrupt crash can interrupt cleanup; residual accounts remain restricted to their import sandbox and need review after a crash.

Limits: no additional app password/biometric gate protects the logged-in desktop session. Backups have no authenticated proof of origin.

## Access control

Implemented: loopback TCP bindings, PHP-FPM's private Unix socket, 0700 runtime directories and 0600 generated private files. Private directory checks reject symlinks/another owner's directory, and private writes use O_NOFOLLOW for the final component. Caddy's admin API and MariaDB local-infile are disabled. Services run without root privileges or a login agent.

The selected SQL file now executes using a temporary account granted privileges on exactly its new database, not the manager's administrative connection. Binary client mode disables local client commands. The text filter is only an early guardrail; server privileges enforce cross-schema/global restrictions.

Version 0.6.2 checks each website request through an owner-only Unix-socket canonical-path guard before static serving or PHP execution. Sensitive path segments are denied at all depths. Targets must remain inside public, standard Laravel public storage, or explicit owner-configured public link roots. Missing guard responses fail closed. Header spoofing must not bypass Caddy's generated original-URI header.

Limits: trusted PHP runs as the owner and can access that owner's resources. This request check is not an OS filesystem sandbox or a guarantee against same-user link-swap races between validation and file open. Explicit public mounts must be reviewed. phpMyAdmin's administrator remains intentionally privileged in this private instance. Further isolation is needed for untrusted applications.

## Confidentiality

Implemented: owner-only runtime/configuration files, public-directory routing, sensitive phpMyAdmin path denials and PHP upload-path denials. Passwords/SQL are absent from process arguments and manager event messages. The review observed 0700 runtime/config directories and a 0600 existing credential file.

Limits: local HTTP/database traffic, backups and stored credentials are not encrypted by DAMMP. Credentials use private files, not Keychain. FileVault and off-device storage protection are not established by this review. Service logs can contain request details; revealing/copying passwords exposes them to the current session. Same-user compromise, privileged inspection and unprotected disk/backup theft are not covered.

## Integrity

Implemented: SHA256 backup manifests, checksum verification before restore, fresh sandbox/recovered-file destinations, destination-contained archive extraction and skipping archived links. Dependency versions are locked; locally generated app signatures are verified.

Version 0.6.2 validates/extracts into private staging before SQL import, with configured expanded-byte, individual-file, entry-count and decode-time budgets. File modes are normalized to owner read/write plus optional owner execution; directories are private. Failed staging is removed without changing existing recovery folders. The private phpMyAdmin vendor overlay is pinned by Composer lock and bundle hash and preserves its existing configuration/session files; no shared component update is performed.

Limits: unsigned SHA256 manifests detect corruption, not someone who can replace both the files and manifest. Local ad-hoc signing does not establish an independent publisher identity. Backup creation is not an atomic cross-database/filesystem snapshot; direct database writers must stay idle during a backup.

## Non-repudiation

Not supplied and outside this single-owner profile. Owner-editable event logs are operational evidence, not cryptographic proof of origin or delivery. There are no signed receipts, trusted timestamps, independent witness or immutable audit store. A stronger requirement needs a separately protected signing identity and audit design.

## Availability, event detection and recovery

Version 0.6.3 publishes complete backups from reserved incomplete staging by rename after syncing their files/directories. Ordinary-failure cleanup is restricted to the current operation's new staging directory. Interrupted stages remain for owner review and cannot be restored; startup only reports them. PHP and Caddy recovery attempts are independent, and a completed backup path is retained in recovery errors. Dump/archive helpers now have guardians; manager termination requests their owned process groups to stop. Explicit Start checks readiness before accepting a live guardian as successful. These measures do not establish atomic cross-database/filesystem snapshots or physical power-loss guarantees.

Implemented: exclusive manager locking, child-owning guardians, port-conflict rejection, independent controls, rollback, graceful shutdown and tested restore/restart workflows. Backup ordinary failures now attempt to recover the exact previous PHP/Caddy states; recovery failures are reported explicitly.

Version 0.6.0 adds sampled readiness separately from owned-process liveness: an authenticated SQL query, a private FastCGI ping and identity-checked HTTP responses on both Caddy listeners. Probes have time/output bounds and stale results become Degraded. Diagnostic routes return fixed strings without credentials or application data and remain loopback-only. These checks do not establish continuous application health.

Version 0.6.1 adds sampled 5 MiB log rotation with three retained archives per named diagnostic log and seven-day archive expiry. Maintenance continues during manager operations, rejects linked/non-regular targets and reports failures in the footer. Activity uses bounded reads. Live service logs use copy-and-truncate, which can lose concurrent entries; oversized existing logs retain their latest 5 MiB. This is best-effort retention, not a hard disk quota or an immutable audit trail.

Limits: full disks, power loss, long shutdowns, large archive expansion and same-user termination remain risks. The local audit file is mutable and best-effort, not tamper-evident. Updates/advisory review remain manual.

## Verification

Close DAMMP first. Integration checks use its separate private stack and create test sandboxes/artifacts. Never commit the reference SQL:

```sh
cargo test --manifest-path manager/Cargo.toml --locked
cargo run --manifest-path manager/Cargo.toml --locked -- security-test
cargo run --manifest-path manager/Cargo.toml --locked -- control-test
cargo run --manifest-path manager/Cargo.toml --locked -- health-test
cargo run --manifest-path manager/Cargo.toml --locked -- crash-test
cargo run --manifest-path manager/Cargo.toml --locked -- self-test /absolute/path/to/trusted-reference.sql
```

Security-test checks cross-schema writes, system-table reads and local client-shell commands are denied; temporary accounts are cleaned up; and a failed backup recovers prior service state. Unit tests reject symlinked private paths. The reference self-test checks HTTP boundaries, all 20 reference tables, complete schema/data restore fingerprints and restart.

These are targeted local checks, not a comprehensive independent penetration test. Passing test evidence must be recorded separately from design claims.

### Local verification result — version 0.5.1

On the review date, four unit tests passed, including the symlink/private-file checks. Security-test passed actual loopback-listener inspection, cross-schema write denial, system-table read denial, local client-shell denial, temporary-account cleanup and failed-backup service recovery. Control-test and crash-test passed. The owner's 20-table reference import/restore retained the same complete schema/data fingerprint after restore and restart. HTTP checks also denied uppercase variants of sensitive .env and phpMyAdmin configuration paths. The tests used the separate DAMMP runtime.

These results establish the tested controls for the stated profile. They do not establish encryption, authenticated provenance, non-repudiation, or protection from a compromised owner account.

### Local verification result — version 0.6.0

On 15 November 2026, all 11 unit tests passed. Health-test passed independent readiness, live-but-failing probes for all three services, recovery, unexpected exits and intentional stops. Control-test, security-test and crash-test passed again. The installed desktop build showed Starting then Ready, retained independent readiness when PHP was stopped, and disabled dependent shortcuts. Overview, Databases, Sites and Settings fit the 900 × 460 content window without page scrolling. All DAMMP services were stopped after verification;

### Local verification result — version 0.6.1

On 16 November 2026, all 16 unit tests passed, including bounded rotation with an open append descriptor, archive count/age limits, compressed request archive reading, rejection of linked targets, preservation of active data on archive-creation failure, and maintenance error/recovery while the manager thread does no work. Health-test, control-test, security-test and crash-test passed against DAMMP's separate runtime. The installed, locally signed bundle was checked at default and minimum widths: Activity's folder button and retention note remain visible, with scrolling confined to log content. DAMMP services were stopped after verification;



### Local remediation and retest — version 0.6.2

On 17 November 2026, the five local finding areas were addressed: nested sensitive paths, private phpMyAdmin dependency versions, restore resource budgets, recovered-file permissions and canonical website targets. Twenty-one unit tests, 55 targeted VAPT checks, 16 compatibility checks and five release suites passed using disposable data; the self-test used a generated 20-table fixture. OSV returned zero advisory matches for the 58 pinned PHP packages. Optional dependency maintenance notices remain separate from demonstrated exploitability. The installed compact UI was checked with normal services left stopped. Before/after fingerprints confirmed unchanged normal databases, backups, generated credentials and phpMyAdmin configuration; shared Homebrew were not modified. Private evidence is retained in ignored outputs/work. This is not independent certification or a comprehensive native/shared-library audit.


### Local recovery verification — version 0.6.3

On 18 November 2026, 25 disposable recovery checks, 24 unit tests and five standard release suites passed. Confirmed fixes cover independent service recovery, marked incomplete backup publication, guardian-owned backup helpers and readiness-aware restart handling. Tests preserved a live unready service, interrupted a 60-second query gracefully, and checked committed/uncommitted rows after an owned server crash. File-capacity errors were bounded simulations (EFBIG/SIGXFSZ and injected ENOSPC), not a physically full disk. Sleep, reboot and physical power loss remain untested. Normal database, backup, credential and configuration content fingerprints matched before/after installation and first launch; The compact UI was checked with normal services stopped. Private evidence stays excluded from Git.


### Generated and UI regression verification — version 0.6.4

On 2 December 2026, seven generated disposable database cases plus their restart verification passed, along with a generated three-table supplied-file compatibility test and the health/control/security/crash suites. All 27 unit/UI tests passed, including 240 compact layout combinations, pointer-click navigation/password checks and a deliberately clipped-window negative control. The new generated entry point rejects an unmarked HOME before constructing a Stack; the runner refuses occupied ports and treats socket-permission failures as unavailable verification. Normal database, backup, credential and configuration content fingerprints matched before/after testing, installation and native launch. Native Settings, Databases and Sites were checked at minimum width with normal services stopped and password hidden. Generated tests do not cover every database object, native dialog, display/font setting or physical recovery scenario; they do not establish public-distribution readiness. Private evidence remains excluded from Git.

## Publication and stronger-profile decisions

Only source, lockfiles, bundle metadata, packaging/icon code and documentation may be published. Databases, SQL, credentials, runtime configuration, logs, backups, app bundles, outputs and scratch work stay excluded. A content/filename scan is useful but is not proof that source can never contain a secret.

If protection against disk theft/local interception, authenticated backup provenance or non-repudiation is required, this profile is insufficient. Keychain-backed secret storage, authenticated encryption, transport protection where appropriate, key recovery and separately protected audit/signing infrastructure must be designed and tested. None is obtained merely by adding a compliance label.
