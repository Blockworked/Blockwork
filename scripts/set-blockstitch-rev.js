const fs = require("node:fs");
const path = require("node:path");

// Move every blockstitch pin together: workspace crates, GPUI crates and the
// root accesskit patch. Regenerate packaging/flatpak/cargo-sources.json after.
const revision = process.argv[2];
if (process.argv.length !== 3 || !/^[A-Za-z0-9][A-Za-z0-9._/-]*$/.test(revision ?? "")) {
    console.error("Usage: node scripts/set-blockstitch-rev.js <revision>");
    process.exit(1);
}

// Edits are kept here and written once every count checks out.
const texts = new Map();
const pin = (file, pattern, expected) => {
    const full = path.join(__dirname, "..", file);
    let count = 0;
    const text = (texts.get(full) ?? fs.readFileSync(full, "utf8")).replace(pattern, (match, prefix, suffix) => {
        count += 1;
        return prefix + revision + suffix;
    });
    if (count !== expected) {
        console.error(`Expected ${expected} blockstitch pins in ${file}, found ${count}: fix them by hand first`);
        process.exit(1);
    }
    texts.set(full, text);
};

pin("Cargo.toml", /(blockstitch-(?:core|qml|ffi)\s*=\s*\{[^}]*?\brev\s*=\s*")[^"]+(")/g, 3);
pin("Cargo.toml", /(accesskit_atspi_common\s*=\s*\{[^}]*?Blockworked\/blockstitch[^}]*?\brev\s*=\s*")[^"]+(")/g, 1);
pin("blockwork-gpui/Cargo.toml", /(blockstitch-(?:gpui|view|core)\s*=\s*\{[^}]*?\brev\s*=\s*")[^"]+(")/g, 3);
texts.forEach((text, full) => fs.writeFileSync(full, text));

const flatpak = path.join(__dirname, "..", "packaging", "flatpak", "com.blockworked.Blockwork.yml");
if (fs.existsSync(flatpak) && /^[0-9a-f]{40}$/.test(revision)) {
    const yml = fs.readFileSync(flatpak, "utf8");
    fs.writeFileSync(
        flatpak,
        yml.replace(/(url: https:\/\/github\.com\/Blockworked\/blockstitch\.git\n\s*commit: )[0-9a-f]+/, "$1" + revision),
    );
}
