# Blockwork

A native app for visually creating and running macros on Windows, Linux,
and macOS. Qt is the default interface. Switch to GPUI in Settings > General.

Working on the code? [CONTRIBUTING.md](CONTRIBUTING.md) covers the layout,
tests, and how to add a block or reporter.

## Building

### Build
```bash
git clone https://github.com/Blockworked/blockwork.git Blockwork && cd Blockwork
just
```

Cargo fetches the Lucide icons (`lucide-qt`) from its tagged release. The Blockstitch core and native QML frontend
are fetched from the same pinned Git revision, so their APIs stay in sync.
The desktop build needs Rust 1.100 or newer and builds both interfaces. It fetches a pinned, checksum-verified QWindowKit archive into its
build cache and compiles it automatically. It
requires CMake 3.19+, a C++17 compiler, and a full Qt 6.10+ SDK with its CMake files
and private development headers. Set `QMAKE` to that SDK's `qmake` if multiple Qt
installations are present. The first build needs network access; offline builds
can supply QWindowKit through `BLOCKWORK_QWINDOWKIT_SOURCE_DIR`. Release packaging uses
`windeployqt`/`macdeployqt` to include the dynamic Qt runtime.

### Installation

AUR: `blockwork`

```bash
just install
```

This builds before installing. On Windows it builds and silently installs a local
Inno Setup package; on macOS it installs the app bundle into `/Applications`.

`just replace` builds, uninstalls, and reinstalls that same install. On Windows,
`just replace-msix` builds, signs, and installs a local MSIX package instead
(certificate installation requires elevation).

To build and launch from the checkout, use `just run`. On Windows this stages the
editor, daemon, and Qt runtime in `dist/windows-local` before launching.

### Windows installer

Release builds of the Windows installer are published automatically on each
GitHub release. To build one locally:

1. Install [Inno Setup 6](https://jrsoftware.org/isdl.php) (one-time).
2. Run:
   ```powershell
   pwsh -File scripts/build-installer.ps1
   ```
   This produces `dist\blockwork-windows-x86_64-0.6.2-setup.exe` (with the
   version from `Cargo.toml`).

## Linux

Any distribution: install from the Flatpak repo, which then updates with
`flatpak update`:

```sh
flatpak install https://flatpak.blockworked.com/blockwork.flatpakref
```

Fedora 43 and newer: `sudo dnf copr enable ethanstokes/Blockwork`, then
`sudo dnf install blockwork`.

Ubuntu and Debian: each release has a `.deb` built against Ubuntu 26.04's and
26.10's own Qt, and one with Qt bundled for Debian 13, Ubuntu 24.04 and other
releases whose Qt is older than 6.10. Install it with
`sudo apt install ./blockwork-*.deb`.

Arch Linux: `blockwork` (built from source), `blockwork-bin` (prebuilt) or
`blockwork-git` from the AUR. Nix: `nix run github:Blockworked/Blockwork`, or
`programs.blockwork.enable` from the flake's NixOS module. See
[packaging/linux](packaging/linux/README.md) for how the packages are made.

Recording input and playing back macros uses `/dev/uinput` and `/dev/input/event*`
directly, so your user needs to be in the `input` group:

```bash
sudo usermod -aG input $USER
```

Log out and back in (or reboot) for the new group membership to take effect.
