# scripts/

- `deploy-addon.ps1`: copy (or with `-Link`, junction) `addon/<Name>` into the WoW Forever AddOns folder. `-Name` defaults to `UplinkTest`. Backs up a folder it didn't create, refuses to replace a junction pointing elsewhere. `npm run addon:deploy`, `addon:link`, `addon:remove`.
- `package-addon.py`: build the release zip of the hub addon (`.dev-data/dist/Uplink-<version>.zip`) for CurseForge. Fails when a file is unexpected or `Inbound.lua` is not the empty stub. `npm run addon:zip`.

Planned:

- `export-icons`: generate the Tauri icon set (ico, icns, png sizes) from `assets/icons/*.svg`.
