# Blockwork KWin plugin

Extra input seats for Blockwork's **In window** block, so macros can type and
click into one window on KDE Plasma (Wayland) without moving the user's
focus. See `docs/background-input.md` for what it does and how to build it.

KWin loads it from `<libdir>/qt6/plugins/kwin/plugins/` at startup; it is on
by default once installed. Check it with:

```bash
qdbus6 org.kde.KWin /Plugins org.kde.KWin.Plugins.LoadedPlugins | grep blockwork
```

## Input regression test

Run this against a KWin session with the rebuilt plugin loaded and a
primary seat named `seat0`. It creates a Wayland client without a window
and checks multi-seat binding, GPUI's device handoff, and retry behavior.
It sends no keyboard or pointer input.

```sh
cc blockwork-kwin/tests/seat-handoff.c -lwayland-client -o target/kwin-plugin/seat-handoff
target/kwin-plugin/seat-handoff
```

Also check a native Wayland GPUI app such as Zed with client-side
decorations. Drag an empty title-bar area, a side edge, then a corner
without Super. Check the window position and size after each release.
The device test alone cannot catch a stale seat in window requests.

In a disposable session, copy a marker from a native Wayland app into
Zed with Ctrl+V. Add a prefix, save, select all and copy with Ctrl+C.
Check the saved file and paste into the original app. Both should contain
the prefix and marker. Testing entirely inside Zed can miss a clipboard
bound to the wrong seat.
