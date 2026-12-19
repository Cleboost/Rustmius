# Rustmius Roadmap

Rustmius aims to be a fast, native, open-source SSH client and server management tool written in pure Rust - with **no account requirement** and full local control over your data.

## Vision

1. **Phase 1: Core Termius Parity (Open Source & Account-Free)**
   Build a faithful, rock-solid equivalent of Termius with all essential features, running locally without mandatory cloud accounts.
2. **Phase 2: Built-in DevOps & Server Management**
   Go beyond a classic SSH client by integrating graphical tools to monitor and manage servers directly from Rustmius without having to type repetitive commands.

---

## Phase 1: Core SSH Client Parity

Already implemented:
- Native pure-Rust SSH client (`russh`) with SSH Agent, private key, and password authentication
- SSH host key verification (`~/.ssh/known_hosts` / TOFU prompt)
- High-performance terminal (`alacritty_terminal`) with truecolor ANSI, mouse selection, copy-on-select, and Braille rendering
- Host Manager (grid & list views, sorting, quick-connect, `~/.ssh/config` discovery & import)
- SFTP file browser & transfer manager
- Keychain (centralized SSH keys, passwords, and identities)
- Optional E2E-encrypted sync via private GitHub Gist (AES-256-GCM + Argon2id)
- English & French UI localization

Planned for 3.x:
- Snippets (reusable commands and quick execution)
- Host grouping, tags, and custom reordering (partially implemented)
- Port forwarding / SSH tunnels

---

## Phase 2: DevOps & Server Management

Once the core SSH client experience is solid, Rustmius will expand into everyday server administration:

- **Resource Monitoring UI**: Real-time graphical overview of server health (CPU, RAM, disk, network, etc.) directly inside the app.
- **Docker Management GUI**: View running and stopped containers, restart, stop, remove, and create new containers without typing CLI commands.
- **More Server Management Tools**: Additional quality-of-life features to simplify daily sysadmin and DevOps workflows (logs, services, quick actions, etc.).

---

## Ideas Under Exploration

Potential future directions we may explore:

- **AI Command Completion**: Optional AI-assisted command completion directly in the terminal (e.g. GitHub Copilot or other providers) to help write and autocomplete commands faster.
- **MCP Server Integration**: Expose selected Rustmius features (such as deploying a Docker container through Rustmius) via MCP so AI assistants can trigger actions safely without needing direct SSH access.

---

## Non-Goals

- Requiring a proprietary cloud account or vendor lock-in.
- Replacing the terminal for power users. GUI tools should complement, not get in the way of, a fast native terminal.

---

## Feedback & Direction

Priorities are shaped by real-world usage. If you have a pain point or a feature idea, please open an issue to discuss how it fits into the roadmap before starting a large PR.
