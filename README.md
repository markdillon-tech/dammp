# DAMMP

![DAMMP banner with a mint stack icon, Apple silicon and MIT badges](docs/assets/dammp-banner.svg)

**A compact local development stack for PHP and Laravel on Apple silicon Macs.**

[Quick start](#quick-start) · [User guide](docs/guide.md) · [Changelog](changelog.md) · [Contributing](CONTRIBUTING.md)

## Why we built it

DAMMP started as a personal tool to make everyday PHP development simpler. Open one native window to start PHP-FPM, MariaDB, and Caddy, see which services are ready, and open your site or phpMyAdmin. When you need to test a database change or verify a backup, import or restore it into a separate database.

- **Control your stack** — start and stop services individually or together, and see versions and readiness at a glance.
- **Run a project locally** — point DAMMP at a project's public folder for PHP and Laravel development.
- **Test database changes** — import trusted SQL, create backups, and restore to a fresh database and a separate files folder.

## Quick start

Use an Apple silicon Mac with Homebrew, Python 3, and Composer. See the [user guide](docs/guide.md#requirements) for supported versions and setup details.

```sh
HOMEBREW_NO_INSTALL_CLEANUP=1 brew install rust php mariadb@11.8 caddy phpmyadmin
python3 scripts/prepare-phpmyadmin.py
cargo run --manifest-path manager/Cargo.toml --locked
```

On first launch, choose **Settings → Repair configuration**. Then select **Start all** in Overview and open the [local welcome page](http://127.0.0.1:8741). The [packaging guide](docs/guide.md#build-and-run) covers building a macOS app bundle.

> **Local development only.** DAMMP binds to loopback. Use trusted projects and SQL dumps, and store backups on a protected disk. Backups are unencrypted. See the [security policy](SECURITY.md) for details and private reporting.

## Project

[Roadmap](tasks.md) · [Automated checks](.github/workflows/checks.yml) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)

- **Mark Dillon** — project creator and maintainer.
- **OpenAI Codex** — AI contributor for development, testing, and documentation.
