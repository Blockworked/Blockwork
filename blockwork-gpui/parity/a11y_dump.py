#!/usr/bin/env python3
"""Prints an app's AT-SPI tree: role, name, states and value, one node a line.
Usage: a11y_dump.py <application name or substring> [button to press...]
Each named button is pressed through AT-SPI, then the tree is printed again."""
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

STATES = ("focused", "checked", "pressed", "selected", "sensitive", "focusable")


def line(node, depth):
    role = node.get_role_name()
    name = node.get_name() or ""
    states = node.get_state_set()
    shown = [s for s in STATES if states.contains(getattr(Atspi.StateType, s.upper()))]
    value = ""
    try:
        text = node.get_text_iface()
        if text is not None:
            value = Atspi.Text.get_text(text, 0, Atspi.Text.get_character_count(text))
    except Exception:
        pass
    try:
        v = node.get_value_iface()
        if v is not None:
            value = str(Atspi.Value.get_current_value(v))
    except Exception:
        pass
    extra = f" = {value!r}" if value else ""
    return f"{'  ' * depth}{role}: {name!r}{extra} [{' '.join(shown)}]"


def walk(node, depth=0, limit=12):
    print(line(node, depth))
    if depth >= limit:
        return
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            walk(child, depth + 1, limit)


def find(node, name, depth=0):
    if node.get_name() == name and node.get_role_name() in ("button", "push button"):
        return node
    if depth > 12:
        return None
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        hit = child and find(child, name, depth + 1)
        if hit:
            return hit
    return None


def press(app, name):
    node = find(app, name)
    if node is None:
        print(f"-- no button {name!r}")
        return
    action = node.get_action_iface()
    count = Atspi.Action.get_n_actions(action) if action else 0
    names = [Atspi.Action.get_action_name(action, i) for i in range(count)]
    print(f"-- pressing {name!r}, actions {names}")
    if count:
        Atspi.Action.do_action(action, 0)
    time.sleep(1.5)


def main():
    want = sys.argv[1]
    desktop = Atspi.get_desktop(0)
    # The adapter registers once the bus says accessibility is on.
    for _ in range(20):
        apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
        found = [a for a in apps if a is not None and want in (a.get_name() or "")]
        if found:
            for app in found:
                walk(app)
                for name in sys.argv[2:]:
                    press(app, name)
                    walk(app)
            return
        time.sleep(0.5)
    names = [a.get_name() for a in apps if a is not None]
    sys.exit(f"no app named like {want!r} on the bus; saw {names}")


if __name__ == "__main__":
    main()
