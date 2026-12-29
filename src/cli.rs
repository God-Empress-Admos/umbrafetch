//! CLI options (flags only).

pub struct Opts {
    pub aur: bool,
    pub version: bool,
    pub help: bool,
}

const HELP: &str = "\
umbrafetch — Noctalia / Umbriel Wayland system fetch for CachyOS

Usage: umbrafetch [OPTIONS]

Options:
      --aur            Include the AUR package count (runs pacman -Qm, ~200ms)
  -V, --version        Print version and exit
  -h, --help           Print this help and exit
";

pub fn parse() -> Opts {
    let mut opts = Opts { aur: false, version: false, help: false };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--aur" => opts.aur = true,
            "--version" | "-V" => opts.version = true,
            "--help" | "-h" => opts.help = true,
            other => {
                eprintln!("umbrafetch: unknown option '{other}' (try --help)");
                std::process::exit(2);
            }
        }
    }
    opts
}

pub fn help() -> &'static str {
    HELP
}