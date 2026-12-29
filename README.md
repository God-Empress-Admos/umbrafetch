# umbrafetch

Biased system info fetcher written in Rust.

Prints a system information panel for one stack: CachyOS with the Noctalia
desktop shell, the Umbriel Wayland compositor, and Noctalia Greeter. Block
accents follow the active Noctalia color scheme.

![Example output](example_output.png)

## Dependencies

Statically linked; no library dependencies.

### Hard

- **x86-64-v4 CPU** — AVX-512 (AMD Zen 4+, Intel Ice Lake+); older CPUs SIGILL.

### Soft

Optional; affected rows are omitted or degraded without them.

- **pacman database** — `/var/lib/pacman/local` (Arch/CachyOS); package counts and versions.
- **pci.ids** — `/usr/share/pci.ids` or `/usr/share/hwdata/pci.ids`; GPU names.
- **Nerd Font**

## Build

- **Rust toolchain** — cargo + rustc.
- **glibc static libraries** — `/usr/lib/libc.a`, for the static link.

```sh
cargo build --release
```

The binary lands at `target/release/umbrafetch`.

## Usage

```
umbrafetch [OPTIONS]
```

- `--aur` — include the AUR package count (runs `pacman -Qm`, ~200 ms).
- `-V`, `--version` — print version and exit.
- `-h`, `--help` — print help and exit.

Full documentation: `man/umbrafetch.1`.

## License

GPL-3.0-only. See [LICENSE](LICENSE).
