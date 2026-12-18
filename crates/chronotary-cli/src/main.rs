//! Chronotary command-line interface.

#![forbid(unsafe_code)]

fn main() {
    let mut args = std::env::args().skip(1);
    if let Some("--version" | "-V") = args.next().as_deref() {
        println!(
            "chronotary {} (tzdata {}; jiff 1.1.0; tz-rs 0.7.3; commit dev)",
            env!("CARGO_PKG_VERSION"),
            jiff_tzdb::VERSION
        );
    } else {
        eprintln!("chronotary: command skeleton only; try --version");
        std::process::exit(64);
    }
}
