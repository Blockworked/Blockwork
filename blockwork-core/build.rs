use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=GITHUB_REPOSITORY");

    // The reusable packaging workflow runs in the nightly caller's GitHub context.
    // Its checkout is the source to package, whereas GITHUB_SHA is the caller's SHA.
    if !std::env::var("GITHUB_REPOSITORY")
        .is_ok_and(|repo| repo.eq_ignore_ascii_case("Blockworked/Blockwork-nightly"))
    {
        return;
    }

    println!("cargo:rerun-if-env-changed=GITHUB_RUN_ID");
    let output = Command::new("git")
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .expect("resolve the nightly source commit");
    let commit = String::from_utf8_lossy(&output.stdout);
    let commit = commit.trim();
    assert!(
        output.status.success()
            && commit.len() == 40
            && commit.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "the nightly build requires a checked-out Blockwork source commit"
    );
    println!("cargo:rustc-env=BLOCKWORK_NIGHTLY_COMMIT={commit}");
}
