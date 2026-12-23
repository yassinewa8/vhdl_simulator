"""Writes the licences of every Rust package built into the app.

    python collect-licences.py OUTPUT.txt

Most of these licences (MIT, BSD, ...) ask for their text to be passed on
with the program. Stops with an error if a package's licence isn't one of
the kinds CLAUDE.md allows, as a last check before shipping.
"""

import json
import subprocess
import sys
from pathlib import Path

TARGET = "x86_64-pc-windows-msvc"
LICENCE_FILES = ("licen", "copying", "notice", "ofl", "unlicense")
NOT_ALLOWED = ("GPL", "EUPL")


def shipped_packages():
    """Every package the two programs are built from, except our own."""
    output = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
        check=True, capture_output=True, encoding="utf-8").stdout
    metadata = json.loads(output)
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}

    to_visit = [p for p in metadata["workspace_members"] if packages[p]["name"] in ("app", "cli")]
    found = set()
    while to_visit:
        package = to_visit.pop()
        if package in found:
            continue
        found.add(package)
        for dependency in nodes[package]["deps"]:
            # "kind" is empty for normal dependencies, not test or build ones.
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                to_visit.append(dependency["pkg"])
    ours = set(metadata["workspace_members"])
    return sorted((packages[p] for p in found - ours), key=lambda p: (p["name"], p["version"]))


def is_allowed(licence):
    """True if at least one of the alternatives ("A OR B") is allowed."""
    alternatives = licence.replace("/", " OR ").split(" OR ")
    return any(not any(bad in choice for bad in NOT_ALLOWED) for choice in alternatives)


def licence_texts(package):
    folder = Path(package["manifest_path"]).parent
    files = [f for f in sorted(folder.rglob("*")) if f.is_file() and f.name.lower().startswith(LICENCE_FILES)]
    # Not source files that happen to be called e.g. `license.rs`.
    files = [f for f in files if f.suffix.lower() not in (".rs", ".toml", ".json")]
    return [f.read_text(encoding="utf-8", errors="replace").strip() for f in files]


def main():
    packages = shipped_packages()
    refused = [p["name"] for p in packages if not is_allowed(p["license"] or "GPL?")]
    if refused:
        sys.exit(f"Check the licence of these packages before shipping: {', '.join(refused)}")

    users = {}  # licence text -> packages with exactly that text
    without_text = []
    lines = ["Rust packages built into NVC Studio (source: https://crates.io)", ""]
    for package in packages:
        name = f"{package['name']} {package['version']}"
        lines.append(f"{name}: {package['license']}")
        texts = licence_texts(package)
        for text in texts:
            users.setdefault(text, []).append(name)
        if not texts:
            without_text.append(name)
    if without_text:
        lines += ["", "Packages published without a licence text of their own (the licence named above",
                  "applies; its text appears below with other packages): " + ", ".join(without_text)]
    for text, names in users.items():
        lines += ["", "=" * 78, ", ".join(dict.fromkeys(names)), "=" * 78, "", text]
    Path(sys.argv[1]).write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(packages)} packages, {len(users)} different licence texts, {len(without_text)} without a text")


main()
