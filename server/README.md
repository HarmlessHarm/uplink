# server/

The hosted service. Optional for plugin authors: they can run their own server and only verify our tokens.

- `auth/`: Better Auth (TypeScript, Node). Battle.net via `generic-oauth`, Discord built in, `jwt` (EdDSA, JWKS) and `oauth-provider` (OAuth 2.1 / OIDC for the desktop app and plugin servers). Runs at auth.uplink.harmless.tools.
- `ingest/`: Phase 1 has a small test relay here (files, no sign-in), see its README. Planned: Rust (axum) ingest/relay API with sqlx migrations. `POST /v1/plugins/{id}/messages`, `GET /v1/plugins/{id}/inbound`, pull API and signed webhooks for authors. Runs at api.uplink.harmless.tools.

Both share one Postgres (Neon in production, `compose.yaml` locally), in schemas `auth` and `ingest`. See [docs/architecture.md](../docs/architecture.md) sections 8 and 9.
