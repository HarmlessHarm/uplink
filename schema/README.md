# schema/

The public contract, JSON Schema 2020-12, published at `https://uplink.harmless.tools/schema/`.

- `manifest-v1.json`: a plugin manifest (draft in [docs/architecture.md](../docs/architecture.md) section 5).
- `envelope-v1.json`: one outbox/push message.
- `inbound-v1.json`: what a pull endpoint may return.
- `examples/valid/` and `examples/invalid/`: test cases. Every schema change adds examples.

Published files are never edited in a breaking way; a breaking change is a new `-v2` file.
