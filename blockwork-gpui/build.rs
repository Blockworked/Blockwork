use std::{env, fs, path::PathBuf};

fn main() {
    let source = lucide_qt::qml_file("Icons.qml");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    println!("cargo::rerun-if-changed={}", source.display());
    fs::copy(source, output.join("Icons.qml")).expect("copy the Lucide icon data");
}
