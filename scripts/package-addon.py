"""Builds the release zip of the hub addon: .dev-data/dist/Uplink-<version>.zip.

The zip holds one folder, Uplink/, with exactly the files below plus the repo's license files.
Run: npm run addon:zip
"""

import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ADDON = ROOT / "addon" / "Uplink"
FILES = ["Uplink.toc", "Inbound.lua", "Uplink.lua", "Icon.tga", "CHANGELOG.md"]
LICENSES = ["LICENSE-MIT", "LICENSE-APACHE"]


def main() -> None:
    found = {p.relative_to(ADDON).as_posix() for p in ADDON.rglob("*") if p.is_file()}
    if found != set(FILES):
        sys.exit(f"unexpected or missing files in addon/Uplink: {sorted(found ^ set(FILES))}")

    toc = (ADDON / "Uplink.toc").read_text(encoding="utf-8")
    version = re.search(r"^## Version: (\S+)$", toc, re.M).group(1)
    if f"## {version}\n" not in (ADDON / "CHANGELOG.md").read_text(encoding="utf-8"):
        sys.exit(f"CHANGELOG.md has no entry for {version}")

    # The app replaces Inbound.lua in the game folder. Never ship a real one.
    inbound = (ADDON / "Inbound.lua").read_text(encoding="utf-8")
    code = [line for line in inbound.splitlines() if line.strip() and not line.startswith("--")]
    if code != ["UplinkInbound = nil"]:
        sys.exit("Inbound.lua is not the empty stub")

    out = ROOT / ".dev-data" / "dist" / f"Uplink-{version}.zip"
    out.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for path in [ADDON / f for f in FILES] + [ROOT / f for f in LICENSES]:
            z.write(path, f"Uplink/{path.name}")
    print(f"Built {out}")


if __name__ == "__main__":
    main()
