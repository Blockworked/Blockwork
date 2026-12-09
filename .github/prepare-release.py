"""Validate release downloads and render notes for the requested version."""

import argparse
from pathlib import Path
import re


# Every download asset name carries the release version (without a leading
# ``v``) so downloads of different releases don't collide in one folder.
# ``{version}`` is substituted by downloads_for(). This list must stay in
# sync with the asset names produced by .github/workflows/release.yml;
# .github/tests/test_release.py pins the Windows/macOS/Linux shapes.
_DOWNLOAD_TEMPLATES = [
    ("Windows x86_64 (installer)", "blockwork-windows-x86_64-{version}-setup.exe", True),
    ("Windows x86_64 (portable Qt bundle)", "blockwork-windows-x86_64-{version}.zip", True),
    ("Windows x86_64 (MSIX, for the Microsoft Store)", "blockwork-windows-x86_64-{version}.msix", True),
    ("Windows arm64 (MSIX, for the Microsoft Store)", "blockwork-windows-arm64-{version}.msix", True),
    ("Windows arm64 (installer)", "blockwork-windows-arm64-{version}-setup.exe", True),
    ("Windows arm64 (portable Qt bundle)", "blockwork-windows-arm64-{version}.zip", True),
    ("Linux x86_64 (AppImage)", "blockwork-linux-x86_64-{version}.AppImage", True),
    ("Linux x86_64 (Flatpak)", "blockwork-linux-x86_64-{version}.flatpak", True),
    ("Linux arm64 (AppImage)", "blockwork-linux-arm64-{version}.AppImage", True),
    ("Linux arm64 (Flatpak)", "blockwork-linux-arm64-{version}.flatpak", True),
    ("Arch Linux x86_64 (.pkg.tar.zst)", "blockwork-arch-x86_64-{version}.pkg.tar.zst", True),
    ("Arch Linux ARM aarch64 (.pkg.tar.zst)", "blockwork-arch-aarch64-{version}.pkg.tar.zst", True),
    ("Ubuntu 26.04 x86_64 (.deb)", "blockwork-ubuntu-26.04-amd64-{version}.deb", True),
    ("Ubuntu 26.04 arm64 (.deb)", "blockwork-ubuntu-26.04-arm64-{version}.deb", True),
    ("Ubuntu 26.10 x86_64 (.deb)", "blockwork-ubuntu-26.10-amd64-{version}.deb", True),
    ("Ubuntu 26.10 arm64 (.deb)", "blockwork-ubuntu-26.10-arm64-{version}.deb", True),
    ("Debian 13, Ubuntu 24.04 and newer x86_64 (.deb, Qt bundled)", "blockwork-linux-x86_64-{version}.deb", True),
    ("Debian 13, Ubuntu 24.04 and newer arm64 (.deb, Qt bundled)", "blockwork-linux-arm64-{version}.deb", True),
    ("macOS arm64 (app bundle, unsigned)", "blockwork-macos-arm64-{version}.app.zip", True),
    ("macOS x86_64 (app bundle, unsigned)", "blockwork-macos-x86_64-{version}.app.zip", True),
]


def downloads_for(version):
    """The (label, filename, required) downloads for a release version.

    Accepts the version with or without a leading ``v``.
    """
    version = version.removeprefix("v")
    return [
        (label, filename.format(version=version), required)
        for label, filename, required in _DOWNLOAD_TEMPLATES
    ]


def release_body(changelog, tag, artifacts):
    version = tag.removeprefix("v")
    section = []
    found = False
    for line in changelog.splitlines():
        if line.startswith("## ["):
            if found:
                break
            found = bool(re.match(r"^## \[" + re.escape(version) + r"\](?:\s|$)", line))
        if found:
            section.append(line)
    if not section:
        raise ValueError(f"No changelog section for {tag}")

    rows = []
    missing = []
    for label, filename, required in downloads_for(version):
        path = artifacts / filename
        if path.is_file() and path.stat().st_size:
            rows.append(f"| {label} | `{filename}` |")
        elif required:
            missing.append(filename)
    if missing:
        raise ValueError("Missing or empty required release artifacts: " + ", ".join(missing))
    return "\n".join(section).rstrip() + "\n\n## Downloads\n\n| Platform | File |\n|---|---|\n" + "\n".join(rows) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--artifacts", type=Path, required=True)
    parser.add_argument("--changelog", type=Path, default=Path("CHANGELOG.md"))
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        body = release_body(args.changelog.read_text(), args.tag, args.artifacts)
    except ValueError as error:
        parser.exit(1, f"{error}\n")
    args.output.write_text(body)


if __name__ == "__main__":
    main()
