# Contributing to Rustmius

Thanks for your interest in contributing to **Rustmius**! Whether you are fixing a bug, improving documentation, or proposing a DevOps feature, your help is welcome.

Before opening a large Pull Request, please read the [ROADMAP.md](ROADMAP.md) to make sure your contribution aligns with the project's direction.

---

## How to Contribute

### 1. Discuss Before Building Big Features

For small bug fixes, typos, or minor UI tweaks, feel free to open a PR directly.

For new features, architectural changes, or workflow changes:
- **Open an issue first** describing the problem you're solving and the proposed approach.
- This helps us align on design and scope before you spend time writing code.

### 2. Local Development Setup

#### Standard Linux (Cargo)
Ensure OpenGL / Wayland / X11 development libraries are installed (`libxkbcommon`, `wayland`, `libGL`, `libx11`, `libxcursor`, `libxrandr`, `libxi`), then:
```bash
git clone https://github.com/Cleboost/Rustmius.git
cd Rustmius
cargo run
```

#### Nix / NixOS (optional)
If you use Nix with flakes enabled, you can use the provided dev shell:
```bash
nix develop path:. --command cargo run
```

### 3. Code Structure

- `src/core/`: Async SSH client (`russh` + `tokio`) and terminal emulator state (`alacritty_terminal`)
- `src/storage/`: Local vault & settings persistence, `~/.ssh/config` parser, and E2E encrypted GitHub Gist sync
- `src/ui/`: Custom `egui` interface
- `src/i18n.rs`: Compile-time checked English & French localization tables

### 4. Checks Before Submitting a PR

Please make sure your changes build cleanly and pass tests:

```bash
cargo test
```

If you add user-facing strings, add both **English** and **French** entries in `src/i18n.rs`.

### 5. Pull Request Guidelines

- Keep PRs focused on a single feature or fix.
- Explain **what** changed and **why** in the PR description.
- For UI changes, include a screenshot if possible.
- Respect the project's local-first, account-free philosophy (no mandatory external services).

---

## License

By contributing to Rustmius, you agree that your contributions will be licensed under **AGPL-3.0-or-later**. See [LICENSE](LICENSE).
