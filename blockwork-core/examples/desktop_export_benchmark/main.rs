#[cfg(target_os = "linux")]
mod benchmark;
#[cfg(target_os = "linux")]
mod workflow;

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    benchmark::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("The desktop export benchmark uses a private Linux KWin session.");
    std::process::exit(2);
}
