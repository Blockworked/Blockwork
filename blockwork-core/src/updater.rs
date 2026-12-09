//! Self-update via GitHub releases.
//!
//! Windows: downloads the latest release's setup exe and launches it; the
//! caller exits immediately after so the installer finds nothing locking the
//! install directory.
//!
//! macOS: downloads the latest release's `.app.zip` (produced by
//! `scripts/build-macos-bundle.sh` + `ditto -c -k --keepParent`), extracts it
//! with the system `ditto` (which restores the symlinks/resource forks inside
//! the Qt frameworks faithfully - a pure-Rust zip
//! extractor would not), swaps the new `Blockwork.app` over the running
//! bundle, and re-opens it. The caller exits immediately after.

use crate::config::UpdateChannel;
#[cfg(any(windows, target_os = "macos"))]
use self_update::Download;
use serde::Deserialize;
#[cfg(any(windows, target_os = "macos", test))]
use std::fs;
#[cfg(any(windows, target_os = "macos", test))]
use std::path::Path;
#[cfg(any(windows, target_os = "macos", test))]
use std::path::PathBuf;

const RELEASES_API: &str = "https://api.github.com/repos/Blockworked";

pub fn installed_channel() -> UpdateChannel {
    if option_env!("BLOCKWORK_NIGHTLY_COMMIT").is_some() {
        UpdateChannel::Nightly
    } else {
        UpdateChannel::Stable
    }
}

pub fn supports_self_update() -> bool {
    #[cfg(windows)]
    {
        !is_packaged()
            && std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_path_buf))
                .is_some_and(|dir| has_inno_uninstaller(&dir))
    }
    #[cfg(target_os = "macos")]
    {
        current_app_bundle().is_ok()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

#[cfg(any(windows, test))]
fn has_inno_uninstaller(dir: &Path) -> bool {
    dir.read_dir().is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            let path = entry.path();
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.strip_prefix("unins"))
                .is_some_and(|number| {
                    number.len() == 3 && number.bytes().all(|byte| byte.is_ascii_digit())
                })
                && path.extension().is_some_and(|ext| ext == "exe")
                && path.is_file()
                && path.with_extension("dat").is_file()
        })
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    download_url: String,
    asset_name: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

