"""Two local Text helpers releases and checks for pages.sh block_library_lifecycle."""
import hashlib
import json
import sys
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[2] / "blockwork-model/tests/fixtures"
UPDATED = "Checks whether the trimmed text is empty."


def release(stage):
    index = json.loads((FIXTURES / "blocks/index.json").read_text())
    entry = next(p for p in index["packs"] if p["id"] == "text-helpers")
    index["packs"] = [entry]
    data = (FIXTURES / "blocks" / entry["url"]).read_bytes()
    if stage != "install":
        pack = json.loads(data)
        entry["version"] = pack["version"] = "1.0.3"
        pack["blocks"]["block_defs"][0]["description"] = UPDATED
        data = json.dumps(pack).encode()
        entry["sha256"] = hashlib.sha256(data).hexdigest()
    return index, data


def check(stage, path, source):
    macro = json.loads(path.read_text())
    baseline = json.loads((FIXTURES / "editor-baseline/macro.json").read_text())
    index, data = release(stage)
    entry = index["packs"][0]
    defs = json.loads(data)["blocks"]["block_defs"]
    ids = [d["id"] for d in defs]
    records = macro["settings"].get("block_packs", [])
    if stage in ("remove", "reopen"):
        assert macro == baseline, "Removal did not restore the original macro"
        print(stage, "restored editor baseline")
        return

    record, = records
    for key in ("id", "version", "sha256"):
        assert record[key] == entry[key], (key, record)
    assert record["blocks"] == ids, record
    saved = macro["block_defs"][-len(ids):]
    assert [d["id"] for d in saved] == ids
    assert [d["description"] for d in saved] == [d["description"] for d in defs]
    strands = macro["strands"][-len(ids):]
    assert [s["instructions"][0]["kind"] for s in strands] == [{"BlockHeader": i} for i in ids]

    if stage == "update":
        previous = json.loads(source.read_text())
        previous["settings"]["block_packs"][0].update(version=entry["version"], sha256=entry["sha256"])
        previous["block_defs"][-len(ids)]["description"] = UPDATED
        assert macro == previous, "Unexpected edits during update"

    del macro["settings"]["block_packs"]
    del macro["block_defs"][-len(ids):]
    del macro["strands"][-len(ids):]
    assert macro == baseline, "Unexpected edits outside the pack"
    print(stage, record["version"], record["sha256"], len(saved), "pack definitions")


if __name__ == "__main__":
    check(sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]))
