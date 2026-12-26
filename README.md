<div align="center">
  <h1>
    <img width="64" height="64" valign="middle" alt="Logo Rustmius" src="https://raw.githubusercontent.com/Cleboost/Rustmius/refs/heads/master/packages/rustmius.svg" />&nbsp;&nbsp;Rustmius
  </h1>
  <br />
  <img width="1277" height="801" alt="image" src="https://github.com/user-attachments/assets/5a2c72e3-585a-4293-b838-9744e04ecdcc" />
</div>

---

## ✨ Features

- **Native Pure-Rust SSH (`russh`)**: Supports SSH Agent (`SSH_AUTH_SOCK` & `~/.bitwarden-ssh-agent.sock`), private keys, password auth, and automatic remote OS detection with vector distro badges.
- **High-Performance Terminal (`alacritty_terminal`)**: Full 256-color/truecolor ANSI rendering, mouse selection, smart `Ctrl+C`/Paste, copy-on-select, bright-bold, customizable font size, and native vector Unicode Braille rendering (for `btop` and TUI graphs).
- **Host Manager & `~/.ssh/config` Discovery**: Grid & list views, sorting, quick-connect bar (`ssh user@host -p 2222`), and one-click import of unimported hosts detected from `~/.ssh/config`.
- **End-to-End Encrypted Sync Vault (GitHub Gist)**: Optionally sync your hosts across machines via a private GitHub Gist (`rustmius-vault.enc`) encrypted locally with **AES-256-GCM + Argon2id**, conflict-free merging with deletion tombstones, and optional auto-unlock on startup.
- **Encrypted Local Vault**: Hosts, passwords and keys are stored in `vault.enc` (AES-256-GCM). The key lives in the system keyring, or comes from a master password when there is none.
- **Jump Hosts**: Connect through saved hosts, `ProxyJump` in `~/.ssh/config`, or `-J` in quick connect.
- **Port Forwarding**: Saved local (`-L`), remote (`-R`) and SOCKS5 (`-D`) tunnels.
- **Snippets**: Saved commands to insert or run in a terminal.
- **Import from Termius**: Hosts, keys, tunnels and snippets. See [tools/termius](tools/termius/README.md).
- **Android App (experimental)**: See [android](android/README.md).
- **Multilingual UI**: Built-in English, French and Spanish, selectable in Settings → General.

---

## ⚡ Benchmarks (vs Termius)

Measured on Linux (`AMD Ryzen 7 5800H`, NixOS, Wayland) — Rustmius `3.3.0` vs Termius `9.43.1`:

| Metric | Rustmius | Termius | Improvement |
| :--- | ---: | ---: | :--- |
| **Disk size** | 17.57 MB (1 file) | 436.49 MB (185 files) | **24.8× smaller** |
| **Processes** | 1 | 11 | **11× fewer** |
| **Idle RAM (PSS)** | 113.62 MB | 601.07 MB | **5.3× lower** |
| **Idle CPU** | 1.63 % | 67.47 % | **41.4× lower** |
| **10 SSH tabs RAM (PSS)** | 447.05 MB | 787.94 MB | **1.8× lower** |
| **10 SSH tabs CPU** | 4.69 % | 36.05 % | **7.7× lower** |

See full charts and history in [bench/results/HISTORY.md](bench/results/HISTORY.md) or reproduce them with [bench/README.md](bench/README.md).

---

## 📦 Installation

### Arch Linux (AUR)

Install the pre-built binary package from the AUR:

```bash
yay -S rustmius-bin
# or
paru -S rustmius-bin
```

### Nix / NixOS (Flakes)

Run directly without installing:

```bash
nix run github:Cleboost/Rustmius/cachix
```

Or add it to your NixOS / Home Manager `flake.nix` (using the `cachix` branch ensures the latest commit is already built and cached on Cachix):

```nix
inputs.rustmius.url = "github:Cleboost/Rustmius/cachix";
# Or pin a specific release tag:
# inputs.rustmius.url = "github:Cleboost/Rustmius/v3.1.0";
```

Then add `inputs.rustmius.packages.${pkgs.system}.default` to `environment.systemPackages` (NixOS) or `home.packages` (Home Manager).

### Standalone Binary

Download the latest Linux binary from [GitHub Releases](https://github.com/Cleboost/Rustmius/releases), make it executable, and run it:

```bash
chmod +x rustmius
./rustmius
```

---

## 🚀 Building from Source

### NixOS / Nix Flakes (recommended)

```bash
git clone https://github.com/Cleboost/Rustmius.git
cd Rustmius
nix develop path:. --command cargo run --release
```

### Standard Linux (Cargo)

Ensure OpenGL / Wayland / X11 development libraries are installed (`libxkbcommon`, `wayland`, `libGL`, `libx11`, `libxcursor`, `libxrandr`, `libxi`), then:

```bash
cargo build --release
./target/release/rustmius
```

### macOS

With the Xcode command line tools and [Rust](https://rustup.rs) installed, this builds Rustmius and puts it in `/Applications`:

```bash
./packages/macos/install.sh
```

After each update macOS may ask again for access to the saved vault key. Choose **Always Allow**.

### Keyboard Shortcuts

| Action | macOS | Linux / Windows |
|---|---|---|
| Find a host or connect | `Cmd+K` or `Cmd+T` | `Ctrl+Shift+K` or `Ctrl+Shift+T` |
| Close the session | `Cmd+W` | `Ctrl+Shift+W` |
| Find text in the terminal | `Cmd+F` | `Ctrl+Shift+F` |
| Split the screen with another session, or undo it | `Cmd+D` | `Ctrl+Shift+D` |
| Go to a tab by position | `Cmd+1`…`Cmd+9` | `Ctrl+1`…`Ctrl+9` |
| Copy the selection | `Cmd+C` | `Ctrl+Shift+C` |
| Select and copy in programs that use the mouse (tmux, vim, Claude Code) | `Shift`+drag | `Shift`+drag |

### Running Tests

```bash
cargo test --workspace
```

---

## 🏗️ Architecture

- `crates/rustmius-core/`: Everything independent of the interface, shared by desktop and Android: async SSH client (`russh` + `tokio`), SFTP, tunnels, terminal state (`alacritty_terminal`), encrypted vault, `~/.ssh/config` parser and Gist sync.
- `crates/rustmius-mobile/`: Kotlin bindings to the core (`uniffi`).
- `android/`: Android app (Kotlin, Jetpack Compose).
- `src/core/`: Desktop-only serial, multiplayer and IPC.
- `src/ui/`: Custom frameless Termius-inspired `egui` interface with Inter typography and Phosphor icons.
- `src/i18n.rs`: Compile-time checked English & French localization tables.

## 🗺️ Roadmap & Contributing

- See [ROADMAP.md](ROADMAP.md) for the project vision, planned features, and future ideas.
- See [CONTRIBUTING.md](CONTRIBUTING.md) if you'd like to contribute to Rustmius.

## 📄 License

Licensed under **AGPL-3.0-or-later**. See [LICENSE](LICENSE).
