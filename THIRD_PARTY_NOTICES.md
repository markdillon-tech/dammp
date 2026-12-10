# Third-party components

The DAMMP Rust application and its dependencies are tracked in [Cargo.toml](manager/Cargo.toml) and [Cargo.lock](manager/Cargo.lock). Resolved Rust crates carry their upstream license terms. Use `cargo metadata --manifest-path manager/Cargo.toml --locked --format-version 1` to extract declared license metadata and consult the license files supplied by each crate.

DAMMP uses Homebrew installations of [PHP](https://www.php.net/license/), [MariaDB](https://mariadb.com/kb/en/licensing-faq/), [Caddy](https://github.com/caddyserver/caddy/blob/master/LICENSE), and [phpMyAdmin](https://www.phpmyadmin.net/license/). The phpMyAdmin overlay lists Composer packages and their declared licenses in [composer.lock](components/phpmyadmin/composer.lock). The pinned overlay is assembled at build time and included by the packaging script.

A future downloadable bundle needs an inventory of the exact contents and the applicable notices and source distribution requirements. Review the actual archive and linked dependencies before distributing it. This file identifies the source dependencies and where to find their terms.
