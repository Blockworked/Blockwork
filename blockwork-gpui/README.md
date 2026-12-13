# Blockwork GPUI

Experimental desktop frontend for G6. The separate Cargo workspace keeps the
GPUI dependencies out of Blockwork's regular build and release jobs.

Build the daemon from the Blockwork root, then build the frontend from this
directory. Run the two executables from the same directory so the shared
client can start the daemon if needed. Use the same debug or release profile
for both executables.

```sh
cargo build --locked -p blockwork-daemon
cd blockwork-gpui
cargo build --locked
cp ../target/debug/blockwork-daemon target/debug/
target/debug/blockwork-gpui
```

The frontend uses the sibling `blockstitch` checkout while G4 is in progress.
Both crates pin standalone GPUI v0.3.0 at `531fd5d` and use Rust 1.100.0.

The shell opens macros from the library popup, edits them on the canvas with
the palette laid over it, runs and records them, shows run marks,
breakpoints, the debugger bar and the activity panel, and sends edits, undo,
redo and save through the daemon. The header has the macro menu, Record with
its settings, and narrower layouts as the window shrinks. Dialogs cover new
macro, templates, delete, move to folder, macro settings, recording settings,
import review, bundles, language, input diagnostics and the KWin plugin, and
Settings' secret entry. A picker slot on the canvas opens its picker: the
schedule, time and date-and-time popups (beside the slot), the app selector,
the signal and global pickers, the controller and USB device pickers, and the
screen point, region, window and element picks (with the native element list
when an element can't be told apart on screen). A detect block's model button
opens the detection model picker, and a USB trigger's button the USB picker. Controls show Qt's tooltips, and the recording target strand
has its badge. Block menus follow Qt per target (Run strand on a
strand's top block, the recording target), fields have Qt's text menu, and run
trace rows, linked errors and the debugger bar reveal their block. The G7 pages
so far are the block library (the palette's Browse), the Community page, the
window designer (a window block's Design Window) and the inspector window (the
macro menu). On Linux it draws its own frame like the Qt app: shadow, rounded
outline, resize grips, a draggable title bar and window buttons.

For captures, `BLOCKWORK_GPUI_OPEN` opens something once the macro shows:
`library`, `community`, `block_library` (or `block_library:<pack key>` for a
pack's page), `window_designer` (the macro's first window block), `inspector`,
`trace`, `import:<path>`, `macro_settings:<tab>`, `onboarding` (the welcome
page), `trainer` or `trainer:<project folder>` (the detector trainer),
`trainer_dialog:<name>` (the trainer with `new_project`, `train`,
`model_test`, `rename_label` or `remove_training` open, once a project is),
`language` (Settings' language dialog) or a macro menu action such as `bundle`. The editor's block and data dialogs open with
`schedule[:<cron>]`, `app_selector`, `launch_options`, `signals`,
`rename_signal:<name>`, `variable`, `list`, `dict`, `rename_variable:<name>`,
`globals`, `signal_picker[:<name>]` or `set_value:<variable>`; the
device pickers with `controller`, `usb[:<pattern>]`, `model` and
`native_ui[:<app>]` (the controller, USB and element ones write nowhere; the
element list searches `<app>` once it is listed). `time[:<text>]` and
`date_time[:<text>]` show a slot's time popup (it writes nowhere).
`recording:countdown` and `recording:active` preview the recording overlay,
and `pick:image`, `pick:region`, `pick:window` or `pick:element` start a
screen pick for the macro's first matching block. Only use the picks in a
headless session: they cover every screen with an always-on-top window.
`BLOCKWORK_GPUI_APPS` names a JSON app list the app selector shows instead
of the installed apps, and `BLOCKWORK_GPUI_DEVICES` a JSON object of canned
picker replies (`{"list_usb_devices": {"data": [...]}}`, or `{"error": ...}`)
answered instead of the daemon's. `BLOCKWORK_GPUI_TRACE` names a completed
run trace (`{documentId, failures}`) for the activity panel's Run trace tab.

For a smoke run that leaves your macros and settings alone, point `HOME` and
the `XDG_*` directories at an empty folder. Keep `XDG_RUNTIME_DIR` short (a
relative `r` works) since the daemon socket path has a length limit, and set
`WAYLAND_DISPLAY` to the full path of your compositor socket.

## Editor parity

`parity/editor.sh <out-dir> [dark|light]` opens the same macro in the Qt app
and in this shell, each in its own headless `kwin_wayland --virtual`,
captures both with Spectacle and compares them with blockstitch's
`tests/parity/compare.py`. It needs both apps and the daemon built in debug,
and fails below `PARITY_MIN_SSIM` (0.9 by default). `PARITY_MACRO` picks
another fixture, `PARITY_SETTLE` the seconds to wait before capture, and
`PARITY_KEEP=1` keeps the temporary state folder.

## Page parity

`parity/pages.sh <page> <out-dir> [dark|light]` does the same for a G7 page:
`block_library`, `community`, `window_designer` or `inspector`. The Qt app is
driven to the page with KWin's fake input (`parity/fake-input`, build it with
`cargo build` there), only inside the headless session; the GPUI shell opens it
with `BLOCKWORK_GPUI_OPEN`. Both talk to `parity/mock_site.py`, a local stand-in
for the Community site serving blockwork-model's block pack fixtures and a few
macro listings, so captures don't depend on the network.

`parity/dialogs.sh <out-dir> <page> [dark|light]` opens one of the block or data dialogs
over `parity/pages/macro.json` in this shell, and the same dialog in Qt
through blockwork-qt's QML test runner (offscreen, with Plasma's default
font settings), then compares the dialog's box. `<page>` takes the same
names as `BLOCKWORK_GPUI_OPEN`, plus `language`, `controller`, `usb`, `model`
and `native_ui`; the pickers answer from `parity/fixtures/devices.json` in
both apps, and the Qt language list gets the language details the GPUI build
compiled in. `PARITY_DAEMON` names the daemon binary. The scripts stop only
the processes they started, by PID (`parity/stop_own.sh` for a daemon an app
started under the run's own runtime folder).

`parity/trainer.sh <out-dir> [dark|light] [scene...]` does the same for the
welcome page and the detector trainer. Scenes are `onboarding`,
`trainer-empty`, `trainer-projects`, `trainer-review` and `trainer-approved`.
`parity/trainer_fixture.py` writes each scene's projects, and
`parity/drive.py` opens the page through the daemon before the app starts,
so both apps begin on the same screen.

## Overlays

The screen, window and element pickers and the recording overlay live in
`overlay_window.rs` (one always-on-top window per screen), `screen_overlay.rs`,
`element_picker.rs`, `screen_picker.rs` (the daemon side) and
`recording_overlay.rs`. On Wayland the screen overlay is a wlr layer-shell
surface per output, falling back to fullscreen windows where the compositor
has no layer shell (GNOME); the element picker always uses titled fullscreen
windows so the daemon can skip them. X11 gets one override-redirect window
over the root and RandR monitors for the bars. Windows and macOS use GPUI's
pop-up windows and are untested.

`parity/overlays.sh <out-dir> <countdown|active> [dark|light]` compares the
recording overlay's card with Qt's, through the QML test runner.
`parity/fixtures/overlays.json` is a macro with one block per pick, for
trying the `pick:` opens.

## Prompts

`blockwork-gpui --prompt` is the GPUI twin of the Qt `blockwork --prompt`
process the daemon starts for macro dialogs (PromptWindow.qml): asks, yes or
no, choices, messages, permission questions, file and folder picks, menus,
tooltips and macro forms with every part MacroFormLayout draws. It reads the
same request on stdin, takes a live form's patches on the lines after it, and
prints the same reply lines. Tooltips and menus are Wayland layer-shell boxes
where the compositor has them (a tooltip takes no input), else frameless
pop-ups.

The daemon still starts the Qt app by default. `BLOCKWORK_PROMPT_UI=gpui`
makes it start `blockwork-gpui` from its own folder instead, and
`BLOCKWORK_PROMPT_EXE` names any prompt program. With no Qt app next to the
daemon it falls back to `blockwork-gpui` on its own.

`BLOCKWORK_PROMPT_SCRIPT` is a test hook that fills a prompt without input:
a JSON list of `{"wait": ms}`, `{"set": part, "value": v}`, `{"click": part}`,
`{"text": s}`, `{"choose": i}`, `{"accept": true}` or
`{"answer": a, "text": s}` steps, parts named by ID, variable or label.

`parity/prompts.sh <out-dir> [dark|light] [scene...]` shows each request in
`parity/prompts/` with both programs in their own headless KWin, crops the
screen to the dialog and compares them. With `PROMPT_INPUT` set to
`parity/fake-input` steps both get the same input and their replies must
match (`PROMPT_SHOT_AFTER=1` captures after it). `PARITY_QT` names the Qt app.
`parity/prompts_daemon.sh <out-dir>` runs a macro that shows a form and then
a message through the daemon, with each program, fills the form with fake
input and checks the daemon traffic is the same.

## Platform checks (G9)

`parity/platform.sh <out-dir> <name>` runs the shell, or the Qt app with
`PLATFORM_APP=qt`, in a headless KWin with `PLATFORM_SCALE` (one value, or
one per output: `1,1.5`), `PLATFORM_OUTPUTS` and `PLATFORM_LAYOUT` (an xkb
layout such as `de` or `fr`), captures the screen before and after
`PLATFORM_STEPS` fake input, and with `PLATFORM_A11Y=1` writes the AT-SPI
tree (`PLATFORM_A11Y_PRESS` presses buttons by name first). See the script
for the rest. `KNOWN-DIFFERENCES.md` is the tester-facing list of gaps.

## Packaging

The preview is an optional extra binary beside the Qt app, never in its
place. `just gpui-install` builds the daemon and this crate in release and
installs `blockwork-gpui` into `/usr/lib/blockwork` next to the installed
daemon, with `/usr/bin/blockwork-gpui` and its own desktop entry.
`packaging/linux/install.sh` does the same when `GPUI_BIN` names the binary;
without it, packages are unchanged. The `GPUI preview` workflow builds and
tests it on Linux and uploads a tarball with the daemon; it needs the
blockstitch branch with the GPUI crates (`gpui` by default) on GitHub.

A Flatpak would need, in order: a fixed blockstitch commit for the GPUI
crates instead of the sibling path; `flatpak-cargo-generator` run on this
crate's `Cargo.lock` into a second sources file (it adds the GPUI git
checkout at `531fd5d`); Rust 1.100 (the SDK's rust-stable extension once it
has it); and a module that builds with `--offline` and installs `blockwork-gpui` and
`com.blockworked.Blockwork.GPUI.desktop` into `/app`.