impl Release {
    fn nightly_commit(&self) -> Option<&str> {
        let commit = self.tag_name.strip_prefix("nightly-")?;
        (commit.len() == 12 && commit.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then_some(commit)
    }
}

fn artifact_arch(arch: &str) -> Option<&str> {
    match arch {
        "aarch64" => Some("arm64"),
        "x86_64" => Some(arch),
        _ => None,
    }
}

/// Glob-style label for the asset this platform updates from, for error
/// messages. Release asset names carry the version
/// (`blockwork-windows-x86_64-<version>-setup.exe`,
/// `blockwork-macos-arm64-<version>.app.zip`), so they are matched by
/// pattern, not by reconstructing an exact name.
fn release_asset_label(os: &str, arch: &str) -> Option<String> {
    let arch = artifact_arch(arch)?;
    match os {
        "windows" => Some(format!("blockwork-windows-{arch}-*-setup.exe")),
        "macos" => Some(format!("blockwork-macos-{arch}-*.app.zip")),
        _ => None,
    }
}

fn release_asset_matches(name: &str, os: &str, arch: &str) -> bool {
    let Some(arch) = artifact_arch(arch) else {
        return false;
    };
    match os {
        "windows" => {
            name.starts_with(&format!("blockwork-windows-{arch}-")) && name.ends_with("-setup.exe")
        }
        "macos" => {
            // Both the versioned name and the pre-versioning exact name.
            name == format!("blockwork-macos-{arch}.app.zip")
                || (name.starts_with(&format!("blockwork-macos-{arch}-"))
                    && name.ends_with(".app.zip"))
        }
        _ => false,
    }
}

/// True when running from an MSIX package, where the Store owns updates.
#[cfg(windows)]
fn is_packaged() -> bool {
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    const APPMODEL_ERROR_NO_PACKAGE: u32 = 15700;
    let mut len = 0u32;
    // SAFETY: a null buffer with len 0 only asks for the required length
    unsafe {
        GetCurrentPackageFullName(&mut len, std::ptr::null_mut()) != APPMODEL_ERROR_NO_PACKAGE
    }
}

fn select_update(
    channel: UpdateChannel,
    current_version: &str,
    current_nightly_commit: Option<&str>,
    releases: Vec<Release>,
    os: &str,
    arch: &str,
) -> Result<Option<UpdateInfo>, String> {
    let release = releases
        .into_iter()
        .filter(|release| {
            !release.draft
                && release.published_at.is_some()
                && match channel {
                    UpdateChannel::Stable => !release.prerelease,
                    UpdateChannel::Nightly => {
                        release.prerelease && release.nightly_commit().is_some()
                    }
                }
        })
        .max_by(|left, right| left.published_at.cmp(&right.published_at))
        .ok_or_else(|| "No published releases found for this channel".to_string())?;

    let should_install = match channel {
        UpdateChannel::Stable => {
            let installed =
                semver::Version::parse(current_version).map_err(|err| err.to_string())?;
            let available = semver::Version::parse(release.tag_name.trim_start_matches('v'))
                .map_err(|err| err.to_string())?;
            current_nightly_commit.is_some() || available.cmp_precedence(&installed).is_gt()
        }
        UpdateChannel::Nightly => !current_nightly_commit
            .zip(release.nightly_commit())
            .is_some_and(|(installed, available)| installed.starts_with(available)),
    };
    if !should_install {
        return Ok(None);
    }

    let asset = release
        .assets
        .into_iter()
        .find(|asset| release_asset_matches(&asset.name, os, arch))
        .ok_or_else(|| {
            format!(
                "Release {} does not include {}",
                release.tag_name,
                release_asset_label(os, arch).unwrap_or_default()
            )
        })?;
    Ok(Some(UpdateInfo {
        version: release.tag_name,
        download_url: asset.browser_download_url,
        asset_name: asset.name,
    }))
}

/// Blocking. Call via `tokio::task::spawn_blocking`.
pub fn check_for_update(channel: UpdateChannel) -> Result<Option<UpdateInfo>, String> {
    if !supports_self_update() {
        return Err("This installation uses website downloads".to_string());
    }
    release_asset_label(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| "No update packages are available for this architecture".to_string())?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .build()
        .into();
    // Nightlies are prereleases, so GitHub's stable /latest endpoint excludes them.
    let endpoint = match channel {
        UpdateChannel::Stable => "Blockwork/releases/latest",
        UpdateChannel::Nightly => "Blockwork-nightly/releases?per_page=30",
    };
    let body = agent
        .get(format!("{RELEASES_API}/{endpoint}"))
        .header("User-Agent", "Blockwork")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| err.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|err| err.to_string())?;
    let releases = match channel {
        UpdateChannel::Stable => serde_json::from_str(&body).map(|release| vec![release]),
        UpdateChannel::Nightly => serde_json::from_str(&body),
    }
    .map_err(|err| err.to_string())?;
    select_update(
        channel,
        env!("CARGO_PKG_VERSION"),
        option_env!("BLOCKWORK_NIGHTLY_COMMIT"),
        releases,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

#[cfg(any(windows, target_os = "macos"))]
fn download_update(update: &UpdateInfo) -> Result<PathBuf, String> {
    if !supports_self_update() {
        return Err("This installation uses website downloads".to_string());
    }
    // The asset's own (versioned) name is the local filename.
    let temp_dir = std::env::temp_dir().join("blockwork-update");
    fs::create_dir_all(&temp_dir).map_err(|err| err.to_string())?;
    let path = temp_dir.join(&update.asset_name);
    let mut file = fs::File::create(&path).map_err(|err| err.to_string())?;
    Download::from_url(&update.download_url)
        .show_download_progress(false)
        .download_to(&mut file)
        .map_err(|err| err.to_string())?;
    Ok(path)
}

/// Blocking - call via `tokio::task::spawn_blocking`. Downloads the latest release's installer
/// and launches it; the caller is expected to kill the current process immediately after.
/// Deliberately doesn't touch the running exe - every in-process replacement attempt hit
/// "used by another process" - so it just runs the real installer, which finds nothing
/// locking the install once this process exits.
#[cfg(windows)]
pub fn apply_update(update: &UpdateInfo) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;

    const DETACHED_PROCESS: u32 = 0x0000_0008;
    let installer_path = download_update(update)?;

    std::process::Command::new(&installer_path)
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .map_err(|err| format!("failed to launch installer: {err}"))?;

    Ok(installer_path)
}

/// Blocking - call via `tokio::task::spawn_blocking`. Downloads the latest release's
/// `.app.zip`, swaps the new bundle over the running one, and re-opens it; the caller
/// is expected to exit immediately after so the old bundle isn't in use mid-swap.
#[cfg(target_os = "macos")]
pub fn apply_update(update: &UpdateInfo) -> Result<PathBuf, String> {
    let zip_path = download_update(update)?;
    let temp_dir = zip_path.parent().ok_or("No update folder")?;

    // The release zip is created with `ditto -c -k --sequesterRsrc --keepParent`,
    // so extract with the system `ditto` to restore symlinks/resource forks exactly.
    let extract_dir = temp_dir.join("extracted");
    if extract_dir.exists() {
        fs::remove_dir_all(&extract_dir).map_err(|err| err.to_string())?;
    }
    fs::create_dir_all(&extract_dir).map_err(|err| err.to_string())?;
    let status = std::process::Command::new("ditto")
        .args(["-x", "-k"])
        .arg(&zip_path)
        .arg(&extract_dir)
        .status()
        .map_err(|err| format!("failed to extract update archive: {err}"))?;
    if !status.success() {
        return Err(format!(
            "failed to extract update archive: ditto exited with {status}"
        ));
    }

    let new_app = find_blockwork_app(&extract_dir)
        .ok_or_else(|| "update archive did not contain a Blockwork.app bundle".to_string())?;
    let current_bundle = current_app_bundle()?;

    replace_macos_bundle(&new_app, &current_bundle)?;

    // A bundle moved in from a download carries a quarantine flag that makes
    // Gatekeeper refuse (or nag about) the fresh copy; the replaced bundle is
    // already ad-hoc signed by the release packaging, so just clear it.
    // Best-effort: a failure here shouldn't fail the update.
    let _ = std::process::Command::new("xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&current_bundle)
        .status();

    // The caller is now the daemon. Starting the UI before it exits lets the
    // new UI connect to the old socket and receive the imminent Quit message.
    // A separate helper survives that exit and relaunches only afterward.
    relaunch_after_exit(
        std::process::id(),
        &current_bundle,
        Path::new("/usr/bin/open"),
    )
    .map_err(|err| format!("update installed but failed to schedule relaunch: {err}"))?;

    Ok(current_bundle)
}

/// Copy to the install volume before renaming. A temp directory and an app
/// installed on an external volume need not share a filesystem. `ditto` keeps
/// framework symlinks and macOS metadata intact during that copy.
#[cfg(target_os = "macos")]
fn replace_macos_bundle(source: &Path, current: &Path) -> Result<(), String> {
    replace_macos_bundle_with_rename(source, current, &mut |from, to| fs::rename(from, to))
}

#[cfg(target_os = "macos")]
fn replace_macos_bundle_with_rename(
    source: &Path,
    current: &Path,
    rename: &mut impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    for required in [
        "Contents/Info.plist",
        "Contents/MacOS/Blockwork",
        "Contents/MacOS/blockwork-daemon",
    ] {
        if !source.join(required).is_file() {
            return Err(format!("update bundle is missing {required}"));
        }
    }
    struct Stage(PathBuf);
    impl Drop for Stage {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let stage =
        Stage(current.with_file_name(format!(".Blockwork.update-{}.app", uuid::Uuid::new_v4())));
    let copy = std::process::Command::new("/usr/bin/ditto")
        .arg(source)
        .arg(&stage.0)
        .output()
        .map_err(|err| format!("failed to stage update beside the installed app: {err}"))?;
    if !copy.status.success() {
        return Err(format!(
            "failed to stage update beside the installed app: {}",
            String::from_utf8_lossy(&copy.stderr).trim()
        ));
    }
    let backup = backup_path(current);
    if backup.exists() {
        fs::remove_dir_all(&backup)
            .map_err(|err| format!("couldn't remove the previous update backup: {err}"))?;
    }
    rename(current, &backup).map_err(|err| format!("couldn't back up the installed app: {err}"))?;
    if let Err(install_error) = rename(&stage.0, current) {
        return match rename(&backup, current) {
            Ok(()) => Err(format!(
                "couldn't install update; the previous app was restored: {install_error}"
            )),
            Err(rollback_error) => Err(format!(
                "couldn't install update ({install_error}) or restore the previous app ({rollback_error}); its backup is at {}",
                backup.display()
            )),
        };
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn relaunch_after_exit(
    parent: u32,
    bundle: &Path,
    opener: &Path,
) -> std::io::Result<std::process::Child> {
    // Paths are separate positional arguments, never interpolated shell code.
    std::process::Command::new("/bin/sh")
        .args([
            "-c",
            "while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; exec \"$2\" -n \"$3\"",
            "blockwork-update-relaunch",
        ])
        .arg(parent.to_string())
        .arg(opener)
        .arg(bundle)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
}

/// The running `Blockwork.app` bundle, derived from the current executable's
/// path (`…/Blockwork.app/Contents/MacOS/Blockwork`). Errors when running
/// outside a bundle (e.g. `cargo run` during development).
#[cfg(any(target_os = "macos", test))]
fn current_app_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    exe.ancestors()
        .find(|ancestor| {
            ancestor.extension().is_some_and(|ext| ext == "app")
                && ancestor.join("Contents").is_dir()
        })
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot self-update: running outside of a Blockwork.app bundle".to_string())
}

/// Sibling path for the displaced bundle, e.g. `…/Blockwork.app.backup`.
#[cfg(any(target_os = "macos", test))]
fn backup_path(bundle: &Path) -> PathBuf {
    let file_name = bundle
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Blockwork.app".to_string());
    bundle.with_file_name(format!("{file_name}.backup"))
}

/// Locate the freshly extracted bundle: `Blockwork.app` at the archive root
/// first (the layout `ditto --keepParent` produces), then any `*.app` found
/// by a shallow recursive walk.
#[cfg(any(target_os = "macos", test))]
fn find_blockwork_app(extract_dir: &Path) -> Option<PathBuf> {
    let direct = extract_dir.join("Blockwork.app");
    if direct.is_dir() {
        return Some(direct);
    }
    let mut stack = vec![extract_dir.to_path_buf()];
    let mut fallback: Option<PathBuf> = None;
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path.extension().is_some_and(|ext| ext == "app") {
                if path.file_name().is_some_and(|name| name == "Blockwork.app") {
                    return Some(path);
                }
                fallback.get_or_insert(path);
            } else {
                stack.push(path);
            }
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opt-in integration gate using an actual released archive and a rebuilt app.
    /// All replacement operations stay inside a disposable install directory.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires BLOCKWORK_TEST_RELEASE_ZIP and BLOCKWORK_TEST_UPDATE_APP"]
    fn macos_released_bundle_upgrades_to_rebuilt_app() {
        use std::process::Command;
        let archive = PathBuf::from(std::env::var_os("BLOCKWORK_TEST_RELEASE_ZIP").unwrap());
        let rebuilt = PathBuf::from(std::env::var_os("BLOCKWORK_TEST_UPDATE_APP").unwrap());
        let root = std::env::temp_dir().join(format!(
            "blockwork-release-upgrade-{}",
            uuid::Uuid::new_v4()
        ));
        let extracted = root.join("download");
        fs::create_dir_all(&extracted).unwrap();
        let extraction = Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&archive)
            .arg(&extracted)
            .output()
            .unwrap();
        assert!(extraction.status.success(), "{:?}", extraction);
        let released = find_blockwork_app(&extracted).expect("release contains an app");
        let installed = root.join("installed/Blockwork.app");
        fs::create_dir_all(installed.parent().unwrap()).unwrap();
        assert!(
            Command::new("/usr/bin/ditto")
                .arg(&released)
                .arg(&installed)
                .status()
                .unwrap()
                .success()
        );
        let previous_plist = fs::read(installed.join("Contents/Info.plist")).unwrap();
        let previous_binary = fs::read(installed.join("Contents/MacOS/Blockwork")).unwrap();
        replace_macos_bundle(&rebuilt, &installed).unwrap();
        assert_eq!(
            fs::read(backup_path(&installed).join("Contents/Info.plist")).unwrap(),
            previous_plist
        );
        assert_eq!(
            fs::read(backup_path(&installed).join("Contents/MacOS/Blockwork")).unwrap(),
            previous_binary
        );
        for binary in ["Blockwork", "blockwork-daemon"] {
            let relative = Path::new("Contents/MacOS").join(binary);
            assert_eq!(
                fs::read(installed.join(&relative)).unwrap(),
                fs::read(rebuilt.join(&relative)).unwrap()
            );
        }
        let verifier =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/macos/verify-bundle.py");
        let validation = Command::new("python3")
            .arg(verifier)
            .arg(&installed)
            .output()
            .unwrap();
        assert!(validation.status.success(), "{:?}", validation);
        let launch = Command::new(installed.join("Contents/MacOS/Blockwork"))
            .arg("--help")
            .output()
            .unwrap();
        assert!(launch.status.success(), "{:?}", launch);
        assert!(String::from_utf8_lossy(&launch.stdout).contains("Usage:"));
        assert_eq!(
            fs::read_dir(installed.parent().unwrap()).unwrap().count(),
            2,
            "no leftover staging bundle"
        );
        eprintln!(
            "Released archive extracted; rebuilt bundle installed, validated and started; previous release preserved in backup."
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_relaunch_waits_for_the_old_daemon_and_preserves_literal_paths() {
        use std::os::unix::fs::PermissionsExt;
        let root =
            std::env::temp_dir().join(format!("blockwork-relaunch-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let opener = root.join("test opener");
        fs::write(
            &opener,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"${0%/*}/launched\"\n",
        )
        .unwrap();
        fs::set_permissions(&opener, fs::Permissions::from_mode(0o700)).unwrap();
        let bundle = root.join("Blockwork ' $(literal).app");
        let mut parent = std::process::Command::new("/bin/cat")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut helper = relaunch_after_exit(parent.id(), &bundle, &opener).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(parent.try_wait().unwrap().is_none());
        assert!(
            !root.join("launched").exists(),
            "must not relaunch against the old daemon's socket"
        );
        drop(parent.stdin.take());
        parent.wait().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if let Some(status) = helper.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            if std::time::Instant::now() >= deadline {
                let _ = helper.kill();
                let _ = helper.wait();
                panic!("relaunch helper did not finish after the old daemon exited");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            fs::read_to_string(root.join("launched")).unwrap(),
            format!("-n\n{}\n", bundle.display())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_bundle_replacement_stages_copy_preserves_symlinks_and_keeps_backup() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("blockwork-install-{}", uuid::Uuid::new_v4()));
        let source = root.join("download/Blockwork.app");
        let current = root.join("installed/Blockwork ' $(literal).app");
        for (app, marker) in [(&source, "new"), (&current, "old")] {
            fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            fs::write(app.join("Contents/Info.plist"), marker).unwrap();
            fs::write(app.join("Contents/MacOS/Blockwork"), marker).unwrap();
            fs::write(app.join("Contents/MacOS/blockwork-daemon"), marker).unwrap();
        }
        let versions = source.join("Contents/Frameworks/Example.framework/Versions");
        fs::create_dir_all(versions.join("A")).unwrap();
        fs::write(versions.join("A/Example"), "framework").unwrap();
        symlink("A", versions.join("Current")).unwrap();
        // Simulate a failed promotion after the old app has been moved aside.
        let mut renames = 0;
        let error = replace_macos_bundle_with_rename(&source, &current, &mut |from, to| {
            renames += 1;
            if renames == 2 {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "simulated failed promotion",
                ))
            } else {
                fs::rename(from, to)
            }
        })
        .unwrap_err();
        assert!(error.contains("previous app was restored"), "{error}");
        assert_eq!(
            fs::read_to_string(current.join("Contents/MacOS/Blockwork")).unwrap(),
            "old"
        );
        assert!(!backup_path(&current).exists());
        assert_eq!(fs::read_dir(current.parent().unwrap()).unwrap().count(), 1);
        replace_macos_bundle(&source, &current).unwrap();
        assert_eq!(
            fs::read_to_string(current.join("Contents/MacOS/Blockwork")).unwrap(),
            "new"
        );
        assert_eq!(
            fs::read_to_string(backup_path(&current).join("Contents/MacOS/Blockwork")).unwrap(),
            "old"
        );
        assert_eq!(
            fs::read_link(current.join("Contents/Frameworks/Example.framework/Versions/Current"))
                .unwrap(),
            Path::new("A")
        );
        assert!(
            source.join("Contents/MacOS/Blockwork").is_file(),
            "copy must work across volumes rather than moving the download"
        );
        assert_eq!(
            fs::read_dir(current.parent().unwrap()).unwrap().count(),
            2,
            "no staging bundles should remain"
        );
        // A partial archive must leave both the app and its rollback intact.
        fs::remove_file(source.join("Contents/MacOS/blockwork-daemon")).unwrap();
        assert!(
            replace_macos_bundle(&source, &current)
                .unwrap_err()
                .contains("blockwork-daemon")
        );
        assert_eq!(
            fs::read_to_string(current.join("Contents/MacOS/Blockwork")).unwrap(),
            "new"
        );
        assert_eq!(
            fs::read_to_string(backup_path(&current).join("Contents/MacOS/Blockwork")).unwrap(),
            "old"
        );
        fs::remove_dir_all(root).unwrap();
    }

    const INSTALLER: &str = "blockwork-windows-x86_64-0.6.5-setup.exe";
    const LEGACY_INSTALLER: &str = "blockwork-windows-x86_64-setup.exe";
    const NIGHTLY_COMMIT: &str = "ca74d1a487a20fbabb47e9f262008419c9e483c0";

    fn release(tag: &str, prerelease: bool, day: u8, assets: &[&str]) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease,
            published_at: Some(format!("2026-12-{day:02}T12:00:00Z")),
            assets: assets
                .iter()
                .map(|name| ReleaseAsset {
                    name: (*name).into(),
                    browser_download_url: format!(
                        "https://github.com/Blockworked/download/{tag}/{name}"
                    ),
                })
                .collect(),
        }
    }

    #[test]
    fn stable_compares_versions_except_when_switching_from_nightly() {
        let check = |version, commit| {
            select_update(
                UpdateChannel::Stable,
                version,
                commit,
                vec![release("v0.6.5", false, 1, &[INSTALLER])],
                "windows",
                "x86_64",
            )
            .unwrap()
        };
        assert!(check("0.6.4", None).is_some());
        assert!(check("0.6.5", None).is_none());
        assert!(check("0.7.0", None).is_none());
        assert!(check("0.7.0", Some(NIGHTLY_COMMIT)).is_some());
    }

    #[test]
    fn nightly_uses_latest_published_source_commit_and_its_asset() {
        let check = |commit| {
            let mut draft = release("nightly-0123456789ab", true, 4, &[INSTALLER]);
            draft.draft = true;
            select_update(
                UpdateChannel::Nightly,
                "0.6.5",
                commit,
                vec![
                    release(
                        "nightly-ca74d1a487a2",
                        true,
                        2,
                        &[
                            "blockwork-windows-x86_64.zip",
                            INSTALLER,
                            "blockwork-windows-arm64-0.6.5-setup.exe",
                        ],
                    ),
                    release("nightly-aabbccddeeff", true, 1, &[INSTALLER]),
                    release("preview-20261203", true, 3, &[INSTALLER]),
                    release("0.6.6", false, 3, &[INSTALLER]),
                    draft,
                ],
                "windows",
                "x86_64",
            )
            .unwrap()
        };
        assert!(check(Some(NIGHTLY_COMMIT)).is_none());
        for installed_commit in [None, Some("aabbccddeeff1234567890abcdef1234567890ab")] {
            let update = check(installed_commit).unwrap();
            assert_eq!(update.version, "nightly-ca74d1a487a2");
            assert!(update.download_url.ends_with(&format!("/{INSTALLER}")));
        }
    }

    #[test]
    fn missing_installer_does_not_fall_back_to_portable_zip_or_older_release() {
        let result = select_update(
            UpdateChannel::Nightly,
            "0.6.5",
            None,
            vec![
                release("nightly-aabbccddeeff", true, 1, &[INSTALLER]),
                release(
                    "nightly-ca74d1a487a2",
                    true,
                    2,
                    &["blockwork-windows-x86_64.zip"],
                ),
            ],
            "windows",
            "x86_64",
        );
        assert_eq!(
            result.unwrap_err(),
            "Release nightly-ca74d1a487a2 does not include blockwork-windows-x86_64-*-setup.exe",
        );
    }

    #[test]
    fn package_patterns_match_versioned_and_legacy_names() {
        for (rust_arch, artifact_arch) in [("aarch64", "arm64"), ("x86_64", "x86_64")] {
            assert_eq!(
                release_asset_label("macos", rust_arch).unwrap(),
                format!("blockwork-macos-{artifact_arch}-*.app.zip"),
            );
            assert_eq!(
                release_asset_label("windows", rust_arch).unwrap(),
                format!("blockwork-windows-{artifact_arch}-*-setup.exe"),
            );
            // Versioned names match their own arch only, never the portable
            // zip, the other arch's installer, or another OS's bundle.
            assert!(release_asset_matches(
                &format!("blockwork-windows-{artifact_arch}-0.6.5-setup.exe"),
                "windows",
                rust_arch,
            ));
            assert!(release_asset_matches(
                &format!("blockwork-macos-{artifact_arch}-0.6.5.app.zip"),
                "macos",
                rust_arch,
            ));
            assert!(!release_asset_matches(
                &format!("blockwork-windows-{artifact_arch}-0.6.5.zip"),
                "windows",
                rust_arch,
            ));
            let other_arch = if artifact_arch == "arm64" {
                "x86_64"
            } else {
                "arm64"
            };
            assert!(!release_asset_matches(
                &format!("blockwork-windows-{other_arch}-0.6.5-setup.exe"),
                "windows",
                rust_arch,
            ));
            assert!(!release_asset_matches(
                &format!("blockwork-macos-{other_arch}-0.6.5.app.zip"),
                "macos",
                rust_arch,
            ));
        }
        // Pre-versioning names still match (old releases/nightlies).
        assert!(release_asset_matches(LEGACY_INSTALLER, "windows", "x86_64"));
        assert!(release_asset_matches(
            "blockwork-macos-arm64.app.zip",
            "macos",
            "aarch64"
        ));
        assert_eq!(release_asset_label("linux", "x86_64"), None);
        assert_eq!(release_asset_label("windows", "x86"), None);
        assert!(!release_asset_matches(INSTALLER, "linux", "x86_64"));
    }

    #[test]
    fn windows_portable_extraction_is_distinct_from_an_inno_installation() {
        let root = std::env::temp_dir().join(format!("blockwork-updater-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("blockwork.exe"), []).unwrap();
        assert!(!has_inno_uninstaller(&root));
        fs::write(root.join("unins001.exe"), []).unwrap();
        assert!(!has_inno_uninstaller(&root));
        fs::write(root.join("unins001.dat"), []).unwrap();
        assert!(has_inno_uninstaller(&root));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn backup_path_appends_backup_suffix() {
        let bundle = Path::new("/Applications/Blockwork.app");
        assert_eq!(
            backup_path(bundle),
            Path::new("/Applications/Blockwork.app.backup")
        );
    }

    #[test]
    fn current_app_bundle_errors_outside_a_bundle() {
        // `cargo test` never runs inside a `*.app/Contents/…` path, so this
        // must take the graceful "dev mode" error rather than finding a bundle.
        assert!(current_app_bundle().is_err());
    }

    #[test]
    fn find_blockwork_app_prefers_blockwork_bundle() {
        let root = std::env::temp_dir().join(format!(
            "blockwork-updater-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let blockwork = root.join("nested").join("Blockwork.app");
        let other = root.join("Other.app");
        fs::create_dir_all(&blockwork).unwrap();
        fs::create_dir_all(&other).unwrap();
        assert_eq!(find_blockwork_app(&root), Some(blockwork));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn find_blockwork_app_falls_back_to_any_bundle() {
        let root = std::env::temp_dir().join(format!(
            "blockwork-updater-fallback-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let other = root.join("Other.app");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(find_blockwork_app(&root), Some(other));
        fs::remove_dir_all(&root).unwrap();
    }
}
