# Background input

The **In window** block (Windows section) runs its blocks aimed at one
window. In the background, keys, clicks, typing and scrolling go only to that
window, positions count from its top left, and color, text and find blocks
look at that window even while it's covered. Your own keyboard, mouse, focus
and clipboard stay where they are.

**Brought to front** focuses the window first and then uses the normal
desktop input, so it works everywhere the window blocks do. **Else bring it
to front** tries the background first and falls back when it can't.

## Where it works

Settings > Access > Background input says whether it's ready.

- **Linux:** KDE Plasma 6 on Wayland, with the Blockwork KWin plugin
  installed (below).
- **Windows:** built in. Keys, clicks and text are posted to the window as
  window messages (like AutoHotkey's ControlSend and ControlClick). Most
  desktop apps take them; apps that read raw input or DirectInput, which is
  most games, don't. Modifiers are set on the window's thread key state, so
  shortcuts like Ctrl+S work. A window running as administrator needs
  Blockwork as administrator too. Minimized windows can't be aimed at.
  Screen blocks read the window with PrintWindow, so it can be covered.
- **macOS:** built in, with Accessibility access. Events are posted to the
  window's app (CGEventPostToPid) and mouse events name the window, so the
  frontmost app and the real cursor stay put. Cocoa apps generally take
  keys and shortcuts; some apps ignore clicks that aren't from the real
  mouse, and some games read input in ways this doesn't reach. Screen
  blocks read the window on its own (needs Screen Recording access).

## KDE Plasma

Other routes (uinput, libei, the remote desktop portal, KWin's fake input)
all type into whichever window has focus, so they can't do this. The plugin
gives KWin a few extra input seats instead: each lane is a second keyboard
and pointer that only its window sees.

| App | Works |
|---|---|
| Qt, GTK 3 and 4, SDL3, Godot, winit apps | yes |
| Chromium, Electron, GLFW, SDL2 | no: they only use the first seat |
| XWayland apps | no: X11 has one seat |
| Firefox | only while it has one window open |

GTK apps only see seats that existed when they started, so an app started
before the plugin loaded needs a restart.

Some single-seat clients, including GPUI, release the main keyboard and
pointer when they discover a Blockwork seat. Plugin 0.1.1 reannounces the
main seat's capabilities to that client if it kept only the virtual devices.
GPUI still uses its saved virtual seat for window controls. Starting with
0.1.2, the plugin retries move and resize requests on the main seat only
when the real pointer is held on that window, the press serial matches,
and the client has no pointer on the requested lane.

GPUI also requests its clipboard on the last virtual seat before binding
any input devices. Plugin 0.1.3 routes this first clipboard request to the
main seat when the client has bound all four lanes. KWin handles clipboard
ownership and focus. The plugin does not read clipboard contents or sync
selections between seats. GPUI still does not support background input.

## Installing the plugin

KWin only loads plugins built for its exact version (down to the patch
release), so there's no one plugin to ship. Settings > Access >
Background input installs it for the current user, and an In window block
that needs it offers the same:

- It reads the running KWin's version over D-Bus and downloads the build for
  it from the `kwin-plugin-<plugin version>` GitHub release, checked against
  that release's `index.json`. `.github/workflows/kwin-plugin-builds.yml`
  builds one per KWin release from 6.0 on, each on an Arch Linux Archive
  snapshot from a day it was Arch's KWin (`scripts/kwin-plugin-matrix.py`),
  and a daily run adds new ones.
- With no build for that KWin (a distro-patched or brand new one), it builds
  the plugin on the computer from the sources compiled into Blockwork, through
  `flatpak-spawn --host` from the Flatpak. That needs CMake,
  extra-cmake-modules, a C++ compiler, KWin's development files, wayland,
  libxkbcommon and the Vulkan headers; the error names the distro's command.
- The plugin goes in `~/.local/share/blockwork/kwin-plugin/kwin/plugins/`,
  and `~/.config/plasma-workspace/env/blockwork-kwin-plugin.sh` adds that
  folder to `QT_PLUGIN_PATH`, which Plasma runs before KWin starts. No sudo.
  KWin only reads that path at startup, so a first install needs one log-out;
  if the folder is already on its path, KWin's `LoadPlugin` starts it at once.
  KWin can't swap a running plugin, so an update also waits for the next
  login. Remove plugin deletes both files.
- After a Plasma update the copy no longer matches KWin, and after a Blockwork
  update it may be older than the plugin this Blockwork ships. Either way
  Blockwork offers the update when it starts, and Settings has Update plugin
  and Remove plugin. Bump the version in `blockwork-kwin/CMakeLists.txt` and
  `metadata.json` whenever the plugin changes, so installed copies update and
  CI publishes a new `kwin-plugin-<version>` release.

Developers can still build and install it system-wide:

```bash
cmake -S blockwork-kwin -B build-kwin -DCMAKE_INSTALL_PREFIX=/usr
cmake --build build-kwin
sudo cmake --install build-kwin
```

`just run` does this through `just kwin-plugin`. On Arch and CachyOS the build
needs `sudo pacman -S --needed base-devel cmake extra-cmake-modules kwin wayland libxkbcommon vulkan-headers`.

## How it fits together

- `blockwork-core/protocols/blockwork-seat-host-v1.xml`: the private Wayland
  protocol between Blockwork and the plugin. Only unsandboxed clients, or a
  sandbox with the app id `com.blockworked.Blockwork`, may bind it.
- `blockwork-kwin/`: the plugin. Four seats made at KWin startup; a lane is
  lent to one connection and returned (with every key and button released)
  when it closes. It also keeps the window rendering while it's covered or
  minimized, and tells Blockwork when you touch the same window, so the macro
  waits a moment for you. On bind it puts the lane's pointer in the window's
  middle (games like Sober only take keys under a pointer) and waits for the
  app's next sync, since Qt only makes a window active, and runs its
  shortcuts, one round trip after keyboard focus arrives. KWin allows one
  pointer lock per window whatever the seat and disconnects an app that asks
  for a second, so a lock or confine an app asks for on a lane's pointer gets
  an inert object instead (Sober locks every pointer it has on a right click).
- `blockwork-core/src/macros/lane/`: the `Lane` trait and `LaneBackend`, which
  stands in for the strand's input backend inside the block, so every input
  block works unchanged. Typing sends a keymap made for the text, so your
  layout doesn't matter.
  `lane/windows.rs` and `lane/macos.rs` are the Windows and macOS lanes.
- `InWindow` in `macros/runner/control.rs` swaps the backend, the strand's
  origin and the screen source (`screen::set_capture_source`, KWin's
  `CaptureWindow`) for its body and puts them back after.

## Known gaps

- Windows and macOS lanes haven't been tried on real machines yet.
- Grabbing popups (menus) of the target app can take the user's keyboard,
  since KWin routes popups through its one main seat.
- Signals sent inside the block run on the desktop, not in the window.
- While the block runs, a Qt app treats the target as its active window, so
  shortcuts in another window of the same app wait until the block ends.
- The lane's pointer rests in the window's middle, so the app may show a
  hover there. It also can't be locked, so a game that turns the camera with
  a locked pointer only does so for your own mouse.
- Clipboard blocks still use the desktop clipboard.
- Downloaded builds come from Arch's KWin and Qt; a distro with an older Qt
  than Arch had for that KWin release may not load one. Settings then still
  says the plugin will start at the next login even after one; Build here
  instead then builds it on the computer.
- On KWin 6.0 to 6.7, window capture needs Blockwork's desktop file to list
  `org.kde.KWin.ScreenShot2` in `X-KDE-DBUS-Restricted-Interfaces`.

The seat-pool approach follows [Seatgeist](https://github.com/seatgeist/seatgeist)'s
agent seat (MIT or Apache-2.0); the code here is Blockwork's own.
