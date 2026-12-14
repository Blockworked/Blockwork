// Points cargo's blockstitch crates at a local checkout through a `paths`
// override in .cargo/config.toml, or removes it with --off. Other settings in
// that file are kept. Usage: node scripts/blockstitch-local.js <path> | --off
const fs = require("node:fs");
const path = require("node:path");

const arg = process.argv[2];
if (process.argv.length !== 3) {
    console.error("Usage: node scripts/blockstitch-local.js <blockstitch-path> | --off");
    process.exit(1);
}

const config = path.join(__dirname, "..", ".cargo", "config.toml");
const kept = fs.existsSync(config)
    ? fs.readFileSync(config, "utf8").split("\n").filter((line) => !/^paths\s*=/.test(line)).join("\n").replace(/^\n+/, "")
    : "";

if (arg === "--off") {
    if (kept.trim()) fs.writeFileSync(config, kept);
    else fs.rmSync(config, { force: true });
    process.exit(0);
}

const root = fs.realpathSync(path.resolve(path.join(__dirname, ".."), arg));
// The Qt app's crates, then the GPUI frontend's (only on blockstitch's gpui branch).
const crates = [
    ".",
    "crates/blockstitch-core",
    "crates/blockstitch-ffi",
    "crates/blockstitch-view",
    "crates/blockstitch-gpui",
    "crates/blockstitch-gpui/vendor/accesskit_atspi_common",
]
    .map((crate) => path.join(root, crate))
    .filter((dir) => fs.existsSync(path.join(dir, "Cargo.toml")));
if (crates.length < 3) {
    console.error(`${root} is not a blockstitch checkout: pass the folder that holds crates/blockstitch-core`);
    process.exit(1);
}

const line = "paths = [" + crates.map((dir) => JSON.stringify(dir.replaceAll("\\", "/"))).join(", ") + "]";
fs.mkdirSync(path.dirname(config), { recursive: true });
fs.writeFileSync(config, line + "\n" + (kept ? "\n" + kept : ""));
console.log(`cargo uses ${crates.length} blockstitch crates from ${root}`);
