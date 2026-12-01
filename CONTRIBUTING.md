# Contributing to Uplink

Thanks for helping. Uplink is early: the design is in [docs/architecture.md](docs/architecture.md) and most folders are still empty. Open an issue before starting anything large, so we can agree on the approach first.

## Setup

Install the tools in [docs/development.md](docs/development.md#tools-to-install), then:

```
pre-commit install
```

## Branches and pull requests

- `main` is always releasable. Work on a branch (`feat/...`, `fix/...`, `docs/...`) and open a pull request.
- Keep a PR to one change. Include tests: busted specs for the addon, `cargo test` for Rust, schema examples for schema changes.
- CI must be green: formatting, lint, tests on Linux and Windows.
- Changes to `schema/`, the envelope, the `UplinkDB` format, the server API or auth need a note in the PR on compatibility: who breaks, and what keeps working.

## Commits

Short imperative subject line (`Add outbox pruning on load`), a body that explains why when it isn't obvious. No need for a strict convention.

## Style

- Rust: `rustfmt` defaults, `clippy -D warnings`.
- Lua: StyLua (`stylua.toml`), luacheck clean. Lua 5.1 only: no `goto`, no integer division, no `utf8` library.
- TypeScript/React: Prettier + ESLint (config added with the first package).
- Docs: plain English, short sentences. Examples use the generic "AH addon", not real third-party addons.

## Ground rules

- No in-game automation: nothing that buys, posts, cancels, mails, or runs on a timer. PRs that add it are closed.
- No real player data in the repo: no real SavedVariables, character names, account names or BattleTags. Use scrubbed or generated fixtures.
- Report security issues privately (see [SECURITY.md](SECURITY.md)), not in a public issue.

## License of contributions

Uplink is dual-licensed under MIT or Apache-2.0. Unless you say otherwise, any contribution you submit is licensed under the same terms, without additional conditions.
