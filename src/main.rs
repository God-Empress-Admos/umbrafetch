mod cli;
mod color;
mod detect;
mod render;
mod theme;

/// Fails closed: an unreadable status counts as root.
fn is_root() -> bool {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return true;
    };
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|rest| rest.split_whitespace().nth(1))
        .is_some_and(|uid| uid == "0")
}

fn main() {
    let opts = cli::parse();

    if opts.help {
        print!("{}", cli::help());
        return;
    }
    if opts.version {
        println!("umbrafetch {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    // --aur spawns pacman; skipped if root.
    let root = is_root();
    if root {
        eprintln!("umbrafetch: skipping --aur (ran as root or uid unverifiable)");
    }
    detect::set_aur(opts.aur && !root);
    let results = detect::collect();
    print!("{}", render::render(&results));
}
