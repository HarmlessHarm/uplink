# sdk/

Small libraries for plugin authors' own servers. Each does only: envelope types, JWT verification against the Uplink JWKS (`iss`, `aud`, `exp`), and dedupe on message `id`.

- `rust/`: crate `uplink-sdk`, built on `uplink-protocol`.
- `typescript/`: npm package (name to be checked, e.g. `@uplink/sdk` or `uplink-sdk`).
- `python/`: `uplink-sdk`, managed with uv.

Each README carries a 20-line example: receive a batch from the generic AH addon and answer `{ accepted, rejected }`.
