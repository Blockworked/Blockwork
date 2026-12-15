# GPUI overlay and platform checks

## Linux session results

These checks ran against the `7a4c316` line in a private KWin virtual
session with a temporary settings directory, session bus and daemon.
KWin fake input exercised the on-screen controls. Landlock kept the
session away from host input devices. Xwayland rows use its X11 client
backend inside KWin.

| Surface | KDE Wayland | Xwayland |
| --- | --- | --- |
| Screen picker | Captured and saved a 60 × 50 image at 100%. Selected a region on the 150% secondary output beside a 100% primary and saved `1440,210,80,70`. | Saved a 60 × 50 image with GPUI on X11 and the daemon on Wayland. With GPUI, daemon and target all on X11, three runs saved a 160 × 50 PNG matching the selected pixels exactly (Enter twice and Use selection once). |
| Window picker | Selected the private target and saved its title, `Private picker target`. | Saved the same title with both the GPUI editor and the target on Xwayland. |
| Element picker | Saved `app=python3; name=Private test button; role=label` from a GTK4 target. The GTK3 target opened the search fallback. | Saved the same GTK4 selector with GPUI, the target and daemon using X11. |
| Recording overlay | The daemon entered countdown and active states. The Stop recording button returned the editor to idle. Raw device recording was outside this isolated run. | AT-SPI's Record action entered countdown and the recording card appeared when the daemon went active. |
| Macro form and message | `prompts_daemon.sh` drove actual Qt and GPUI prompts from the same macro. Both replied with the same values and closed cleanly. The second prompt displayed `Ann Lee\|true\|HTML\|72`. | The same macro showed the form and summary on the GPUI X11 backend and both prompts sent final replies. |
| Tooltip | The target button received the click under the centered tooltip. The tooltip expired and exited successfully. | The original X11 tooltip intercepted the click. With the empty X11 input shape, the target received clicks through the tooltip and beside it. |
| Keyboard and scale | At 125%, German physical keys appended `zü` to `report`. At 150%, French circumflex, E and É keys returned `reportêé` in both GPUI and Qt. IME preedit still needs coverage. | Non-US layout and mixed DPI pending. |
| Accessibility | AT-SPI exposed canvas slots and headings. It opened Settings, selected `Games` from a choice prompt and selected `Paste as plain text` from a menu prompt. The slider retest below covers numeric value changes. Screen-reader speech and canvas move announcements still need an end-to-end check. | AT-SPI exposed shell controls and activated Record. Screen-reader speech remains pending. |

### Macro form slider retest

In a private KDE Wayland session, AT-SPI reported the Name field, Format
combo box and Detail slider. Setting Detail from 40 to 72 updated both
the accessibility tree and the live prompt reply. Tab reached the slider,
Right increased it to 73, and Tab followed by Shift+Tab returned to the
slider. Left, End and Home sent 72, 100 and 0. The Qt and GPUI daemon
prompt replay also produced matching mouse-driven replies.

Run from the Blockwork root with the GPUI app and fake-input built.
Check `slider-a11y.txt` for 40 and 72 and `slider-replies.jsonl` for the
five changes. Set `PARITY_FAKE` if the driver is outside its default folder.

```sh
PLATFORM_PROMPT=blockwork-gpui/parity/prompts/form.json \
PLATFORM_A11Y=1 PLATFORM_A11Y_PRESS="'set-value:Detail=72'" \
PLATFORM_STEPS='key 15 wait 200 key 15 wait 200 key 15 wait 200 key 15 wait 200 key 106 wait 300 key 15 wait 250 press 42 key 15 release 42 wait 250 key 105 wait 300 key 107 wait 200 key 102 wait 300' \
    blockwork-gpui/parity/platform.sh "$(mktemp -d)" slider
```

### Other retests

The keyboard retest used the same `cdc993b` GPUI binary with both drivers.
With the French layout and the `text` prompt, send `key 26 key 18 key 3 key 28`
in one fake-input invocation. The original driver returned `reporteé` even
with 250 ms between keys. Wayland and XKB traces showed KWin adding seat
capabilities on fake-input authentication. GPUI rebound the keyboard and
loaded a fresh keymap between the dead key and E, losing the compose state.
The driver now completes an authentication roundtrip and allows 500 ms for
clients to process device changes before input. With the new driver the same
compose state produced `ê`, and two successive compositions followed by É
returned `reportêôé`. This checks typing on a settled seat. A seat capability
change during composition can still interrupt it in GPUI `531fd5d`.

The screen picker retest used builds based on `f127059` with the Xwayland
capture and overlay fixes. The original daemon got `BadMatch` reading the
Xwayland root. The retest used KWin at 100% with screenshot permission
enabled, verified the overlay at (0, 0) and editor focus after acceptance,
then decoded the saved FindImage PNG and compared it with the same crop
from a pre-picker screenshot. The integrated build at `f4624a8` repeated
the exact match with Enter and Use selection. Native Wayland matched the
160 × 50 crop with fixed target colors. The default GTK button dims when
it loses focus, so a screenshot taken before opening the picker differs.

GNOME Shell and a standalone Xorg server were unavailable. The GNOME
fullscreen overlay fallback needs a compositor run, including individual
output placement, focus restoration and capture portal permission.

## Native platform matrix

The dual-package workflow has Windows x64/ARM64 and macOS Intel/Apple
Silicon build entries. This run had a Linux Rust target and private Linux
compositors. No native Windows or macOS build or GUI test was executed.

| Check | Windows 11 (x64, ARM64) | macOS (Apple Silicon, Intel) |
| --- | --- | --- |
| Install and start | Pending. Stage the installer and portable package. Confirm Qt opens first, switch to GPUI and reopen from the tray. | Pending. Stage the app bundle, open Qt first, switch to GPUI and reopen from the Dock and tray. |
| Screen, window and element pickers | Pending. Verify capture and title on both displays and pick a named UI Automation control. Cancel each picker and confirm editor focus returns. | Pending. Verify permission grant/denial for Screen Recording and Accessibility. Check capture, window selection and element selection capabilities separately. |
| Recording overlay | Pending. Start, cancel countdown, start again, capture test input and stop. Confirm the recording lands in the chosen strand. | Pending. Repeat with Input Monitoring granted and denied. |
| Macro prompts and tooltips | Pending. Run the live form and summary macro with the editor closed, then test choice, menu, tooltip expiry and pointer pass-through. | Pending. Repeat from the bundled daemon and test pop-up stacking and focus. |
| Scaling, keyboard and accessibility | Pending. On 125% and 150% outputs, verify picks and dialog hit targets. Exercise a dead key and IME composition. Invoke choices and Settings with Narrator. | Pending. Repeat with Retina and external displays, an alternate keyboard layout and VoiceOver. |

## Automated and packaging checks

The 132 passing GPUI Rust tests cover picker coordinate conversion,
selection, recording states, prompt replies and icon data. These checks run
without a native desktop.
The clean Linux debug build used the pinned Lucide data without staged Qt
QML. The standalone packaging script staged the GPUI executable, daemon,
desktop entry and relative launcher symlink in a disposable directory.
