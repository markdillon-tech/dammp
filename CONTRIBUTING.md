# Contributing to DAMMP

DAMMP is an experimental local development tool for Apple silicon Macs. For ordinary bugs, include the DAMMP version, macOS version, component versions, and steps using disposable data. Send security reports privately using [SECURITY.md](SECURITY.md).

Run these checks from the repository root before submitting a change.

```sh
cargo fmt --manifest-path manager/Cargo.toml -- --check
cargo test --manifest-path manager/Cargo.toml --locked
cargo build --manifest-path manager/Cargo.toml --release --locked
```

After staging the intended files, run `python3 scripts/check-source.py`. Before publishing, also run `python3 scripts/check-source.py --history` and review commit identities, GitHub branches, tags, Actions logs and any uploaded assets. Keep credentials, real data, backups and private diagnostics out of commits and issue reports.

For changes to database or service behavior, use the disposable integration workflow in the [user guide](docs/guide.md#validation).
