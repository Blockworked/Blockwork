const fs = require("node:fs");
const path = require("node:path");

// --gpui moves blockwork-gpui's pins (blockstitch's gpui branch) instead of the Qt app's.
const gpui = process.argv[2] === "--gpui";
const args = process.argv.slice(gpui ? 3 : 2);
const revision = args[0];
if (args.length !== 1 || !/^[A-Za-z0-9][A-Za-z0-9._/-]*$/.test(revision ?? "")) {
    console.error("Usage: node scripts/set-blockstitch-rev.js [--gpui] <revision>");
    process.exit(1);
}

if (gpui) {
    // The three GPUI crates and the root AT-SPI patch move together.
    const pin = (file, pattern, expected) => {
        const full = path.join(__dirname, "..", file);
        let count = 0;
        const text = fs.readFileSync(full, "utf8").replace(pattern, (match, prefix, suffix) => {
            count += 1;
            return prefix + revision + suffix;
        });
        if (count !== expected) {
            console.error(`Expected ${expected} blockstitch pins in ${file}, found ${count}: fix them by hand first`);
            process.exit(1);
        }
        return () => fs.writeFileSync(full, text);
    };
    const writes = [
        pin("blockwork-gpui/Cargo.toml", /(blockstitch-(?:gpui|view|core)\s*=\s*\{[^}]*?\brev\s*=\s*")[^"]+(")/g, 3),
        pin("Cargo.toml", /(accesskit_atspi_common\s*=\s*\{[^}]*?Blockworked\/blockstitch[^}]*?\brev\s*=\s*")[^"]+(")/g, 1),
    ];
    writes.forEach((write) => write());
    process.exit(0);
}

const manifest = path.join(__dirname, "..", "Cargo.toml");
const contents = fs.readFileSync(manifest, "utf8");
const pinned = new Set();
const updated = contents.replace(
    /(blockstitch-(?:core|qml|ffi)\s*=\s*\{[^}]*?\brev\s*=\s*")[^"]+(")/g,
    (match, prefix, suffix) => {
        pinned.add(/blockstitch-(core|qml|ffi)/.exec(prefix)[1]);
        return prefix + revision + suffix;
    },
);
if (!pinned.has("core") || !pinned.has("qml")) {
    console.error("Expected revision pins for both blockstitch-core and blockstitch-qml in Cargo.toml");
    process.exit(1);
}
fs.writeFileSync(manifest, updated);

// The flatpak's blockstitch source must match; cargo-sources.json still needs
// regenerating (`just flatpak-sources`) after a full commit hash change.
const flatpak = path.join(__dirname, "..", "packaging", "flatpak", "com.blockworked.Blockwork.yml");
if (fs.existsSync(flatpak) && /^[0-9a-f]{40}$/.test(revision)) {
    const yml = fs.readFileSync(flatpak, "utf8");
    fs.writeFileSync(
        flatpak,
        yml.replace(/(url: https:\/\/github\.com\/Blockworked\/blockstitch\.git\n\s*commit: )[0-9a-f]+/, "$1" + revision),
    );
}
