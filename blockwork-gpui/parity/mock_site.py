#!/usr/bin/env python3
"""A local stand-in for the Community site, so page captures don't depend on
the network: the block library index and packs from blockwork-model's
fixtures, pack pages, and the macro catalog. Usage: mock_site.py <port-file> [pack-stage]
(writes the port it listens on, then serves until killed)."""
import copy
import hashlib
import json
import struct
import sys
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

FIXTURES = Path(__file__).resolve().parents[2] / "blockwork-model/tests/fixtures/blocks"
DAY = 86400000
NOW = 1796000000000

index = json.loads((FIXTURES / "index.json").read_text())
text_pack = None
if len(sys.argv) > 2:
    from pack_lifecycle import release
    index, text_pack = release(sys.argv[2])
facts = {
    "mouse-helpers": {"capabilities": ["input"], "updated": NOW - 3 * DAY, "created": NOW - 90 * DAY, "comments": 2},
    "text-helpers": {"updated": NOW - 10 * DAY, "created": NOW - 60 * DAY},
    "timing": {"updated": NOW - 30 * DAY, "created": NOW - 120 * DAY, "comments": 1},
}
for pack in index["packs"]:
    pack.update(facts.get(pack["id"], {}))

PREVIEW = [[{"kind": "when_ran"}, {"kind": "wait", "milliseconds": 500}, {"kind": "log", "message": "Started"}]]
EXPORT_FORMAT = 7


def macro_bytes(slug, name, description, version):
    return json.dumps({
        "id": f"{slug}-{version}", "name": name, "description": description,
        "format_version": EXPORT_FORMAT,
        "strands": [{"id": "main", "x": 40, "y": 40, "instructions": [
            {"id": "start", "kind": "WhenRan"},
            {"id": "wait", "kind": {"Wait": {"kind": "Number", "value": 500}}},
            {"id": "log", "kind": {"Log": {"kind": "Text", "value": "Started"}}},
        ]}],
    }).encode()


def release(slug, name, description, version, publisher):
    contents = macro_bytes(slug, name, description, version)
    return {
        "kind": "macro", "slug": slug, "version": version,
        "sha256": hashlib.sha256(contents).hexdigest(),
        "byte_length": len(contents),
        "metadata": {"name": name, "description": description, "format_version": EXPORT_FORMAT, "triggers": ["manual"],
                     "preview": PREVIEW, "permissions": [], "dependencies": []},
        "publisher": {"name": publisher},
    }


MACROS = [
    ("first-run", "First run", "Logs a greeting, waits a moment and logs again.", ["1.1.0", "1.0.0"], "Blockworked"),
    ("break-timer", "Break timer", "Reminds you to take a short break every hour.", ["2.0.1"], "Mia"),
    ("tidy-downloads", "Tidy downloads", "Logs which files in Downloads are older than a month.", ["0.3.0", "0.2.0", "0.1.0"], "Sam"),
]
PACK_PAGES = {
    "mouse-helpers": {
        "versions": [{"version": "1.0.2", "sha256": "07ccbcc942ae52b0c8e1e598218677ead14f6c3d06d1ac0be14887047917b5b3", "date": NOW - 3 * DAY},
                     {"version": "1.0.1", "sha256": "1" * 64, "date": NOW - 40 * DAY}],
        "can_comment": True, "can_report": True,
        "comments": [
            {"id": 1, "author": "Mia", "avatar": "", "official": False, "pack_author": False, "mine": False,
             "can_delete": False, "can_report": True, "body": "Works well for my test scripts.", "created": NOW - 2 * DAY},
            {"id": 2, "author": "Blockworked", "avatar": "", "official": True, "pack_author": True, "mine": False,
             "can_delete": False, "can_report": True, "body": "Thanks! See https://blockworked.com for more.", "created": NOW - DAY},
        ],
    },
}


def avatar_png(rgb):
    """A plain 48 x 48 PNG, so comment avatars have a picture to load."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + bytes(rgb) * 48 for _ in range(48))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 48, 48, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


class Site(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def send(self, status, body, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        request = urlparse(self.path)
        path = request.path
        parts = [p for p in path.split("/") if p]
        if path == "/index.json":
            return self.send(200, index)
        if text_pack is not None and path == "/packs/text-helpers.json":
            return self.send(200, text_pack)
        if parts[:1] == ["packs"] and len(parts) == 2:
            return self.send(200, (FIXTURES / "packs" / parts[1]).read_bytes())
        if parts[:3] == ["api", "v1", "packs"] and len(parts) == 4:
            page = copy.deepcopy(PACK_PAGES.get(parts[3], {"versions": [], "can_comment": True, "can_report": True, "comments": []}))
            # Mia's picture comes from this server; the other comment shows a letter.
            for comment in page["comments"]:
                if comment["author"] == "Mia":
                    comment["avatar"] = f"http://127.0.0.1:{self.server.server_address[1]}/avatars/mia.png"
            return self.send(200, page)
        if path == "/avatars/mia.png":
            return self.send(200, avatar_png((214, 120, 60)), "image/png")
        if parts[:4] == ["api", "catalog", "v1", "macros"]:
            if len(parts) == 4:
                query = parse_qs(request.query).get("q", [""])[0].strip().casefold()
                items = [release(s, n, d, v[0], p) for s, n, d, v, p in MACROS
                         if query in f"{s} {n} {d} {p}".casefold()]
                return self.send(200, {"items": items, "next_page": 0})
            found = next((m for m in MACROS if m[0] == parts[4]), None)
            if found is None:
                return self.send(404, {"error": "No such macro"})
            slug, name, description, versions, publisher = found
            if len(parts) == 5:
                return self.send(200, {"versions": versions})
            if len(parts) == 7 and parts[5] == "versions" and parts[6] in versions:
                return self.send(200, release(slug, name, description, parts[6], publisher))
            if len(parts) == 8 and parts[5] == "versions" and parts[6] in versions and parts[7] == "download":
                return self.send(200, macro_bytes(slug, name, description, parts[6]), "application/octet-stream")
        # Older sites answer unknown paths with a sign-in request.
        self.send(401, {"error": "Sign in"})


server = ThreadingHTTPServer(("127.0.0.1", 0), Site)
Path(sys.argv[1]).write_text(str(server.server_address[1]))
server.serve_forever()
