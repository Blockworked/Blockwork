#!/usr/bin/env python3
"""Sends daemon commands as a short-lived UI, so both apps open on the same
page. Usage: drive.py <command>[=<json args>]... (XDG_RUNTIME_DIR set)."""
import json
import os
import socket
import sys
import time

path = os.path.join(os.environ["XDG_RUNTIME_DIR"], "blockwork", "daemon-dev.sock")
sock = socket.socket(socket.AF_UNIX)
for _ in range(100):
    try:
        sock.connect(path)
        break
    except OSError:
        time.sleep(0.1)
else:
    sys.exit(f"no daemon at {path}: start blockwork-daemon --background first")
lines = sock.makefile("r", encoding="utf-8")


def send(message):
    sock.sendall((json.dumps(message) + "\n").encode())


def wait(kind, ident=None):
    for line in lines:
        message = json.loads(line)
        if message.get("type") == kind and (ident is None or message.get("id") == ident):
            return message
    sys.exit("the daemon closed the connection")


send({"type": "hello"})
if not wait("hello").get("accepted"):
    sys.exit("another UI is connected")
for n, spec in enumerate(sys.argv[1:], 1):
    command, _, args = spec.partition("=")
    send({"type": "call", "id": n, "cmd": command, "args": json.loads(args or "{}")})
    reply = wait("reply", n)
    if reply.get("error"):
        sys.exit(f"{command}: {reply['error']}")
sock.close()
