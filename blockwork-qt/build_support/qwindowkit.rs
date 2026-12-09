use std::fs;
use std::path::{Path, PathBuf};

pub fn build() -> PathBuf {
    println!("cargo:rerun-if-changed=native/CMakeLists.txt");
    println!("cargo:rerun-if-env-changed=BLOCKWORK_QWINDOWKIT_SOURCE_DIR");
    println!("cargo:rerun-if-env-changed=CARGO_NET_OFFLINE");

    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("qwindowkit");
    let cache = out.join("build/CMakeCache.txt");
    if let Ok(text) = fs::read_to_string(&cache) {
        // A toolchain move (e.g. pointing QMAKE/cc at a new VS install)
        // leaves CMakeCache pointing at compilers that no longer exist;
        // CMake then fails instead of re-detecting. Drop the cache (and
        // its CMakeFiles state) so it reconfigures from scratch. Check
        // both compilers: either one going stale breaks the configure.
        let var_is_stale = |var: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(&format!("{var}:FILEPATH=")))
                .is_some_and(|compiler| !Path::new(compiler).is_file())
        };
        if var_is_stale("CMAKE_CXX_COMPILER") || var_is_stale("CMAKE_C_COMPILER") {
            fs::remove_file(&cache).ok();
            fs::remove_dir_all(out.join("build/CMakeFiles")).ok();
        }
    }

    let mut config = cmake::Config::new("native");
    if let Some(source) = std::env::var_os("BLOCKWORK_QWINDOWKIT_SOURCE_DIR") {
        let source = PathBuf::from(source)
            .canonicalize()
            .expect("find QWindowKit source override");
        assert!(
            source.join("CMakeLists.txt").is_file(),
            "Invalid QWindowKit source override"
        );
        println!("cargo:rerun-if-changed={}", source.display());
        config.define("FETCHCONTENT_SOURCE_DIR_QWINDOWKIT", source);
    } else {
        // Clear a previous override when returning to the cached upstream dependency.
        config.define("FETCHCONTENT_SOURCE_DIR_QWINDOWKIT", "");
    }
    let offline = std::env::var("CARGO_NET_OFFLINE").is_ok_and(|value| value == "true");
    config.define(
        "FETCHCONTENT_FULLY_DISCONNECTED",
        if offline { "ON" } else { "OFF" },
    );

    // Use the exact Qt installation selected by CXX-Qt, including its private headers.
    let qt = qt_build_utils::QtBuild::new(vec!["Core".into(), "Gui".into(), "Quick".into()])
        .expect("find Qt for QWindowKit");
    let libraries = qt
        .qtpaths()
        .query("QT_INSTALL_LIBS")
        .expect("query Qt library directory");
    let qt_cmake = Path::new(&libraries).join("cmake/Qt6");
    assert!(
        qt_cmake.join("Qt6Config.cmake").is_file(),
        "QWindowKit requires a full Qt SDK with CMake files and private headers. Set QMAKE to that SDK's qmake"
    );

    config
        .out_dir(out)
        // conf.cmake looks Qt up as "QT" first, which Qt6_DIR alone doesn't answer.
        .define("QT_VERSION_MAJOR", "6")
        .define("QT_DIR", &qt_cmake)
        // The Qt prefix, not lib/cmake: Unix find_package only checks <prefix>/lib/cmake/<name>,
        // so lib/cmake let Qt6CorePrivate and friends resolve to a system Qt instead.
        .define("CMAKE_PREFIX_PATH", Path::new(&libraries).parent().unwrap())
        .define("Qt6_DIR", qt_cmake)
        .define("CMAKE_INSTALL_LIBDIR", "lib")
        .define("CMAKE_DEBUG_POSTFIX", "")
        .define("QWINDOWKIT_INSTALL", "ON")
        .profile("Release")
        .build()
}

pub fn link(prefix: &Path) {
    println!("cargo:rustc-link-search=native={}/lib", prefix.display());
    println!("cargo:rustc-link-lib=static=QWKQuick");
    println!("cargo:rustc-link-lib=static=QWKCore");
    match std::env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "windows" => println!("cargo:rustc-link-lib=uxtheme"),
        "macos" => {
            for framework in ["Foundation", "Cocoa", "AppKit"] {
                println!("cargo:rustc-link-lib=framework={framework}");
            }
        }
        _ => {}
    }
}
