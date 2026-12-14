# Blockwork GPUI preview: known differences

The GPUI preview is an experimental second frontend for Blockwork. It shares
the Qt frontend's daemon, macros and settings. Qt is the default. In a
dual-interface install, use Settings > General > Interface to switch.

Report anything that is not on this list.

## What works the same

- Editing, running, recording and debugging macros, the activity panel and
  Settings.
- The macro library, block library, Community page, window designer,
  inspector, welcome page and detector trainer.

## Differences you may notice

- **Text looks slightly different** on Linux. Both apps use Atkinson
  Hyperlegible Next, but they draw it with different text engines, so a
  letter can sit a pixel off.
- **Window frame on Windows and macOS** is the system's own title bar, not
  Blockwork's custom one. Only Linux has the custom frame.
- **Macro prompts and the tray** use the saved interface. A developer can
  override prompt selection with `BLOCKWORK_PROMPT_UI` when starting the
  daemon.
- **Element picking** depends on the target app exposing a usable
  accessibility tree. If clicking a control opens the search list, try
  finding the control there.
- **French dead keys** can lose the accent in a text prompt. On KDE Wayland,
  the French circumflex followed by `e` produced `e` in the preview and
  `ê` in Qt.

## Where the preview looks different on purpose

These follow the Blockworked design language and are kept:

- Tooltips are drawn from the app's own colors, and every icon button
  waits the same half second before showing one.
- Menu dividers are a little stronger, so they still show on the menu's
  raised background.
- Deleting a macro, a detector project or the training files uses a red
  Delete or Remove button.
- The detector trainer's progress bar sweeps while it can't tell how far
  along training is, and installing the KWin plugin shows a bar too.
- The language list separates its rows with hairlines instead of stripes,
  and outlines itself in blue while it has the keyboard. It names English
  and Spanish plainly ("English", "Español") where the regular app says
  "American English" and "Español de España", so those rows sort
  differently. A macro form's
  progress bar eases to a new value.
- The time and date picker floats with a soft shadow.
- The USB device picker is wide enough for its device list, and the
  detection model picker shows a failed download or import under its list
  instead of in a second box.
- Code and paths use the system's monospace font from the design
  language's list (SF Mono, Cascadia Code, JetBrains Mono, Menlo, Consolas).

## Accessibility

On Linux, AccessKit exposes the main controls, canvas blocks, value slots
and some headings through AT-SPI. Coverage varies by page and control.
Some button names are English only. Narrator and VoiceOver still need
native testing.

On the canvas, Enter edits the current block's first value slot. Space
lifts the current block, the arrow keys choose a drop target, Enter drops
it and Escape cancels. The canvas announces the move through a live region.

## Platforms

- **Linux** checks use private KDE Wayland and Xwayland sessions. GNOME
  Wayland and a standalone Xorg session still need testing.
- **Windows and macOS** still need native tests for pickers, overlays,
  prompts, display scaling and accessibility.

## If it crashes

Like the regular app, the preview writes its errors and any crash message to
standard error. Start it from a terminal (`blockwork-gpui`) and include the
last lines it printed when you report the problem.
