# scripts/

- `deploy-addon.ps1`: copy (or with `-Link`, junction) `addon/<Name>` into the WoW Forever AddOns folder. `-Name` defaults to `UplinkTest`. Backs up a folder it didn't create, refuses to replace a junction pointing elsewhere. `npm run addon:deploy`, `addon:link`, `addon:remove`.

Planned:

- `export-icons`: generate the Tauri icon set (ico, icns, png sizes) from `assets/icons/*.svg`.
- release helpers for the addon zip.
