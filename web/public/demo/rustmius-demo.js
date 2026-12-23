/*
 * Rustmius interactive demo: a rebuilt Rustmius window that plays by itself and
 * hands over control on click. No dependency. One clock drives every animation, so
 * the same code runs live on the site and frame by frame for the film export.
 */
(() => {
  "use strict";

  /* ------------------------------------------------------------------ clock */

  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  const ease = {
    linear: (p) => p,
    out: (p) => 1 - Math.pow(1 - p, 4),
    in: (p) => p * p * p,
    io: (p) => (p < 0.5 ? 8 * p ** 4 : 1 - 8 * (1 - p) ** 4),
    spring: (p) => (p >= 1 ? 1 : 1 - Math.exp(-6.2 * p) * Math.cos(9.5 * p)),
  };

  class Clock {
    constructor() {
      this.now = 0;
      this.tasks = new Set();
      this.loops = new Set();
      this.instant = false;
    }
    scope() {
      return { alive: true };
    }
    /* A cancelled scope jumps its tweens to the end and never resumes its script. */
    cancel(scope) {
      if (!scope || !scope.alive) return;
      scope.alive = false;
      for (const task of [...this.tasks]) {
        if (task.scope !== scope) continue;
        this.tasks.delete(task);
        if (task.fn) task.fn(1);
      }
    }
    tween(ms, fn, curve = ease.out, scope = null) {
      return new Promise((done) => {
        if (scope && !scope.alive) return;
        if (this.instant && fn) ms = 0;
        if (fn) fn(curve(0));
        this.tasks.add({ start: this.now, ms, fn: fn && ((p) => fn(curve(p))), done, scope });
      });
    }
    wait(ms, scope) {
      return this.tween(ms, null, null, scope);
    }
    tick(dt) {
      this.now += dt;
      for (const loop of [...this.loops]) loop(this.now);
      for (const task of [...this.tasks]) {
        const p = task.ms ? clamp((this.now - task.start) / task.ms, 0, 1) : 1;
        if (task.fn) task.fn(p);
        if (p === 1) {
          this.tasks.delete(task);
          task.done();
        }
      }
    }
  }

  /* -------------------------------------------------------------------- dom */

  const BASE = document.currentScript ? new URL(".", document.currentScript.src).href : "";
  const G = {
    menu: "ec42", bell: "ea35", minus: "eaf2", square: "eb2c", x: "eb55", plus: "eb0b", down: "ea5f",
    server: "eb1f", key: "eac7", cloudOff: "ea79", search: "eb1c", file: "eaa4", term: "ebef", lock: "ed58",
    plug: "ebd9", vault: "f763", folder: "f749", globe: "101c7", pencil: "101cf", grid: "fe1c", tag: "ff02", cal: "fb27",
  };

  const h = (parent, cls, css, text, tag = "div") => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (tag === "button") node.type = "button";
    for (const key in css) node.style[key] = typeof css[key] === "number" ? `${css[key]}px` : css[key];
    if (text != null) node.textContent = text;
    if (parent) parent.appendChild(node);
    return node;
  };
  const text = (parent, x, y, value, size, cls = "", color) => {
    const node = h(parent, `t ${cls}`, { left: x, top: y, fontSize: size }, value);
    if (color) node.style.color = color;
    return node;
  };
  const icon = (parent, x, y, name, size, color, fill) => {
    const node = h(parent, fill ? "f" : "i", { left: x, top: y, fontSize: size }, String.fromCodePoint(parseInt(G[name], 16)));
    node.setAttribute("aria-hidden", "true");
    if (color) node.style.color = color;
    return node;
  };
  const osTile = (parent, x, y, size, os, cls = "") =>
    h(parent, `rm-os ${cls}`, {
      left: x, top: y, width: size, height: size, borderRadius: size > 24 ? 8 : 4,
      backgroundImage: `url("${BASE}assets/os/${os}.svg")`,
    });

  const CELL = 8.43; /* width of one terminal column at 14 px */

  /* ------------------------------------------------------------------- data */

  /* Documentation addresses (RFC 5737) and made-up fingerprints. */
  const HOSTS = [
    ["web-prod", "debian", "deploy", "203.0.113.10", "SHA256:p3Zt0vJc8Lr5QyXn2uKf7WbM1sHgD9aEoT4iRk6VxNw"],
    ["db-primary", "ubuntu", "postgres", "203.0.113.14", "SHA256:h8Rw2mTq6YbC4nLx9VsKe0JuP7gDf3aZoI5tEk1WcMy"],
    ["edge-alpine", "alpine", "root", "203.0.113.22", "SHA256:c5Nx7kGv1QpH9wEr3ZtYb6LmS0uJd8fAoK2iTa4XgRs"],
    ["build-arch", "archlinux", "ci", "203.0.113.31", "SHA256:u1Fb9sDk4WzM6eXq0RhVn8GyC3tLp7jAoE5iKw2TcPs"],
    ["nixos-lab", "nixos", "admin", "203.0.113.40", "SHA256:y6Lc3gPw8TnR1vJd5XkZq9BhS2uMf0eAoW7iYa4EtGs"],
    ["backup-fedora", "fedora", "backup", "203.0.113.52", "SHA256:d9Vk0rHs5ExF7mUy2NwJt4QbZ8cLg1pAoX6iTe3RfKs"],
  ].map(([label, os, user, ip, print]) => ({ label, os, user, ip, print, known: false }));

  const LOCAL = [
    ["dist", "drwxr-xr-x", "12/23/2026, 9:12 PM", "--", "folder"],
    ["deploy.sh", "-rwxr-xr-x", "12/22/2026, 6:40 PM", "1.24 KB", "sh"],
    ["index.html", "-rw-r--r--", "12/23/2026, 9:10 PM", "8.31 KB", "html"],
    ["nginx.conf", "-rw-r--r--", "12/20/2026, 2:05 PM", "2.07 KB", "conf"],
    ["release.tar.gz", "-rw-r--r--", "12/23/2026, 9:14 PM", "18.42 MB", "gz"],
    ["styles.css", "-rw-r--r--", "12/23/2026, 9:08 PM", "14.90 KB", "css"],
  ];
  const REMOTE = [
    ["logs", "drwxr-xr-x", "12/23/2026, 8:00 PM", "--", "folder"],
    ["releases", "drwxr-xr-x", "12/21/2026, 7:32 PM", "--", "folder"],
    ["docker-compose.yml", "-rw-r--r--", "12/19/2026, 4:18 PM", "1.62 KB", "yml"],
    ["nginx.conf", "-rw-r--r--", "12/19/2026, 4:18 PM", "2.01 KB", "conf"],
  ];

  const BLUE = "#61afef", GREEN = "#3fb68b", RED = "#f07178", DIM = "#8b93a3";
  const COMMANDS = ["btop", "cat", "clear", "date", "exit", "free", "help", "history", "hostname", "tail", "uname", "uptime", "whoami"];
  const file = (name, size, perms = "-rw-r--r--") => [name, perms, size];
  const dir = (name) => [name, "drwxr-xr-x", 4096];
  const DIRS = {
    logs: [file("access.log", 4816203), file("error.log", 1184)],
    releases: [file("2026-12-19.tar.gz", 19284411), file("2026-12-21.tar.gz", 19301977)],
  };
  const bash = (name) => `-bash: ${name}: command not found`;
  const SYSTEMS = {
    debian: { kernel: "6.1.0-28-amd64", files: [], unknown: bash, ps: [["root", 1, "0.0", "0.0", "/sbin/init"], ["root", 612, "0.0", "0.0", "nginx: master process /usr/sbin/nginx"], ["www-data", 613, "0.3", "0.0", "nginx: worker process"], ["www-data", 614, "0.2", "0.0", "nginx: worker process"], ["redis", 640, "0.1", "0.0", "/usr/bin/redis-server 127.0.0.1:6379"], ["deploy", 702, "9.6", "0.2", "node server.js"]] },
    ubuntu: { kernel: "6.8.0-51-generic", files: [dir("backups"), file("pg_hba.conf", 5312), file("vacuum.sh", 312, "-rwxr-xr-x")], unknown: (name) => `${name}: command not found`, ps: [["root", 1, "0.0", "0.0", "/sbin/init"], ["postgres", 881, "0.4", "1.9", "/usr/lib/postgresql/16/bin/postgres -D /var/lib/postgresql/16/main"], ["postgres", 903, "0.0", "0.2", "postgres: 16/main: checkpointer"], ["postgres", 906, "0.0", "0.1", "postgres: 16/main: walwriter"]] },
    alpine: { kernel: "6.12.6-0-lts", files: [dir("certs"), file("haproxy.cfg", 1844)], unknown: (name) => `-ash: ${name}: not found`, ps: [["root", 1, "0.0", "0.0", "/sbin/init"], ["haproxy", 2214, "1.2", "0.1", "haproxy -f /etc/haproxy/haproxy.cfg"]] },
    archlinux: { kernel: "6.12.6-arch1-1", files: [file("PKGBUILD", 1096), dir("src")], unknown: (name) => `bash: ${name}: command not found`, ps: [["root", 1, "0.0", "0.0", "/sbin/init"], ["ci", 4410, "88.0", "3.1", "cargo build --release"]] },
    nixos: { kernel: "6.6.68", files: [file("configuration.nix", 2210), file("flake.nix", 640)], unknown: (name) => `${name}: command not found`, ps: [["root", 1, "0.0", "0.0", "/run/current-system/systemd/lib/systemd/systemd"]] },
    fedora: { kernel: "6.12.6-200.fc41.x86_64", files: [file("borg.sh", 498, "-rwxr-xr-x"), dir("snapshots")], unknown: (name) => `bash: ${name}: command not found...`, ps: [["root", 1, "0.0", "0.0", "/usr/lib/systemd/systemd"], ["backup", 3120, "4.1", "0.4", "borg create ::2026-12-23 /srv"]] },
  };
  const TEXT = {
    "nginx.conf": ["server {", "    listen 443 ssl;", "    server_name example.com;", "    root /var/www/site;", "", "    location /api/ {", "        proxy_pass http://127.0.0.1:3000;", "    }", "}"],
    "docker-compose.yml": ["services:", "  cache:", "    image: redis:7", "    restart: unless-stopped", "    ports: [\"127.0.0.1:6379:6379\"]"],
    "error.log": ["2026/12/23 06:25:01 [notice] 612#612: signal process started"],
    "deploy.sh": ["#!/bin/bash", "set -e", "tar xzf release.tar.gz -C /var/www/site", "sudo systemctl reload nginx"],
    "haproxy.cfg": ["frontend https", "    bind :443 ssl crt /root/certs", "    default_backend web", "", "backend web", "    server web-prod 203.0.113.10:443 check ssl verify required"],
    "configuration.nix": ["{ pkgs, ... }: {", "  services.openssh.enable = true;", "  environment.systemPackages = [ pkgs.git pkgs.htop ];", "  system.stateVersion = \"24.11\";", "}"],
    "flake.nix": ["{", "  inputs.nixpkgs.url = \"github:NixOS/nixpkgs/nixos-24.11\";", "}"],
    "borg.sh": ["#!/bin/bash", "borg create --stats ::$(date +%F) /srv", "borg prune --keep-daily 7 --keep-weekly 4"],
    "pg_hba.conf": ["local   all   postgres                  peer", "host    all   all   203.0.113.0/24     scram-sha-256"],
    "vacuum.sh": ["#!/bin/bash", "psql -c 'VACUUM ANALYZE;'"],
    "PKGBUILD": ["pkgname=rustmius", "pkgver=3.3.0", "pkgrel=1", "arch=('x86_64')", "license=('AGPL-3.0-or-later')"],
  };
  const REQUESTS = [
    ["GET /", 200, 6120], ["GET /api/orders?page=2", 200, 1840], ["GET /assets/app.3f9c1.js", 200, 48210], ["GET /assets/site.css", 304, 0],
    ["POST /api/session", 201, 210], ["GET /api/stock?sku=TR-204", 200, 96], ["GET /pricing", 200, 5210], ["GET /api/orders/8841", 200, 612],
    ["GET /favicon.ico", 200, 1150], ["GET /wp-login.php", 404, 153], ["GET /api/health", 200, 15], ["PUT /api/cart/771", 200, 330],
  ];
  const AGENTS = ["Firefox/133.0", "Safari/604.1", "Chrome/131.0.0.0", "curl/8.9.1", "Edg/131.0.0.0"];

  /* ------------------------------------------------------------------- demo */

  class RustmiusDemo {
    constructor(frame, options = {}) {
      this.frame = frame;
      this.clock = options.clock || new Clock();
      this.film = Boolean(options.film);
      this.onMode = options.onMode || (() => {});
      this.onChapter = options.onChapter || (() => {});
      this.mode = "idle";
      this.script = null;
      this.camera = { x: 500, y: 320, z: 1 };
      this.pointer = { x: 760, y: 660 };
      this.build();
      this.reset();
    }

    /* ------------------------------------------------------------- building */

    build() {
      this.frame.classList.add("rm-frame");
      if (this.film) this.frame.classList.add("rm-film");
      this.cam = h(this.frame, "rm-cam");
      this.ring = h(null, "rm-ring");
      this.ptr = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      this.ptr.setAttribute("class", "rm-ptr");
      this.ptr.setAttribute("viewBox", "0 0 26 30");
      this.ptr.innerHTML = '<path d="M2 2v21.5l5.6-5.1 3.8 8.8 4.2-1.8-3.8-8.6h7.6Z" fill="#14171f" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/>';
      const measure = () => {
        this.scale = this.frame.clientWidth / 1000 || 1;
        this.applyCamera();
      };
      this.sizer = new ResizeObserver(measure);
      this.sizer.observe(this.frame);
      this.measure = measure;
    }

    reset() {
      this.clock.cancel(this.appScope);
      this.appScope = this.clock.scope();
      this.clock.loops.delete(this.loop);
      HOSTS.forEach((host) => (host.known = false));
      this.born = this.clock.now;
      this.sessions = [];
      this.remote = REMOTE.slice();
      this.modal = null;
      this.busy = false;
      if (this.app) this.app.remove();
      this.app = h(null, "rm-app");
      this.cam.replaceChildren(this.app, this.ring, this.ptr);
      this.buildBar();
      this.buildVaults();
      this.buildSftp();
      this.show("vaults");
      this.measure();
      this.showPointer(this.mode === "auto" || this.film);
      this.loop = (now) => this.frameLoop(now);
      this.clock.loops.add(this.loop);
    }

    buildBar() {
      const bar = h(this.app, "rm-bar");
      icon(bar, 22, 24, "menu", 16, "#9aa0ac");
      this.tabs = {};
      const tab = (id, x, w, glyph, label) => {
        const b = h(bar, "rm-tab", { left: x, width: w }, null, "button");
        icon(b, 14.5, 15, glyph, 15, null, true);
        text(b, 31, 15, label, 13);
        b.onclick = () => this.show(id);
        this.tabs[id] = b;
        return b;
      };
      icon(tab("vaults", 41, 142, "vault", "Vaults"), 127.5, 15, "cloudOff", 14);
      tab("sftp", 187, 79, "folder", "SFTP");
      this.plus = icon(bar, 289, 24, "plus", 15, "#676a79");
      icon(bar, 873, 24, "bell", 15, "#9aa0ac");
      icon(bar, 909, 24, "minus", 14, "#9aa0ac");
      icon(bar, 945, 24, "square", 13, "#9aa0ac");
      icon(bar, 981, 24, "x", 14, "#9aa0ac");
      this.bar = bar;
    }

    buildVaults() {
      const view = h(this.app, "rm-view");
      const side = h(view, "rm-side");
      this.navs = {};
      this.pages = {};
      [["hosts", "server", "Hosts", false], ["keys", "key", "Keychain", false], ["known", "globe", "Known Hosts", true]].forEach(([id, glyph, label, fill], i) => {
        const nav = h(side, "rm-nav", { top: 12 + 45 * i }, null, "button");
        icon(nav, 18, 17, glyph, 16, "#1d252f", fill);
        text(nav, 39, 17, label, 13);
        nav.onclick = () => this.page(id);
        this.navs[id] = nav;
        this.pages[id] = h(view, "rm-page");
      });

      const hosts = this.pages.hosts;
      const head = h(hosts, "rm-head", { left: 0 });
      h(head, "", { left: 9, top: 8, width: 799, height: 38, borderRadius: 6, background: "rgba(0,0,0,.055)" });
      text(head, 22, 27, 'Type "ssh user@hostname -p port" to connect...', 13, "", "#7d878a");
      const connect = h(head, "", { left: 730, top: 14, width: 75, height: 26, borderRadius: 5, background: "rgba(0,0,0,.086)" });
      text(connect, 12, 13, "Connect", 12.5, "m", "#7c8789");
      h(head, "", { left: 13, top: 64.5, width: 106, height: 30, borderRadius: "6px 2px 2px 6px", background: "rgba(0,0,0,.08)" });
      h(head, "", { left: 121, top: 64.5, width: 30, height: 30, borderRadius: "2px 6px 6px 2px", background: "rgba(0,0,0,.08)" });
      icon(head, 27, 79.5, "plus", 15);
      text(head, 41, 79.5, "New host", 13, "s");
      icon(head, 136, 79.5, "down", 12);
      icon(head, 713, 79.5, "grid", 15, "#1d252f", true);
      icon(head, 751, 79.5, "tag", 15, "#1d252f", true);
      icon(head, 789, 79.5, "cal", 15, "#1d252f", true);
      text(hosts, 13, 132, "Hosts", 14, "s");
      this.cards = HOSTS.map((host, i) => {
        const card = h(hosts, "rm-card", { left: 13 + (i % 2) * 400, top: 155 + Math.floor(i / 2) * 76 }, null, "button");
        osTile(card, 10, 14, 36, host.os);
        text(card, 58, 24, host.label, 13, "m", "#24292e");
        text(card, 58, 41, `ssh, ${host.user}`, 11.5, "rm-muted");
        icon(card, 366, 32, "pencil", 15, "#1d252f", true).classList.add("p");
        card.setAttribute("aria-label", `Connect to ${host.label}`);
        card.onclick = () => this.connect(host);
        return card;
      });

      const keys = this.pages.keys;
      text(keys, 13, 30, "Keys", 14, "s");
      [["prod-deploy", "Type ED25519"], ["ci-runner", "Type ECDSA"]].forEach(([label, type], i) => {
        const card = h(keys, "rm-card", { left: 13 + i * 400, top: 53 });
        h(card, "", { left: 10, top: 14, width: 36, height: 36, borderRadius: 8, background: "#164e7a" });
        icon(card, 28, 32, "key", 19, "#fff");
        text(card, 58, 24, label, 13, "m", "#24292e");
        text(card, 58, 41, type, 11.5, "rm-muted");
      });
      this.page("hosts");
      this.views = { vaults: view };
    }

    page(id) {
      for (const key in this.pages) {
        this.pages[key].classList.toggle("on", key === id);
        this.navs[key].classList.toggle("on", key === id);
      }
      if (id !== "known") return;
      const page = this.pages.known;
      page.replaceChildren();
      text(page, 13, 30, "Known Hosts", 14, "s");
      const known = HOSTS.filter((host) => host.known);
      if (!known.length) text(page, 13, 64, "No host accepted yet. Connect to one to add it.", 13, "rm-muted");
      known.forEach((host, i) => {
        const card = h(page, "rm-card", { left: 13, top: 53 + i * 76, width: 788 });
        osTile(card, 10, 14, 36, host.os);
        text(card, 58, 24, `${host.ip}:22`, 13, "m");
        text(card, 58, 42, host.print, 11, "rm-muted").style.fontFamily = '"RM Mono"';
      });
    }

    buildSftp() {
      const view = h(this.app, "rm-view");
      this.views.sftp = view;
      this.panes = {};
      const pane = (side, title, crumbs) => {
        const p = h(view, `rm-pane ${side}`);
        h(p, "", { left: 0, top: 0, width: 500, height: 48, background: "rgba(255,255,255,.17)", borderBottom: "1px solid rgba(0,0,0,.063)" });
        if (side === "l") {
          h(p, "", { left: 14, top: 9, width: 30, height: 30, borderRadius: 7, background: "#164e7a" });
          icon(p, 29, 24, "term", 16, "#fff");
        } else osTile(p, 14, 9, 30, "debian");
        text(p, 54, 24, title, 13.5, "s");
        icon(p, 366, 24, "search", 13);
        text(p, 377, 24, "Filter", 12.5, "m");
        text(p, 428, 24, "Actions", 12.5, "m");
        icon(p, 480, 24, "down", 11, "#66727a");
        icon(p, 24, 67, "down", 13, "#7c8789").style.transform = "translate(-50%,-50%) rotate(90deg)";
        icon(p, 52, 67, "down", 13, "#7c8789").style.transform = "translate(-50%,-50%) rotate(-90deg)";
        let x = 74;
        crumbs.forEach((name, i) => {
          if (i) {
            icon(p, x + 4, 67, "down", 10, "#66727a").style.transform = "translate(-50%,-50%) rotate(-90deg)";
            x += 12;
          }
          icon(p, x + 10, 67, "folder", 14, "#41a5ee", true);
          text(p, x + 20, 67, name, 12.5);
          x += 32 + name.length * 6.8;
        });
        const cols = h(p, "", { left: 0, top: 86, width: 500, height: 30, background: "rgba(0,0,0,.04)", borderBottom: "1px solid rgba(0,0,0,.063)" });
        [["Name", 14], ["Date Modified", 234], ["Size", 362], ["Kind", 438]].forEach(([label, cx]) => {
          text(cols, cx, 15, label, 12, "m");
          if (cx > 14) h(cols, "", { left: cx - 14, top: 5, width: 1, height: 20, background: "rgba(0,0,0,.08)" });
        });
        const list = h(p, "", { left: 0, top: 116, width: 500, height: 476 });
        this.panes[side] = { el: p, list };
      };
      pane("l", "Local", ["home", "dev", "site"]);
      pane("r", "web-prod", ["home", "deploy"]);
      this.drop = h(this.panes.r.el, "rm-drop");
      text(this.drop, 0, 244, "Drop files here", 15, "s").style.cssText += "left:50%;transform:translate(-50%,-50%)";
      icon(this.drop, 238, 208, "down", 26);
      this.rows = {};
      this.fill("l", LOCAL);
      this.fill("r", this.remote);
    }

    fill(side, files) {
      const list = this.panes[side].list;
      list.replaceChildren();
      const up = h(list, "rm-row", { top: 0, height: 34 });
      icon(up, 24, 17, "folder", 19, "#41a5ee", true);
      text(up, 44, 17, "..", 13);
      files.forEach((file, i) => {
        const [name, perms, date, size, kind] = file;
        const folder = kind === "folder";
        const row = h(list, `rm-row ${folder ? "" : "file"} ${side}`, { top: 34 + i * 42 });
        const glyph = icon(row, 24, 21, folder ? "folder" : "file", folder ? 19 : 18, folder ? "#41a5ee" : "", folder);
        if (!folder) glyph.classList.add("rm-muted");
        text(row, 44, 14, name, 13);
        text(row, 44, 29, perms, 10.5, "rm-muted");
        text(row, 234, 21, date.replace(", ", ", "), 11.5, "rm-muted");
        text(row, 362, 21, size, 12, "rm-muted");
        text(row, 438, 21, kind, 12, "rm-muted");
        this.rows[`${side}:${name}`] = row;
        if (side === "l" && !folder) this.makeDraggable(row, file);
      });
    }

    /* ----------------------------------------------------------- navigation */

    show(id) {
      this.current = id;
      this.app.classList.toggle("rm-locked", Boolean(this.modal && this.modal.id === id));
      for (const key in this.views) this.views[key].classList.toggle("on", key === id);
      for (const key in this.tabs) this.tabs[key].classList.toggle("on", key === id);
    }

    layoutTabs() {
      let x = 270;
      for (const s of this.sessions) {
        s.tab.style.left = `${x}px`;
        x += s.tab.offsetWidth + 4;
      }
      this.plus.style.left = `${x + 19}px`;
    }

    close(session) {
      this.clock.cancel(session.scope);
      if (this.modal && this.modal.id === session.id) {
        this.modal = null;
        this.app.classList.remove("rm-locked");
      }
      this.sessions = this.sessions.filter((s) => s !== session);
      session.tab.remove();
      session.view.remove();
      delete this.tabs[session.id];
      delete this.views[session.id];
      this.layoutTabs();
      if (this.current === session.id) this.show("vaults");
    }

    /* ------------------------------------------------------------ sessions */

    async connect(host) {
      const open = this.sessions.find((s) => s.host === host);
      if (open) return this.show(open.id);
      if (this.sessions.length >= 4) this.close(this.sessions[0]);
      const id = `s-${host.label}`;
      const session = { id, host, scope: this.clock.scope(), history: [], at: 0, cwd: "", input: "", ready: false };
      const width = 66 + host.label.length * 7.3;
      const tab = h(this.bar, "rm-tab", { left: 270, width }, null, "button");
      osTile(tab, 7, 6, 18, host.os, "os");
      text(tab, 32, 15, host.label, 13);
      const x = h(tab, "x");
      icon(x, 10, 10, "x", 12, "#e8eaf0");
      tab.setAttribute("aria-label", host.label);
      tab.onclick = (event) => (x.contains(event.target) ? this.close(session) : this.show(id));
      session.tab = tab;
      session.view = h(this.app, "rm-view");
      this.sessions.push(session);
      this.tabs[id] = tab;
      this.views[id] = session.view;
      this.layoutTabs();
      this.show(id);
      const scope = session.scope;
      this.clock.tween(320, (p) => {
        tab.style.width = `${40 + (width - 40) * p}px`;
        this.layoutTabs();
      }, ease.out, scope);

      const c = h(session.view, "", { left: 300, top: 176, width: 400, height: 170 });
      osTile(c, 0, 0, 42, host.os);
      text(c, 56, 11, host.label, 15, "s");
      text(c, 56, 31, `SSH ${host.ip}:22`, 12.5, "rm-muted");
      h(c, "rm-btn", { left: 298, top: 3, width: 102, fontSize: 13 }, "Show logs");
      h(c, "", { left: 32, top: 88.5, width: 341, height: 3, background: "#434b5b" });
      session.spin = h(c, "", { left: -2.5, top: 69.5, width: 41, height: 41, borderRadius: "50%", background: "conic-gradient(#2496ee 0 72%, transparent 0)" });
      session.spin.style.mask = session.spin.style.webkitMask = "radial-gradient(circle, transparent 17.4px, #000 18px 20px, transparent 20.5px)";
      h(c, "", { left: 4, top: 76, width: 28, height: 28, borderRadius: "50%", background: "#2496ee" });
      icon(c, 18, 90, "plug", 15, "#fff");
      const end = h(c, "", { left: 373, top: 77, width: 26, height: 26, borderRadius: "50%", background: "#434b5b" });
      text(end, 6, 12.5, ">_", 11, "s", "#fff");

      this.clock.tween(260, (p) => (c.style.opacity = p), ease.out, scope);
      await this.clock.wait(700, scope);
      if (!host.known) {
        const ok = await this.verify(host, session);
        if (!ok) return this.close(session);
        host.known = ok === "add";
        await this.clock.wait(520, scope);
      }
      session.spin = null;
      this.openTerminal(session);
    }

    verify(host, session) {
      return new Promise((resolve) => {
        const layer = h(session.view, "", { left: 0, top: 0, width: 1000, height: 592 });
        const dim = h(layer, "rm-dim");
        const m = h(layer, "rm-modal", { top: 160 });
        m.setAttribute("role", "dialog");
        m.setAttribute("aria-label", "Unknown Host Key");
        icon(m, 23, 24, "lock", 18, "#2496ee");
        text(m, 42, 24, "Unknown Host Key", 14.5, "s");
        icon(m, 496, 24, "x", 14, "#66727a");
        h(m, "", { left: 0, top: 48, width: 520, height: 1, background: "rgba(0,0,0,.08)" });
        h(m, "rm-muted", { left: 20, top: 63, width: 480, fontSize: 12.5, lineHeight: "16px" }, "The authenticity of this host cannot be established yet. Verify the fingerprint before continuing.");
        const box = h(m, "", { left: 20, top: 108, width: 480, height: 90, borderRadius: 10, background: "rgba(255,255,255,.45)", border: "1px solid rgba(0,0,0,.07)" });
        text(box, 15, 21, "Host:", 12.5, "m rm-muted");
        text(box, 52, 21, `${host.ip}:22`, 13, "s");
        h(box, "rm-muted", { left: 166, top: 11, width: 80, height: 20, borderRadius: 5, background: "rgba(0,0,0,.055)", fontSize: 11, lineHeight: "20px", textAlign: "center" }, "ssh-ed25519");
        text(box, 15, 46, "SHA-256 Fingerprint", 11.5, "m rm-muted");
        text(box, 15, 69, host.print, 12).style.fontFamily = '"RM Mono"';
        const done = (value) => {
          if (this.modal !== api) return;
          this.modal = null;
          this.app.classList.remove("rm-locked");
          this.clock.tween(180, (p) => {
            layer.style.opacity = 1 - p;
            if (p === 1) layer.remove();
          }, ease.linear, session.scope);
          resolve(value);
        };
        const button = (x, w, label, value, cls = "") => {
          const b = h(m, `rm-btn ${cls}`, { left: x, top: 216, width: w, fontSize: 13 }, label, "button");
          b.onclick = () => done(value);
          return b;
        };
        button(20, 71, "Cancel", null);
        button(281, 97, "Allow once", "once");
        const add = button(386, 114, "Add new host", "add", "go");
        const api = (this.modal = { id: session.id, add, print: box, done });
        this.app.classList.toggle("rm-locked", this.current === session.id);
        this.clock.tween(420, (p) => {
          dim.style.opacity = clamp(p, 0, 1);
          m.style.opacity = clamp(p * 1.6, 0, 1);
          m.style.transform = `translateY(${18 * (1 - p)}px) scale(${0.96 + 0.04 * p})`;
        }, ease.spring, session.scope);
      });
    }

    openTerminal(session) {
      const { host } = session;
      const term = h(session.view, "rm-term");
      term.tabIndex = 0;
      term.setAttribute("role", "textbox");
      term.setAttribute("aria-label", `Demo terminal on ${host.label}. Type help.`);
      session.lines = h(term, "rm-lines");
      session.term = term;
      session.field = h(term, "rm-input", null, null, "input");
      session.field.setAttribute("aria-hidden", "true");
      session.field.tabIndex = -1;
      session.field.autocapitalize = "off";
      session.field.autocomplete = "off";
      term.addEventListener("click", () => {
        if (!matchMedia("(pointer: coarse)").matches) return;
        if (session.btop || session.tail) this.key(session, "^C"); /* a phone has no Ctrl+C */
        else session.field.focus({ preventScroll: true });
      });
      session.field.addEventListener("input", () => {
        for (const ch of session.field.value) this.key(session, ch);
        session.field.value = "";
      });
      term.addEventListener("keydown", (event) => {
        if (event.ctrlKey && event.key.toLowerCase() === "c") {
          event.preventDefault();
          return this.key(session, "^C");
        }
        if (event.ctrlKey || event.metaKey || event.altKey) return;
        if (event.target === session.field && event.key.length === 1) return;
        if (event.key.length === 1 || ["Enter", "Backspace", "ArrowUp", "ArrowDown"].includes(event.key) || (event.key === "Tab" && !event.shiftKey && session.input && !session.btop && !session.tail)) {
          event.preventDefault();
          event.stopPropagation();
          this.key(session, event.key);
        }
      });
      session.ready = true;
      this.print(session, this.banner(session));
      this.prompt(session);
      if (this.mode === "user") term.focus({ preventScroll: true });
    }

    /* ------------------------------------------------------------ demo shell */

    /* Demo time: every clock on screen (log, btop, date, uptime) reads the same one. */
    time() {
      const s = 21 * 3600 + 14 * 60 + 2 + Math.floor((this.clock.now - this.born) / 1000);
      return [s / 3600, (s / 60) % 60, s % 60].map((v) => String(Math.floor(v)).padStart(2, "0")).join(":");
    }

    uptime() {
      const s = 3 * 3600 + 7 * 60 + 41 + Math.floor((this.clock.now - this.born) / 1000);
      return [s / 3600, (s / 60) % 60, s % 60].map((v) => String(Math.floor(v)).padStart(2, "0")).join(":");
    }

    files(session) {
      if (session.cwd) return DIRS[session.cwd] || [];
      if (session.host.label !== "web-prod") return SYSTEMS[session.host.os].files;
      return this.remote.map(([name, perms, , size]) => [name, perms, size === "--" ? 4096 : Math.round(parseFloat(size) * (size.includes("MB") ? 1048576 : 1024))]);
    }

    banner(session) {
      const { os } = session.host;
      const last = "Wed Dec 23 18:32:10 2026 from 198.51.100.7";
      if (os === "debian") return ["Linux web-prod 6.1.0-28-amd64 #1 SMP PREEMPT_DYNAMIC Debian 6.1.119-1 x86_64", "", `Last login: ${last}`];
      if (os === "ubuntu") return ["Welcome to Ubuntu 24.04.1 LTS (GNU/Linux 6.8.0-51-generic x86_64)", "", " * Documentation:  https://help.ubuntu.com", "", `Last login: ${last}`];
      if (os === "alpine") return ["Welcome to Alpine!", "", "The Alpine Wiki contains a large amount of how-to guides and general", "information about administrating Alpine systems.", "See <https://wiki.alpinelinux.org/>.", ""];
      return [`Last login: ${last.replace(" 2026", "")}`];
    }

    ps1(session) {
      const { user, label, os } = session.host;
      const at = `${user}@${label}`;
      const dir = session.cwd ? `~/${session.cwd}` : "~";
      const base = session.cwd || "~";
      if (os === "ubuntu") return [[at, GREEN], ":", [dir, BLUE], "$ "];
      if (os === "alpine") return [`${label}:${dir}# `];
      if (os === "archlinux" || os === "fedora") return [`[${at} ${base}]$ `];
      if (os === "nixos") return [[`[${at}:${dir}]$ `, GREEN]];
      return [`${at}:${dir}$ `];
    }

    print(session, rows) {
      for (const runs of rows) this.runs(h(session.lines, ""), runs);
      this.trim(session);
    }

    runs(row, runs) {
      for (const run of [].concat(runs)) {
        const [value, color] = Array.isArray(run) ? run : [run];
        const span = h(row, "", null, value, "span");
        if (color) span.style.color = color;
      }
    }

    trim(session) {
      while (session.lines.children.length > 34) session.lines.firstChild.remove();
    }

    prompt(session) {
      const row = h(session.lines, "");
      this.runs(row, this.ps1(session));
      session.typed = h(row, "", null, "", "span");
      session.cursor = h(row, "rm-cur", null, "", "span");
      session.input = "";
      this.trim(session);
    }

    key(session, k) {
      if (!session.ready) return;
      if (session.btop) {
        if (k === "q" || k === "^C") this.stopBtop(session);
        return;
      }
      if (session.tail) {
        if (k === "Enter") this.print(session, [""]);
        if (k !== "^C") return;
        session.tail = null;
        this.print(session, ["^C"]);
        return this.prompt(session);
      }
      if (k === "Enter") return this.run(session, session.input);
      if (k === "Tab") this.complete(session);
      else if (k === "Backspace") session.input = session.input.slice(0, -1);
      else if (k === "ArrowUp" || k === "ArrowDown") {
        const step = k === "ArrowUp" ? -1 : 1;
        session.at = clamp(session.at + step, 0, session.history.length);
        session.input = session.history[session.at] || "";
      } else if (k === "^C") {
        session.typed.textContent += "^C";
        session.cursor.remove();
        return this.prompt(session);
      } else if (k.length === 1 && session.input.length < 80) session.input += k;
      session.typed.textContent = session.input;
    }

    complete(session) {
      const word = session.input.match(/\S*$/)[0];
      const slash = word.lastIndexOf("/") + 1;
      const inside = word.slice(0, slash - 1);
      const first = !/\s/.test(session.input);
      const pool = first ? COMMANDS.map((c) => [c, ""]) : slash ? DIRS[inside] || [] : this.files(session);
      const hits = pool.filter(([name]) => name.startsWith(word.slice(slash)));
      if (hits.length !== 1) return;
      const [name, perms] = hits[0];
      session.input += name.slice(word.length - slash) + (perms[0] === "d" ? "/" : " ");
    }

    run(session, line) {
      session.cursor.remove();
      const command = line.trim();
      if (command) session.history.push(command);
      session.at = session.history.length;
      const [name, ...args] = command.split(/\s+/);
      const { host } = session;
      const { os } = host;
      const system = SYSTEMS[os];
      const root = host.user === "root" ? "/root" : `/home/${host.user}`;
      const flags = args.filter((a) => a[0] === "-").join("");
      const path = (args.find((a) => a[0] !== "-") || "").replace(/^~\/|^\.\//, "").replace(/\/$/, "");
      const missing = (tool, what = path) => [`${tool}: ${what}: No such file or directory`];
      const exists = (p) => {
        const cut = p.lastIndexOf("/");
        const list = cut > 0 && host.label === "web-prod" ? DIRS[p.slice(0, cut)] || [] : this.files(session);
        return list.find(([n]) => n === p.slice(cut + 1));
      };
      const list = () => {
        const entry = path && exists(path);
        if (path && !entry) return missing("ls", `cannot access '${path}'`);
        const files = entry && entry[1][0] === "d" ? DIRS[path] || [] : entry ? [entry] : this.files(session);
        const paint = ([n, perms]) => (perms[0] === "d" ? [n, BLUE] : perms.includes("x") ? [n, GREEN] : /\.(gz|zip)$/.test(n) ? [n, RED] : n);
        if (!flags.includes("l")) return files.length ? [files.flatMap((f, i) => (i ? ["  ", paint(f)] : [paint(f)]))] : [];
        return files.map((f) => [`${f[1]} 1 ${host.user} ${host.user} ${String(f[2]).padStart(9)} Dec 23 21:14 `, paint(f)]);
      };
      const cat = () => {
        if (!path) return [];
        const entry = exists(path);
        if (!entry) return missing("cat");
        if (entry[1][0] === "d") return [`cat: ${path}: Is a directory`];
        if (/access\.log$/.test(path)) return Array.from({ length: 12 }, (_, i) => this.logLine(i));
        return TEXT[path.split("/").pop()] || (/\.gz$/.test(path) ? ["cat: binary file, not shown"] : [""]);
      };
      const out = {
        help: () => [
          [["Try  ", DIM], `ls -l   cat ${(this.files(session).find(([n]) => TEXT[n]) || ["file"])[0]}   free -h   df -h   uptime   ps aux   cd   exit`],
          ...(host.label === "web-prod" ? [[["Live ", DIM], "tail -f logs/access.log", ["   Ctrl+C stops it", DIM]], [["     ", DIM], "btop", ["                      q quits", DIM]]] : []),
          [["Tab completes names, the up arrow brings back a command.", DIM]],
        ],
        ls: list,
        ll: () => ((args.unshift("-l")), list()),
        cat,
        head: cat,
        tail: cat,
        pwd: () => [session.cwd ? `${root}/${session.cwd}` : root],
        whoami: () => [host.user],
        id: () => [host.user === "root" ? "uid=0(root) gid=0(root) groups=0(root)" : `uid=1000(${host.user}) gid=1000(${host.user}) groups=1000(${host.user})`],
        hostname: () => [host.label],
        uname: () => [flags.includes("a") ? `Linux ${host.label} ${system.kernel} x86_64 GNU/Linux` : flags.includes("r") ? system.kernel : "Linux"],
        uptime: () => [` ${this.time()} up 41 days,  ${this.uptime().slice(1, 5)},  1 user,  load average: 1.79, 1.86, 1.43`],
        date: () => [`Wed Dec 23 ${this.time()} UTC 2026`],
        echo: () => [args.join(" ")],
        history: () => session.history.map((c, i) => `${String(i + 1).padStart(5)}  ${c}`),
        free: () => ["               total        used        free      shared  buff/cache   available", "Mem:            31Gi        21Gi       3.3Gi       9.3Gi        16Gi       9.6Gi", "Swap:             0B          0B          0B"],
        df: () => ["Filesystem      Size  Used Avail Use% Mounted on", "/dev/vda1       158G   61G   91G  41% /", "tmpfs            16G     0   16G   0% /dev/shm"],
        ps: () => ["USER         PID %CPU %MEM COMMAND", ...system.ps.map(([user, pid, cpu, mem, cmd]) => `${user.padEnd(9)}${String(pid).padStart(7)} ${cpu.padStart(4)} ${mem.padStart(4)} ${cmd}`), `${host.user.padEnd(9)}  21877  0.0  0.0 ps aux`],
        sudo: () => [`[sudo] password for ${host.user}: `, "sudo: this is a demo, nothing to break here"],
        rm: () => ["rm: this is a demo, nothing is deleted"],
      };
      if (name === "clear") session.lines.replaceChildren();
      else if (name === "exit" || name === "logout") return this.close(session);
      else if (name === "cd") {
        const up = !path || path === "~" || path === "..";
        const entry = !up && exists(path);
        if (up) session.cwd = "";
        else if (entry && entry[1][0] === "d") session.cwd = path;
        else this.print(session, [entry ? `-bash: cd: ${path}: Not a directory` : `-bash: cd: ${path}: No such file or directory`]);
      } else if (name === "tail" && flags.includes("f") && /access\.log$/.test(path) && exists(path)) {
        this.print(session, Array.from({ length: 3 }, (_, i) => this.logLine(i)));
        session.tail = { count: 3, next: this.clock.now + 180 };
        return;
      } else if (name === "btop" && host.label === "web-prod" && window.RUSTMIUS_BTOP) return this.startBtop(session);
      else if (name) this.print(session, Object.hasOwn(out, name) ? out[name]() : [system.unknown(name)]);
      this.prompt(session);
    }

    /* Requests come in bursts, as on a real site. */
    logLine(n) {
      const r = (k) => ((Math.sin((n + 1) * 91.7 + k * 47.3) * 43758.5453) % 1 + 1) % 1;
      const [request, status, size] = REQUESTS[Math.floor(r(1) * REQUESTS.length)];
      const ip = `${r(2) < 0.5 ? "198.51.100" : "192.0.2"}.${3 + Math.floor(r(3) * 248)}`;
      return `${ip} - - [23/Dec/2026:${this.time()} +0000] "${request} HTTP/1.1" ${status} ${status === 304 ? 0 : size + Math.floor(r(4) * 40)} "-" "${AGENTS[Math.floor(r(5) * AGENTS.length)]}"`;
    }

    startBtop(session) {
      const { pal, frames } = window.RUSTMIUS_BTOP;
      const screen = h(session.term, "rm-lines");
      session.lines.style.visibility = "hidden";
      const rows = Array.from({ length: 34 }, () => h(screen, ""));
      const paint = (index) => {
        for (const key in frames[index]) {
          rows[key].replaceChildren(...frames[index][key].map(([fg, bg, bold, value]) => {
            const text = value.replace("@CLOCK@@", this.time()).replace("@UPTIME@", this.uptime());
            const span = h(null, "g", { width: [...text].length * CELL }, text, "span");
            if (fg >= 0) span.style.color = pal[fg];
            if (bg >= 0) span.style.background = pal[bg];
            if (bold) span.style.fontWeight = "600";
            return span;
          }));
        }
      };
      paint(0);
      session.btop = { screen, paint, start: this.clock.now, at: 0 };
    }

    stopBtop(session) {
      session.btop.screen.remove();
      session.btop = null;
      session.lines.style.visibility = "";
      this.prompt(session);
    }

    frameLoop(now) {
      for (const s of this.sessions) {
        if (this.current !== s.id) continue;
        if (s.spin && !this.clock.instant) s.spin.style.transform = `rotate(${(now * 0.24) % 360}deg)`;
        if (s.btop) {
          const next = Math.floor((now - s.btop.start) / 500) % window.RUSTMIUS_BTOP.frames.length;
          if (next !== s.btop.at) {
            if (next === 0) for (const row of s.btop.screen.children) row.replaceChildren();
            s.btop.at = next;
            s.btop.paint(next);
          }
        } else if (s.tail) {
          while (now >= s.tail.next) {
            this.print(s, [this.logLine(s.tail.count)]);
            s.tail.next += [40, 260, 90, 30, 420, 60, 150, 50, 340, 110][s.tail.count++ % 10];
          }
        } else if (s.cursor) s.cursor.style.opacity = now % 1100 < 620 ? 1 : 0.15;
      }
    }

    /* ----------------------------------------------------------------- sftp */

    makeDraggable(row, file) {
      row.addEventListener("pointerdown", (event) => {
        if (event.button || event.pointerType === "touch") return;
        event.preventDefault();
        const start = this.toLocal(event);
        const move = (e) => {
          const at = this.toLocal(e);
          if (!this.ghost && Math.hypot(at.x - start.x, at.y - start.y) < 5) return;
          this.dragTo(file, at);
        };
        const up = (e) => {
          window.removeEventListener("pointermove", move);
          window.removeEventListener("pointerup", up);
          window.removeEventListener("pointercancel", up);
          if (this.ghost) this.dropAt(file, this.toLocal(e));
          else this.select(row);
        };
        window.addEventListener("pointermove", move);
        window.addEventListener("pointerup", up);
        window.addEventListener("pointercancel", up);
      });
      /* On touch screens a tap sends the file: dragging would fight with scrolling. */
      row.addEventListener("click", (event) => {
        if (event.pointerType === "touch") this.transfer(file);
      });
    }

    select(row) {
      this.panes.l.list.querySelectorAll(".sel").forEach((r) => r.classList.remove("sel"));
      row.classList.add("sel");
    }

    dragTo(file, at) {
      if (!this.ghost) {
        this.select(this.rows[`l:${file[0]}`]);
        this.ghost = h(this.app, "rm-ghost");
        icon(this.ghost, 18, 19, "file", 16);
        text(this.ghost, 34, 19, file[0], 13, "m");
        this.drop.style.visibility = "visible";
      }
      this.ghost.style.left = `${at.x + 12}px`;
      this.ghost.style.top = `${at.y + 12}px`;
      this.drop.style.background = `rgba(232,238,241,${at.x > 500 ? 0.94 : 0.8})`;
    }

    dropAt(file, at) {
      if (this.ghost) this.ghost.remove();
      this.ghost = null;
      this.drop.style.visibility = "hidden";
      if (at.x > 500 && at.x < 1000 && at.y > 48 && at.y < 640) return this.transfer(file);
      return Promise.resolve();
    }

    async transfer(file) {
      if (this.busy) return;
      this.busy = true;
      const scope = this.appScope;
      const bar = h(this.views.sftp, "rm-xfer");
      text(bar, 14, 18, `↑ ${file[0]}`, 12.5, "m");
      const [amount, unit] = file[3].split(" ");
      const stats = text(bar, 0, 18, "", 12, "rm-muted");
      stats.style.cssText += "left:auto;right:234px;font-variant-numeric:tabular-nums";
      h(bar, "", { left: 776, top: 14, width: 180, height: 8, borderRadius: 4, background: "rgba(0,0,0,.086)" });
      const fill = h(bar, "", { left: 776, top: 14, width: 6, height: 8, borderRadius: 4, background: "#2496ee" });
      icon(bar, 978, 18, "x", 13, "#66727a");
      await this.clock.tween(1500, (p) => {
        fill.style.width = `${Math.max(6, 180 * p)}px`;
        stats.textContent = `(${(amount * p).toFixed(2)} ${unit} / ${file[3]} — ${Math.round(p * 100)}%)`;
      }, ease.io, scope);
      if (!this.remote.some((f) => f[0] === file[0])) this.remote.push(file);
      this.fill("r", this.remote);
      const row = this.rows[`r:${file[0]}`];
      this.clock.tween(900, (p) => (row.style.background = `rgba(36,150,238,${0.3 * (1 - p)})`), ease.linear, scope).then(() => (row.style.background = ""));
      this.clock.tween(420, (p) => (row.style.transform = `translateX(${-26 * (1 - p)}px)`), ease.out, scope);
      await this.clock.wait(500, scope);
      bar.remove();
      this.busy = false;
    }

    /* ------------------------------------------------------ camera, pointer */

    toLocal(event) {
      const r = this.app.getBoundingClientRect();
      return { x: ((event.clientX - r.left) / r.width) * 1000, y: ((event.clientY - r.top) / r.height) * 640 };
    }

    centre(node, dx = 0, dy = 0) {
      let x = node.offsetWidth / 2 + dx, y = node.offsetHeight / 2 + dy;
      for (let n = node; n && n !== this.app; n = n.offsetParent) {
        x += n.offsetLeft;
        y += n.offsetTop;
      }
      return { x, y };
    }

    applyCamera() {
      const { x, y, z } = this.camera, s = this.scale;
      const w = 1000 / z, v = 640 / z;
      const cx = clamp(x, w / 2, 1000 - w / 2), cy = clamp(y, v / 2, 640 - v / 2);
      this.cam.style.transform = `scale(${s * z}) translate(${w / 2 - cx}px, ${v / 2 - cy}px)`;
    }

    look(x, y, z, ms = 900, scope = this.script) {
      const from = { ...this.camera };
      return this.clock.tween(ms, (p) => {
        this.camera = { x: from.x + (x - from.x) * p, y: from.y + (y - from.y) * p, z: from.z + (z - from.z) * p };
        this.applyCamera();
      }, ease.io, scope);
    }

    showPointer(on) {
      this.ptr.style.display = on ? "" : "none";
      this.placePointer();
    }

    placePointer(k = 1) {
      this.ptr.style.transform = `translate(${this.pointer.x}px, ${this.pointer.y}px) scale(${k * 0.92})`;
    }

    /* The hand follows a slight arc, faster in the middle, like a real one. */
    async moveTo(target, ms = 640, onMove) {
      const from = { ...this.pointer };
      const bend = clamp((target.x - from.x) * 0.12, -46, 46);
      await this.clock.tween(ms, (p) => {
        const arc = Math.sin(Math.PI * p) * bend;
        this.pointer = { x: from.x + (target.x - from.x) * p, y: from.y + (target.y - from.y) * p - arc };
        this.placePointer();
        if (onMove) onMove(this.pointer);
      }, ease.io, this.script);
    }

    async press(node) {
      const scope = this.script;
      if (node) node.classList.add("hot");
      this.ring.style.left = `${this.pointer.x}px`;
      this.ring.style.top = `${this.pointer.y}px`;
      this.clock.tween(480, (p) => {
        this.ring.style.opacity = p === 1 ? 0 : 0.9 * (1 - p);
        this.ring.style.transform = `scale(${0.25 + 0.95 * p})`;
      }, ease.out, scope);
      await this.clock.tween(90, (p) => this.placePointer(1 - 0.16 * p), ease.out, scope);
      await this.clock.tween(150, (p) => this.placePointer(0.84 + 0.16 * p), ease.out, scope);
      if (node) {
        node.classList.remove("hot");
        node.click();
      }
    }

    async type(session, command) {
      for (let i = 0; i < command.length; i++) {
        this.key(session, command[i]);
        await this.clock.wait(62 + ((i * 37) % 5) * 17, this.script);
      }
    }

    /* ------------------------------------------------------------- chapters */

    enter() {
      return Promise.all(this.cards.map((card, i) => {
        card.style.opacity = 0;
        return this.clock.wait(60 * i, this.script).then(() => this.clock.tween(560, (p) => {
          card.style.opacity = clamp(p * 1.4, 0, 1);
          card.style.transform = p === 1 ? "" : `translateY(${26 * (1 - p)}px)`;
        }, ease.spring, this.script));
      }));
    }

    async chapterHosts() {
      this.onChapter(0);
      this.cards.forEach((card) => (card.style.opacity = 0));
      this.enter();
      await this.clock.wait(520, this.script);
      for (const i of [3, 0]) {
        await this.moveTo(this.centre(this.cards[i], -40, 6), i ? 820 : 560);
        this.cards[i].classList.add("hot");
        await this.clock.wait(i ? 260 : 120, this.script);
        if (i) this.cards[i].classList.remove("hot");
      }
      this.look(400, 250, 1.35, 900);
      await this.clock.wait(420, this.script);
    }

    async chapterConnect() {
      this.onChapter(1);
      await this.press(this.cards[0]);
      this.look(500, 300, 1.55, 1000);
      await this.moveTo({ x: 690, y: 420 }, 560);
      while (!this.modal) await this.clock.wait(60, this.script);
      await this.moveTo(this.centre(this.modal.print, -60, 26), 700);
      await this.moveTo({ x: this.pointer.x + 210, y: this.pointer.y + 4 }, 900);
      await this.clock.wait(180, this.script);
      const add = this.modal.add;
      await this.moveTo(this.centre(add, 14, 6), 520);
      await this.press(add);
    }

    async chapterTerminal() {
      this.onChapter(2);
      const session = this.sessions[0];
      this.look(334, 180, 1.5, 900);
      this.moveTo({ x: 560, y: 330 }, 800);
      while (!session.ready) await this.clock.wait(40, this.script);
      await this.clock.wait(420, this.script);
      await this.type(session, "tail -f lo");
      await this.clock.wait(150, this.script);
      this.key(session, "Tab");
      await this.clock.wait(170, this.script);
      await this.type(session, "acc");
      this.key(session, "Tab");
      await this.clock.wait(240, this.script);
      this.key(session, "Enter");
      await this.clock.wait(1700, this.script);
      this.key(session, "^C");
      await this.clock.wait(420, this.script);
      await this.type(session, "btop");
      await this.clock.wait(200, this.script);
      this.key(session, "Enter");
      await this.look(500, 320, 1, 1300);
      await this.clock.wait(2300, this.script);
      this.key(session, "q");
      await this.clock.wait(260, this.script);
    }

    async chapterSftp() {
      this.onChapter(3);
      await this.moveTo(this.centre(this.tabs.sftp, 6, 6), 620);
      await this.press(this.tabs.sftp);
      await this.clock.wait(300, this.script);
      const file = LOCAL[4];
      const row = this.rows[`l:${file[0]}`];
      await this.moveTo(this.centre(row, -130, 4), 640);
      this.select(row);
      await this.clock.wait(160, this.script);
      await this.moveTo({ x: 700, y: 330 }, 1050, (at) => this.dragTo(file, at));
      await this.clock.wait(200, this.script);
      this.look(700, 420, 1.3, 900);
      const sent = this.dropAt(file, this.pointer);
      this.moveTo({ x: 880, y: 470 }, 900);
      await this.clock.wait(2300, this.script);
      await sent;
      await this.look(500, 320, 1, 900);
      await this.clock.wait(700, this.script);
    }

    /* ----------------------------------------------------------- autoplay */

    async play(from = 0) {
      this.clock.cancel(this.script);
      this.script = this.clock.scope();
      this.mode = "auto";
      this.onMode("auto");
      this.camera = { x: 500, y: 320, z: 1 };
      this.pointer = { x: 820, y: 560 };
      this.reset();
      if (from > 0) this.jump(from);
      const steps = [this.chapterHosts, this.chapterConnect, this.chapterTerminal, this.chapterSftp];
      for (let i = from; ; i = (i + 1) % steps.length) {
        if (i === 0 && this.sessions.length) this.reset();
        await steps[i].call(this);
      }
    }

    /* Puts the window in the state a chapter expects. */
    jump(chapter) {
      if (chapter < 2) return;
      const host = HOSTS[0];
      host.known = true;
      this.connect(host);
      const session = this.sessions[0];
      this.clock.cancel(session.scope);
      session.scope = this.clock.scope();
      session.spin = null;
      this.openTerminal(session);
    }

    take() {
      if (this.mode === "user") return;
      const camera = { ...this.camera };
      this.clock.cancel(this.script);
      this.script = this.clock.scope();
      this.camera = camera;
      if (this.ghost) this.dropAt(null, { x: 0, y: 0 });
      this.app.querySelectorAll(".hot").forEach((n) => n.classList.remove("hot"));
      this.cards.forEach((card) => (card.style.opacity = 1));
      this.mode = "user";
      this.ring.style.opacity = 0;
      this.showPointer(false);
      this.look(500, 320, 1, 420);
      this.onMode("user");
    }
  }

  /* -------------------------------------------------------------- live page */

  /* Mounts the demo, plays it while visible, and gives control on first use. */
  function mount(frame, options = {}) {
    const demo = new RustmiusDemo(frame, options);
    const reduce = matchMedia("(prefers-reduced-motion: reduce)");
    let visible = false, last = 0, raf = 0, idle = 0, paused = false;
    const notify = () => options.onState && options.onState({ mode: demo.mode, playing: demo.mode === "auto" && !paused });

    const step = (time) => {
      raf = 0;
      if (!visible || paused || document.hidden) return;
      demo.clock.tick(clamp(time - last, 0, 50));
      last = time;
      raf = requestAnimationFrame(step);
    };
    const wake = () => {
      if (raf || !visible || paused || document.hidden) return;
      last = performance.now();
      raf = requestAnimationFrame(step);
    };
    const armIdle = () => {
      clearTimeout(idle);
      if (demo.mode === "user" && !reduce.matches) {
        idle = setTimeout(() => (frame.contains(document.activeElement) || frame.matches(":hover") ? armIdle() : play()), 25000);
      }
    };
    const play = (chapter = 0) => {
      clearTimeout(idle);
      paused = false;
      demo.play(chapter);
      notify();
      wake();
    };
    const take = () => {
      paused = false;
      demo.take();
      armIdle();
      notify();
      wake();
    };
    const toggle = () => {
      if (demo.mode !== "auto") return play();
      paused = !paused;
      notify();
      wake();
    };
    frame.addEventListener("pointerdown", (event) => event.isTrusted && take(), true);
    frame.addEventListener("keydown", (event) => event.isTrusted && event.key !== "Tab" && take(), true);
    document.addEventListener("visibilitychange", wake);
    /* With options.wait, the tour starts only once the page calls start(). */
    let started = false;
    let ready = !options.wait;
    const begin = () => {
      if (started || !ready || !visible) return;
      started = true;
      document.fonts.ready.then(() => demo.mode === "idle" && (reduce.matches ? take() : play()));
    };
    const start = () => {
      ready = true;
      begin();
    };
    const observer = new IntersectionObserver((entries) => {
      visible = entries[entries.length - 1].isIntersecting;
      begin();
      wake();
    }, { threshold: 0.15 });
    observer.observe(frame);
    const setMotion = () => (demo.clock.instant = reduce.matches);
    setMotion();
    const onReduce = () => {
      setMotion();
      if (reduce.matches) take();
    };
    reduce.addEventListener("change", onReduce);
    /* For pages that remove the demo without reloading. */
    const destroy = () => {
      clearTimeout(idle);
      cancelAnimationFrame(raf);
      visible = false;
      started = true;
      observer.disconnect();
      demo.sizer.disconnect();
      document.removeEventListener("visibilitychange", wake);
      reduce.removeEventListener("change", onReduce);
    };
    return { demo, play, toggle, take, start, destroy };
  }

  window.RustmiusDemo = { mount, Demo: RustmiusDemo, Clock, ease, clamp, HOSTS };
})();
