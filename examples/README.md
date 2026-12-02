# examples/

- `uplink-test/manifest.json`: the manifest of the internal test plugin (`addon/UplinkTest`), pointing at the local test relay. `npm run dev:uplink` uses this folder as its plugins folder.

- `ah-addon/`: a minimal plugin built around a generic auction house addon: a tiny addon that calls `Uplink:Send`, its manifest, and a small receiving server using one of the SDKs. It doubles as an end-to-end test.
