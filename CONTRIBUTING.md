# Contributing

External contributions cannot be accepted yet. Issues are welcome.

- Set up: [DEVELOPMENT_SETUP](docs/04-engineering/DEVELOPMENT_SETUP.md)
- Git: one task per branch, Conventional Commits
- Before a change is done: `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `pnpm --dir apps/desktop build`, and `scripts/e2e/run.py` for interface, storage or sync changes
- After changing a dependency: `python3 scripts/third_party_notices.py`
- Never commit real activity data or screenshots; tests and pictures use sample data

Rules: tests with behaviour changes. A change that collects a new kind of data needs an update to [DATA_COLLECTION](docs/05-privacy/DATA_COLLECTION.md) in the same pull request.
