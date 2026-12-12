# Blockwork GPUI preview: known differences

The GPUI preview is an experimental second frontend for Blockwork. It runs
beside the regular app, uses the same daemon, macros and settings, and never
replaces it. If something here gets in your way, use the regular app.

Report anything that is not on this list.

## What works the same

- Editing, running, recording and debugging macros, the activity panel and
  Settings.
- The macro library, block library, Community page, window designer,
  inspector, welcome page and detector trainer.
- Screen, window and element pickers and the recording overlay, on one or
  more screens.
- Text entry with any keyboard layout, including dead keys (for example
  `^` then `e` on a French keyboard).
- Scaled screens (125%, 150%) and screens with different scales side by
  side: text stays sharp and pickers land where you point.

## Differences you may notice

- **Some menu items are missing.** The macro menu has no "Detector trainer..."
  or "Export as runnable..." yet. Use the regular app for those.
- **No tooltips** on the header's icon buttons. Screen readers still read
  their names.
- **Text looks slightly different** on Linux. Both apps use Atkinson
  Hyperlegible Next, but they draw it with different text engines, so a
  letter can sit a pixel off.
- **Window frame on Windows and macOS** is the system's own title bar, not
  Blockwork's custom one. Only Linux has the custom frame.
- **Prompts from running macros** (asks, forms, menus, tooltips) still open
  in the regular app unless you set `BLOCKWORK_PROMPT_UI=gpui` before the
  daemon starts.
- **The tray's Open item** opens whichever frontend started the daemon. Quit
  Blockwork from the tray first if you want the tray to open the preview.

## Accessibility

Screen readers (Orca, Narrator, VoiceOver) can find and press the main
controls: the header buttons, the window buttons, and every switch, combo
box, slider and text field in Settings and in dialogs. Known gaps:

- Focus moving between controls is not announced.
- A greyed-out button is read as if you could press it.
- Headings and plain text on pages are not read.
- Blocks on the canvas are not exposed at all.
- Some button names are English only.

## Platforms

- **Linux** (KDE Plasma Wayland) is where the preview is tested. GNOME and
  X11 should work but get less testing.
- **Windows and macOS** are not tested yet, so expect rough edges there,
  above all in the pickers, overlays and prompts.

## If it crashes

Like the regular app, the preview writes its errors and any crash message to
standard error. Start it from a terminal (`blockwork-gpui`) and include the
last lines it printed when you report the problem.
