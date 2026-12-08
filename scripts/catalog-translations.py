#!/usr/bin/env python3
"""Regenerate the Qt translation extraction calls from the shared catalog."""
import json
from pathlib import Path

path = Path(__file__).resolve().parents[1] / "blockwork-qt/qml/BlockCatalogData.js"
prefix, _, body = path.read_text().partition("var data = ")
data, end = json.JSONDecoder().raw_decode(body)
keys = set()


def collect(value, context):
    if isinstance(value, dict):
        if "$tr" in value:
            keys.add((context, value["$tr"]))
        for child in value.values():
            collect(child, context)
    elif isinstance(value, list):
        for child in value:
            collect(child, context)


for name, value in data.items():
    collect(value, "BlockHelp" if name in ("help", "titles") else "BlockCatalog")

calls = [
    f"    qsTranslate({json.dumps(context)}, {json.dumps(source, ensure_ascii=False)});"
    for context, source in sorted(keys)
]
path.write_text(
    prefix + "var data = " + body[:end] + ";\n\n"
    "// Generated for lupdate by scripts/catalog-translations.py.\n"
    "function translationSources() {\n" + "\n".join(calls) + "\n}\n"
)
