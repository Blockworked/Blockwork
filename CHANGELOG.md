# Changelog

All notable changes to Blockwork are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Tag releases (`0.x.y`, see `.github/workflows/release.yml`) publish the matching
section below as the GitHub release notes, followed by the downloads table.

## [Unreleased]

### Added
- Blockwork ships with both the Qt and GPUI interfaces. Qt opens by default. Switch interfaces in Settings > General without interrupting background macros.
- Choose Stable or Nightly in Settings > General. Installers and app bundles that support in-app updates check the selected channel. Other packages link to that channel's download page.
- Detector trainer (Macro actions > Detector trainer): capture examples from one window with a shortcut, review them in a queue that moves on after each approval, with number keys for labels and Enter or X to approve or discard, export a YOLO dataset, and replay a model on the held-out test split. Local training explains model sizes and epochs, then tests the finished model and installs it for Observe window ([docs](docs/detector-trainer.md)). Pick a window region to keep small objects larger during training and replay.
- Observe window can run your own ONNX models that answer questions about the picture, such as a position, a heading, which screen is showing, or yes or no. Each answer has a name, says how sure the model is, and reads "notSure" instead of a value when it isn't certain enough ([docs](docs/model-answers.md)).
- Community macros and models: browse the Community site's macros from the macro list and import an exact version through the import review, or install a detection model from the model picker. Downloads are checked against their published size and SHA-256, and a model must load and match its listed labels before it's installed.
- Choosing the Canary version channel also switches the Community site to its in-development copy at community.canary.blockworked.com, with its own sign-in.
- Detection reporters can return one structured observation or a list of observations with labels, confidence scores, and screen bounds.
- Custom blocks can have dropdown choices and buttons opening their own settings screens, including inputs shown only on those screens.
- Built-in block menus and pickers use the same shared UI framework.
- Macro form windows support nested layouts, scrolling, live variable bindings, tables, and named window controls.
- Window parts take size hints (fill, fixed pixels, percentages, weights), fill the spare height, and can sit in split panes. Displays come in heading, subheading, body, caption, divider and icon styles with tone colors and icons. Buttons have variants (default, primary, quiet, danger) and icons, lists accept subtitles and icons, and tables can be sorted and selected.
- Saved macro format 7 includes form windows and custom block menus. Macros from earlier versions still load.
- When system starts header: runs once per login when Start at system startup is on ([docs](docs/system-startup.md)).
- Touch gesture and touch paths blocks, with a multi-finger path editor; Linux (experimental) and Windows ([docs](docs/touch.md)).
- Physical controller triggers and reporters, and on Linux a virtual controller for playback ([docs](docs/controllers.md)).
- Controller button and trigger pulses support Run within and can require the observed window to stay focused.
- The whole virtual controller works at once inside Run within: hold buttons, triggers and sticks while steering, tap on top of them, and let an urgent pulse take a stick or button for a moment and hand it back. Steering can move just one stick ([docs](docs/controllers.md)).
- Observe window can look more than 10 times a second: add "looks per second" to the block. The next picture is taken and searched while your blocks use the last result, always from the newest picture, and each result says how old its picture is and how long each step took ([docs](docs/controllers.md#look-more-often)).
- Native UI automation on Linux and Windows: read and control other apps' buttons, fields and sliders by selector. Pick an element by pointing at it on screen, or search a list ([docs](docs/native-ui.md)).
- Window title inputs in blocks and reporters can be filled by pointing at a window on screen and clicking it.
- Recording can include touchscreen gestures and a controller, and opens a review before the blocks are added ([docs](docs/recording.md)).
- In window block: runs its blocks aimed at one window, in the background on Windows, macOS, and KDE Plasma with the new Blockwork KWin plugin (your keyboard, mouse and focus stay yours), or by bringing it to front anywhere else ([docs](docs/background-input.md)).
- The KWin plugin installs from Blockwork itself, for your user only and without a password: Settings > Access > Background input (or an In window block that needs it) downloads the build for your KWin, or builds it on your computer when there isn't one, and offers an update after Plasma updates.
- Input diagnostics in Settings > Input, to copy into a bug report.
- Blocks that name an app (window blocks matching by app, In window, Wait for app, When app, and the app running and process ID reporters) choose it from the installed apps, like Open app. The picker can still use typed text that matches part of a name.
- When window trigger can match by window or app, app, exact title or regex, like the other window blocks. Existing triggers keep matching title or app.
- Starter templates: Controller to keyboard, Touch swipe and Startup notice.
- Key and mouse button triggers can block the input from reaching other apps ("and block it"). Key triggers can also fire on a double press or a long hold, ignore other keys held with them, and tell left and right modifiers apart (LeftControl, RightShift).
- Remap key block: turns one key or combo into another while Blockwork runs, with optional blocks to run on each press. A held remapped key repeats at the system's key repeat rate. The Copilot key can be remapped or blocked too, without opening the start menu.
- Only when: key, mouse button and typed text triggers can carry their own condition, so they fire (and block) only while it is true.
- Key held reporter and Wait for key block.
- Typed text triggers can match in any case and only at the start of a word or as a whole word; the key that ends the word is kept. On Linux and Windows they read your keyboard layout instead of assuming US.
- For each loops over a list's items, a dict's keys, the parts of a split text, or the files in a folder.
- Dicts: named collections of values looked up by key, with an editor on the canvas, blocks to set, delete and clear keys or fill a dict from JSON, and reporters to read them.
- File blocks: copy or move, delete and make folder, a file's size or time changed, and Ask for a file or folder with the system's file picker.
- App and process blocks: wait for an app to open or close, the process ID of an app, end a process by ID, and the exit code of a command.
- Sound blocks: set the volume, mute or unmute, play a sound file, and volume and muted reporters.
- Computer info reporter (user name, computer name, system and version, home folder, display scale), an environment variable reporter, and a block to lock the screen, sleep, log out, restart or shut down.
- Find color: the first spot on screen (or in a region) with a color, within a tolerance.
- Clipboard blocks: wait until the clipboard changes, and save the whole clipboard (text, image or files) to put it back later.
- Read typing: puts what you type in a variable until an end key, a number of characters or a time limit.
- In the editor's Inspector, click Pick and choose a point on screen. The window, app, process, coordinates, pixel color and native UI element stay ready to copy until you pick again.
- When tray item is clicked: adds an item to the Blockwork icon's tray menu that runs the blocks below it.
- `blockwork run <file>` runs a macro or bundle file through the background service without opening the editor or adding it to your library.
- Export as runnable (in the editor's menu): a folder with the macro and a launcher that runs it without the editor. On Windows, macOS and AppImage it carries its own copy of Blockwork, so it runs on computers without Blockwork installed.
- Show window: build your own window from text boxes, checkboxes, drop-downs, buttons and text. Its controls read and write variables, and each button runs the blocks inside it when clicked. Window parts have a square tab and a violet tint, and only fit inside a show window block, so other blocks can't end up in a window by mistake.
- With keyboard and mouse blocked: runs its blocks while your own keyboard and mouse can't reach any app; the emergency stop hotkey still works.
- Window blocks: keep a window on top, hide and show it, set its transparency or title, and move it to another monitor. Windows can be matched by exact title or a regex too, and reporters list open windows and give a window's process ID.
- Use coordinates block: mouse, pixel, region and image positions after it count from a window's corner instead of the screen's.
- Show tooltip: a small note near the mouse or in a screen corner for a set time. Show menu: a list at the mouse to pick from.
- Window blocks work on GNOME on Wayland through a small Shell extension (install it in Settings > Access) and on COSMIC, which allows focusing, minimizing, maximizing and closing ([docs](docs/linux-windows.md)).

### Changed
- Settings are split into more tabs: controllers and input diagnostics are under Input, background input, native UI and the agent switches under Access, and the local servers, browser extension and secrets stay under Integrations.
- The "key held?" reporter records its key or combo with a click, like the Key block, instead of a text field.

### Fixed
- On Linux outside Flatpak, stopping a macro also interrupts the sound it is waiting for. Sounds started without waiting can still finish.
- On KDE Wayland, the background input plugin now lets Zed and other GPUI apps receive keyboard and mouse input, copy and paste, move by the title bar, and resize from window edges. Update the plugin in Settings > Access, then log out and back in.
- F13-F24 work everywhere keys are picked up: on Windows the global key hook now reports them by name instead of as unknown keys, so hotkeys, triggers and recordings can use them, and the Copilot key (Shift+Meta+F23) is taken properly - including when it is pressed into a key field while a capture is running.
- Observe window waits for a detector that is running late, up to its time limit, instead of failing over and over in a fast loop.
- Macro imports grant permissions only when you select them in the import review.
- Toolbar buttons such as Hide sidebar work again with Qt 6.12.
- Mouse button blocks set to Click register reliably: the button is held for 10 ms instead of being released in the same instant, which Linux dropped and games missed.
- Dragging an operator right after typing into one of its fields no longer puts the old value back.
- The green outline around a running block shows at full thickness on its bottom edge instead of being half hidden by the block below.

## [0.6.5] - 2026-11-25

### Fixed
- Fixed a startup crash on Wayland in the Linux AppImage and bundled .deb by including Qt's Wayland EGL plugin.

## [0.6.4] - 2026-11-24

### Fixed
- The Flatpak version history and screenshots now correctly display the latest version.

## [0.6.3] - 2026-11-24

### Added
- Report a community pack, or someone else's comment on it, from its page in the Block library.

### Changed
- The Text block spaces keystrokes 0.5 ms apart on Windows and macOS too, as it already did on Linux, so fast typing doesn't drop or merge characters.

### Fixed
- Date and time format patterns such as `MMM d` are no longer translated, so dates in the run log show the right format in every language.

## [0.6.2] - 2026-11-14

### Added
- Optional typing speed on the Text block: wait per character, or give the whole text a total time divided evenly across it. Without it, typing runs at the normal input speed (Linux keeps a small 0.5 ms built-in gap).
- Search blocks also finds blocks by the words on them (labels and dropdown choices, such as "is pressed"), in any word order, and still finds something when a word has a typo.

### Fixed
- Windows: two-finger touchpad scrolling and pinch zoom on the canvas and palette follow the fingers like on Linux, instead of gliding behind each small step.
- Blocks stay under the pointer while branches resize; bracket shapes update in the same frame as a drop.
- Blocks keep their blue outline when a drag ends.
- Drag previews line up when moving blocks between branches of a bracket block.
- Details opens for custom blocks inside fields, including If conditions.
- A trigger that fires again while its macro is still running (a hotkey toggle around a forever loop) now sees the variables the running strands set, so a second press can switch the toggle off.
- The portable Windows zip unzips to one Blockwork folder that runs on a clean install.
- The Windows updater downloads the installer for the PC's own architecture, so Windows on Arm updates to the arm64 build.
- Number fields (such as the typing speed's milliseconds or the numbers in Add and Divide) no longer show the bigger text box button, since they can't hold more than one line.

## [0.6.1] - 2026-11-09

### Fixed
- The Minimize button now shows the correct icon.

## [0.6.0] - 2026-11-09

### Added
- "Run strand" in a strand's right-click menu (on its top block): runs just that strand from the top, without waiting for its event.
- "Set value" in a sidebar variable's right-click menu: sets what the variable holds, and what the next run starts with.
- Text with several lines:
  - Any text box opens a bigger editor from its expand button or Shift+Enter, and text that already has line breaks shows its first line and how many more there are.
  - The HTTP request (body and headers), JavaScript, write file and notify blocks get a text box of their own under the block that shows every line.
  - Custom blocks can give an input the same box ("Inputs" in the Make a Block editor).
- Launch options for the Open app block: a gear on the block opens a panel
  for arguments (like `--incognito`), a working folder, and environment variables.
- File blocks:
  - Write or append to a file, read a file, check a file exists, list a folder.
  - "When file changes" trigger.
- Web blocks:
  - Send GET/POST/PUT/PATCH/DELETE requests into a variable, or fetch a URL.
  - Read values out of JSON.
  - Webhook trigger: an opt-in local server (Settings > Integrations) that starts macros on a web request with a token, passing the request body.
    - Its token stays hidden as dots in Settings, so it's safe on a shared screen: copy it (or a ready-made curl example) without showing it, or show it briefly.
- Shell reporters: a command's output and whether it succeeded.
- Browser blocks, through the new Blockwork browser extension (Chrome, Edge, Firefox):
  - Open a page, click an element, type into an element, wait for an element, and run JavaScript into a variable.
  - Reporters for page address and title, an element's text, whether it exists and how many match.
  - Elements are named by selectors, including `focused`, `text=` and `near=`, so a macro can pick the button beside the box you're typing in when a page has several alike.
  - Opt-in local bridge in Settings > Integrations, paired with a key; macros need the new "browser" permission.
  - The Browser category stays out of the palette until a browser has connected once (then it stays for good), or while the open macro already has Browser blocks.
- Notify block for desktop notifications.
- Dialog blocks: ask for text, ask yes or no, choose from a list, show a message.
  - They work with the editor closed.
  - Cancelling stops the run unless a try block catches it.
- Windows:
  - Active window title/app reporters and a "when window is focused/unfocused" trigger (Windows, macOS, X11, Hyprland, Sway, KDE with kdotool).
  - Focus, minimize, maximize, restore, close, move or resize a window, matched by title or app (picked from a dropdown), plus a "window exists?" reporter.
- Window detection blocks:
  - Detect objects in a window with a local detector service, and wait for a detection.
  - Aim one step toward a point, or at a tracked detection.
  - "Window x/y/width/height/center" and "detection of" reporters.
  - Detectors must run on this computer. Models can run on the GPU through Metal on macOS.
- Screen blocks, in a new Screen palette category:
  - Color at a point, average color of a region, colors match.
  - Text on screen (OCR): Windows/macOS built-ins, or Tesseract on Linux.
  - Mouse position, screen size, monitor count, monitor position/size.
- Image blocks:
  - Find an image on screen, click on it, and wait for it to appear or disappear, with a tolerance.
  - Capture the image from the screen or load a PNG.
- Screen captures (image blocks and the region and point pickers on screen reporters) use a see-through overlay on every monitor. On Wayland they go through the desktop portal (KDE and GNOME may ask for permission once) or `grim` on wlroots desktops.
- "Wait until" block that pauses until a condition is true, with a time limit.
- Error handling:
  - Try/on error, throw error, error message.
  - A stop block that ends the whole macro, just its own strand, or the macro's other strands, including ones its other triggers started.
  - Retry block: runs its body again after a failure, up to N attempts.
  - Per-macro time limit and loop limit.
- Emergency stop hotkey (Ctrl+Alt+Shift+Esc) that stops every run and pauses triggers until resumed.
- Run feedback:
  - The block each running strand is on is outlined live on the canvas.
  - Blocks that failed in the last run get a red marker; click a logged error to jump to its block.
  - Activity strip under the canvas shows the latest run event; click it to open the run log.
  - Tray menu "Recent activity" lists the latest runs, triggers and errors.
  - A fired trigger is logged by name, like `Trigger fired: when key "F8" is pressed`, so the activity strip, run log and tray say which one ran. One-letter keys are named in capitals, as the key block shows them, so a key's press and release read alike.
- Debugger:
  - Right-click a block to toggle a breakpoint.
  - Pause, resume, step one block at a time (F8/F10) or stop from the bar above the canvas, which shows the paused strand's variables and lists.
- Macros calling macros:
  - Run macro (and continue, or wait for it to finish), stop macro by name, "macro is running?" reporter.
  - Signals: "send signal (and wait)" starts this macro's "when I receive" strands, sharing the run's variables.
  - "With lock" block: only one strand, across every macro, runs inside a lock of the same name at a time.
- Global variables:
  - Set/change global blocks and a "global" reporter, shared by every macro and kept across restarts.
  - Listed in Settings, where they can be deleted.
  - Create variables, global variables and lists directly from their block dropdowns, then select the new name automatically.
- Secrets:
  - Named passwords and API keys in Settings > Integrations, kept in the system keyring (Secret Service, Credential Manager, Keychain) and read with the "secret" block.
  - Values are masked in the run log, previews and saved or exported macro files.
  - The import review warns about macros that read them.
- Text and data blocks:
  - Contains / starts with / ends with / matches regex.
  - Replace, regex replace and find; split into a list or take one part; letters from/to; trim.
  - Number formatting, and timestamps with date formatting, parsing and parts.
- Text expansion:
  - A "when I type" trigger that fires on an abbreviation like `;addr` typed anywhere, optionally erasing it.
  - A paste block that pastes through the clipboard and puts the old clipboard back.
  - The Text snippet template uses them.
- More triggers and reporters:
  - App starts or exits, after N minutes idle, screen locks or unlocks.
  - Network connects or disconnects, USB device plugged in or unplugged.
  - Mouse button pressed or released (optionally with modifier keys).
  - Reporters: "app is running?", "seconds idle", "screen is locked?", "online?", "USB device plugged in?".
- Schedules:
  - "On schedule" trigger with cron expressions (`*/15 9-17 * * mon-fri`, `@hourly`); a broken expression is reported in the run log.
  - "Once at" trigger for a single date and time.
  - Per-macro "catch up on missed schedules" setting that runs schedules missed while Blockwork was closed or the computer slept.
- Per-macro conditions in Macro settings: triggers and hotkeys only start the macro while a given window is focused, on AC or battery power, between two times, or on chosen weekdays.
- Macro library:
  - The macro picker is now a searchable list with folders.
  - Open, duplicate, move to a folder, export or delete a macro from it.
  - Import and export use the system file dialog.
- Importing and sharing macros:
  - The import review shows what a macro can do (commands, web, files, input, clipboard, windows, triggers) before it's added.
  - Bundles: export a library folder or a macro (with the macros it runs) as a `.blockwork` file and import it with the same review.
  - Permissions: imported macros ask before running commands, going online, writing files, reading secrets or reading the screen, with "allow this time" and "always allow".
  - Choose what to allow in the import review or in Macro settings > Permissions; grants are kept outside the macro file.
- Block library:
  - My Blocks > Browse lists shared block packs from library indexes set in Settings > Editor; the built-in one is https://community.blockworked.com.
  - Packs are checked against the SHA-256 their index pins, reviewed before they're added, and replace their older versions in place.
  - Packs published by the Blockworked team show a blue verified badge next to their publisher in Browse library. Only the built-in library can mark packs this way.
  - Right-click a custom block to share it, and the blocks it uses, as a `.blockpack` file.
  - After saving a pack, "Send to the community library" uploads it for review.
  - Browse draws each pack's blocks as real blocks, with search, a permissions filter, sorting (name, recently updated, newest, most discussed), Official only and Hide installed.
  - Each pack has its own page: an overview of every block with its description and ID, a Source tab with the blocks' bodies on a read-only canvas and the pack file, earlier versions, and comments.
  - Sign in from the app with your browser to post and delete comments.
  - My packs lists the packs you've shared with their review status and earlier uploads. Publish update picks the pack's blocks from the open macro and bumps the version; Share a new pack sends a macro's blocks for review without leaving the app.
- Custom blocks:
  - Set default values for inputs, including boolean inputs.
  - Add optional components that callers can turn on with the block's "+" menu and remove with "x". Each component has a boolean enabled input and can contain labels and parameters.
  - Create and edit custom reporters with body slots, and drag their parameters into the canvas.
- Community pack variables:
  - Private variables keep each pack's state separate from the macro and from other packs, even when names match.
  - Pack authors can expose variables as output reporters or editable settings. Installed packs have a Settings panel with an inspector for values from the last completed run.
  - Pack updates preserve saved values and existing output reporters. Installation and setting changes can be undone.
- Translatable UI:
  - Every editor and dialog string goes through Qt's translation system, with a language setting in Settings > General.
  - Ships with English and pirate-speak English; every built-in language shows up in the setting by itself.
  - Translation happens on Weblate.
  - A searchable language dialog shows translation completeness and lets you review a choice before applying it.
- Command line: `blockwork list`, `blockwork run <name> [--wait]` and `blockwork stop <name>` drive macros through the daemon without a window.
- Starter templates (auto clicker, text snippet, break reminder, website watcher) in the welcome screen and the macro menu's "New from template".
- UI animations: menus and drop-downs fade and grow open, dialogs ease in over a fading backdrop, and buttons, switches, check boxes and list rows ease between hover and pressed states. Panels like the sidebar and run log slide open and shut, and pages and Settings tabs fade in.
- Smooth scrolling: a mouse wheel notch glides to its spot instead of jumping, in the editor canvas, the block palette, Settings and the other scrolling lists. Jumping to a block from the run log glides there too. Spinning the wheel keeps the view moving at an even pace instead of stopping at every notch.
- Settings > General > Animation speed, a slider from Instant to Slow. Instant turns every animation off.
- Pinch on a touchpad to zoom the canvas.
- Time and schedule pickers:
  - Click the time on a "when every day at" block to pick it from a popup (tap an hour and a minute, or nudge them), instead of typing it. The time slot also takes a variable or reporter that gives a time like 09:30.
  - "On schedule" reads in words ("weekdays at 09:00", "every 15 minutes") and opens a schedule picker: repeat every few minutes or hours, run at a time on chosen days, or once a month, with the next few runs shown. Cron text still works under Custom, and the slot still takes a reporter.
  - Click the date on a "once at" block to pick the day from a calendar, with the time beside it. It's still saved as 2026-12-24 18:00, and the slot still takes a reporter.
  - Settings > General > Time format: 12-hour (with AM/PM), 24-hour, or the system's default, for times in blocks and the pickers.
- Recording settings > Countdown: how long Record waits before it starts, from off to 10 seconds (3 by default).
- "Run command and wait" block: runs a shell command and waits for it to finish before moving on.
- Image blocks choose which match to use when the picture is on screen more than once: the best match, a match number (left to right, top to bottom; -1 is the last), the one nearest the mouse, or the one nearest a point. They can also search just a region of the screen, and "find image" can count the matches into a variable.
- Some blocks start short and have a "+" at the end that adds more options to them, each with an "x" to take it off again. The image blocks keep "which match", "search region" and "count matches" there.
- "Text on screen" and "average color" have a button that picks their x, y, width and height by dragging a region on screen, and "color at" one that picks its x and y with a click.
- macOS builds for Intel Macs, alongside Apple Silicon.
- Hotkeys and the stop-recording key can use F13-F24.
- New macro asks for a title first and can set the macro's speed, limits, triggers, conditions and permissions before it's created (Advanced settings).

### Changed
- Blockwork has its own typeface, Atkinson Hyperlegible Next, built into the
  app. Block sidebar sections, My blocks, Community blocks and units like "ms"
  are written in sentence case instead of small capitals, and text inside
  blocks is a little larger.
- The block sidebar is grouped into titled sections (Keyboard, Mouse, Loops,
  Clipboard, Windows and so on), in the same order in All and in each category.
  Your variables now sit right under Make a Variable, above set and change
  variable, and global variables get their own Make a Global button. Set
  clipboard moved to System beside the clipboard reporters, mouse position to
  Input and current time to Operators.
- Big macros open faster: the editor builds the blocks you can see first and the rest in the background, and blocks far off screen aren't drawn.
- Very long strands stay responsive: picking up part of one, dragging it, attaching or detaching it and every background update are many times faster (on a 1,356-block macro a detach went from about 24 s to 1.4 s, and picking up mid-strand from 10 s to under a second). The editor no longer receives every macro in the library with each update.
- The editor reacts to the background service as soon as it answers instead of checking on a timer, and uses no CPU while idle. Edits no longer wait for the macro file to be written, and app icons in the app picker load in the background on Windows.
- "Run command" starts its command and moves straight on down the strand instead of waiting for it to finish. Run command blocks in saved macros and block packs become "run command and wait" blocks when loaded, so they keep waiting (the original file is kept as a backup).
- Macro files now carry a format version and are upgraded step by step when
  loaded. Blocks a version can't run become notes on the canvas instead of
  making the whole macro fail to load, and an upgraded file's original is
  kept next to it as `.v0.bak`.
- Macros saved by a newer Blockwork are reported in the run log instead of
  being skipped silently.
- Blocks that fail at run time are reported in the run log instead of only
  the console.
- Click-to-preview won't run shell or web blocks.
- While recording, the canvas shows a card with a live timer, what's being recorded, where the blocks will go, the stop shortcut and a Stop button, instead of a bare "Recording..." message. The countdown shows on the canvas too, which stays locked during it.
- Block text no longer ends labels with a colon, so blocks read as plain sentences ("Run command [cmd]" instead of "Run command: [cmd]").
- Settings use grouped panels that reflow on narrower windows, with more room for shortcuts.
- Settings drop the description lines under Appearance, Start at system startup, Language, Time format, Block library, Start automatically and Secrets.
- The welcome screen groups preferences and starter templates into panels that reflow on narrower windows. Cron syntax help opens from an info button beside the custom schedule field.
- Clearing all blocks uses a Cancel/Delete confirmation popup and can be undone.
- macOS 13 or newer is required (Qt 6.10).
- On macOS, "close app" closes only the chosen copy of the app. It asks the app to quit and force-closes it after three seconds, so a save prompt can't keep it open, matching Windows and Linux.
- On macOS, horizontal scrolling goes the same way as on Windows and Linux (positive is right). Horizontal scrolls recorded on a Mac with an earlier build replay mirrored.
- A key that can't be pressed shows as an error on its block (and can be caught by a try block) instead of being skipped silently. On macOS, F21-F24 and Select can't be pressed.
- The legacy `LMenu` key name means left Alt everywhere; Windows and Linux used to press the Windows/Meta key for it.
- On macOS, PrintScreen, ScrollLock and Pause are pressed and matched as F13, F14 and F15, which is how Macs see those keys on a PC keyboard.

### Fixed
- Macros run by a game mod or the Linux input bridge now save their list
  changes when they finish, the same as runs started in the app.
- On Linux, evdev waits for held keys and mouse buttons to be released before
  grabbing an input device, preventing stuck input when Blockwork starts.
- A mouse wheel no longer scrolls far too fast; each notch now moves the normal system step. Touchpad scrolling is unchanged.
- Dragging inside a text field on the canvas selects text instead of also panning the canvas.
- Dragging a variable or other value out of a field shrinks the field back to its empty size straight away, instead of keeping a blank gap until the drop.
- Ctrl+scroll zooms the canvas around the mouse pointer instead of pushing the view right and down, and mouse wheel zoom, the zoom buttons and reset now ease in (follows the animation speed setting).
- The "when every day at" block saves its day, weekday, month and time again.
- Dragging the canvas with the mouse stops where you let go instead of gliding on, and two-finger touchpad panning is smoothed slightly.
- Every event block label now uses the same bold caption style; newer event blocks (when run, when file changes, when idle and others) were drawn in plain text while the older ones were bold.
- Clicking Record during the countdown cancels the recording instead of starting the countdown over, and the Record button's label no longer gets cut off or overlaps its neighbours.
- Dropping blocks above a stack keeps the existing stack in place, with matching connectors and smoother branch previews.
- Dragging a block over the sidebar keeps the canvas still, and dropping it there deletes it. Dragging a key input from the palette no longer pans the sidebar.
- Custom block headers appear inside the visible canvas when created, and dragging blocks and parameters keeps their position and color until the edit lands.
- List and dictionary editors stay fixed while the canvas pans or zooms, keep header drags through state updates, and preserve the current edit when adding an item.
- Comment editing scrolls correctly, attached comments keep their connector lines, and comments drag from their header. Text context menus follow the app theme.
- Windows x64 builds use the full Qt package required to bundle the app.
- Releasing one Shift (or Control/Alt) while the other is still held no longer drops the modifier for hotkeys.
- macOS:
  - Holding a hotkey runs its action once instead of once per key repeat, and the hotkey's key-up no longer reaches the focused app.
  - Recording keeps both scroll axes, extra mouse buttons, the real cursor position and hardware timestamps, and keeps right-side modifiers apart from left.
  - Typing and key presses keep non-US text, emoji and modifier order, and media keys work.
  - The app picker lists system apps and apps in category folders like Utilities, with their icons.
  - Reopening the app shows the editor after it was closed to the tray.
  - Updates install correctly when the app is on a different drive from the download, and the app restarts after the old one has exited.
- Settings switches show a focus ring when reached with Tab.
- Release publishing waits for required builds and downloads to succeed, and lists only available packages. Creating a Microsoft Store test flight reports missing tester-group IDs before submitting it.

## [0.5.4] - 2026-09-20

### Added
- Flatpak packaging for Flathub.
- Open App and Close App work in the Flatpak.

### Changed
- Split into a background daemon and the editor window; closing the window
  frees its memory.
- The linux backend now uses libei for absolute mouse positions.

### Fixed
- Freeze when closing to tray on Wayland.
- Missing maximize button on KDE.
- Crash when closing the window on Wayland.
- White flash when opening and closing the window.

## [0.5.3] - 2026-09-14

### Changed
- Project transferred to the Blockworked GitHub organization.
- App ID changed to com.blockworked.Blockwork

## [0.5.2] - 2026-09-14

### Added
- macOS self-updater: downloads the latest release's `.app.zip`, swaps the new
  `Blockwork.app` over the running bundle via the system `ditto`, and re-opens it.

## [0.5.1] - 2026-09-13

### Added
- Custom block coloring.

### Changed
- Custom block rework and QoL fixes.
- Show the correct operator type in the sidebar.
- Bump Tauri and blockstitch, adapt to blockstitch's new `Call` shape.
- Dependency updates and regenerated Flatpak sources.

## [0.5.0] - 2026-09-04

### Added
- Renamed to Blockwork with a new logo and icons.
- Migrated the block editor to blockstitch (style, pan/zoom, drag handling).
- Loops, booleans, and If / If-Else blocks.
- Reworked comments and Block Details pane.
- Time/date blocks, app open/quit blocks, battery event and operator.
- System tray with quit-from-UI support.
- Mouse movement recording.
- Wayland support for Linux packaging.

### Fixed
- AppImage packaging fix.
- Flatpak Wayland fixes and source regeneration.
- Warning when OpenRazer is present.
- `If` / `IfElse` sidebar entries, boolean layout, selection, outline, and block style fixes.

### Changed
- blockstitch dependency bumps.

## [0.4.0] - 2026-07-30

### Added
- Introduced the Scratch-like block editor experience, replacing the libcosmic list view.
- Variables with live value preview.
- Operators: text block, Join, Random, newline/tab constants, and more operators.
- Reworked sidebar and custom blocks.
- Windows arm64 build and Windows installer artifacts in CI.

### Changed
- Removed the libcosmic list-view UI; desktop app is Tauri + CEF.
- General visual rework and codebase refactor.

### Fixed
- Hotkeys breaking after Alt+Tab.
- Flatpak, Windows build, and macOS bundle fixes.

## [0.3.1] - 2026-07-07

### Added
- New config directory layout; first AppImage and Flatpak packaging attempts.

### Fixed
- Flatpak build fixes.

## [0.3.0] - 2026-06-20

### Added
- Windows installer (Inno Setup) and self-updater.
- Global hotkeys on Windows and Linux; record-hotkey and record-input support.
- Local TCP control server with server settings page.
- Floating-point `Wait`, randomized `Wait` variance, and wait-at-start-of-recording.
- Force-quit a running macro.
- Native input backends: evdev on Linux, Windows API on Windows.

### Changed
- More precise playback timing (`spin_sleep`).
- Windows input emulation via enigo; libcosmic updates.
- Releases trigger on any pushed tag.

### Fixed
- Server stop, icon handling, and Windows packaging fixes.
- Key handling: ignore the app's own keypresses, support invalid text and modifiers.
- evdev touchpad fix.

## [0.2.1] - 2026-06-05

### Added
- "Run script" repurposed into run-any-command.
- Warning when the user is not in the `input` group (Linux).

### Changed
- libcosmic bump.

## [0.2.0] - 2026-05-20

### Added
- Record Input, custom hotkey settings menu.
- Undo/redo and comments.
- Autoscroll; relative mouse moves.

### Fixed
- Performance fix for large macros.

## [0.1.0] - 2026-05-15

Initial release.

### Added
- libcosmic list-view macro editor: instruction sequences, per-macro files, full instruction editing GUI.
- Shell command support, `Wait` blocks, key scanning with modifier support.
- Global shortcuts (navigation, loop mode) on Linux; global keybinds on Windows.
- App icons, updater and confirm dialogs, Wayland support.

[0.6.5]: https://github.com/Blockworked/Blockwork/compare/0.6.4...0.6.5
[0.6.4]: https://github.com/Blockworked/Blockwork/compare/0.6.3...0.6.4
[0.6.3]: https://github.com/Blockworked/Blockwork/compare/0.6.2...0.6.3
[0.6.2]: https://github.com/Blockworked/Blockwork/compare/0.6.1...0.6.2
[0.6.1]: https://github.com/Blockworked/Blockwork/compare/0.6.0...0.6.1
[0.6.0]: https://github.com/Blockworked/Blockwork/compare/0.5.4...0.6.0
[0.5.4]: https://github.com/Blockworked/Blockwork/compare/0.5.3...0.5.4
[0.5.3]: https://github.com/Blockworked/Blockwork/compare/0.5.2...0.5.3
[0.5.2]: https://github.com/Blockworked/Blockwork/compare/0.5.1...0.5.2
[0.5.1]: https://github.com/Blockworked/Blockwork/compare/0.5.0...0.5.1
[0.5.0]: https://github.com/Blockworked/Blockwork/compare/0.4.0...0.5.0
[0.4.0]: https://github.com/Blockworked/Blockwork/compare/0.3.1...0.4.0
[0.3.1]: https://github.com/Blockworked/Blockwork/compare/0.3.0...0.3.1
[0.3.0]: https://github.com/Blockworked/Blockwork/compare/0.2.1...0.3.0
[0.2.1]: https://github.com/Blockworked/Blockwork/compare/0.2.0...0.2.1
[0.2.0]: https://github.com/Blockworked/Blockwork/compare/0.1.0...0.2.0
[0.1.0]: https://github.com/Blockworked/Blockwork/releases/tag/0.1.0
