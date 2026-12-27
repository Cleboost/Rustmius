{
  description = "Rustmius - Fast, native, open-source SSH client and host manager built in Rust";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      supportedSystems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;
    in
    {
      packages = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          libs = with pkgs; [
            wayland
            libxkbcommon
            libGL
            libx11
            libxcursor
            libxrandr
            libxi
            vulkan-loader
          ];
          rustmius = pkgs.rustPlatform.buildRustPackage {
            pname = "rustmius";
            version = (fromTOML (builtins.readFile ./Cargo.toml)).package.version;
            src = self;

            cargoLock = {
              lockFile = ./Cargo.lock;
            };

            nativeBuildInputs = with pkgs; [
              pkg-config
              makeWrapper
            ];

            buildInputs = libs ++ (with pkgs; [ openssl aws-lc ]);

            preCheck = ''
              export HOME=$(mktemp -d)
            '';

            postInstall = ''
              install -Dm644 packages/org.rustmius.Rustmius.desktop $out/share/applications/org.rustmius.Rustmius.desktop
              install -Dm644 packages/rustmius.png $out/share/icons/hicolor/256x256/apps/rustmius.png
              wrapProgram $out/bin/rustmius \
                --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath libs}
            '';

            meta = with pkgs.lib; {
              description = "Fast, native, open-source SSH client and host manager built in Rust";
              homepage = "https://github.com/Cleboost/Rustmius";
              license = licenses.agpl3Plus;
              mainProgram = "rustmius";
              platforms = supportedSystems;
            };
          };
        in
        {
          default = rustmius;
          inherit rustmius;
        }
      );

      apps = forAllSystems (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/rustmius";
        };
      });

      overlays.default = final: prev: {
        rustmius = self.packages.${final.stdenv.hostPlatform.system}.default;
      };

      devShells = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          libs = with pkgs; [
            wayland
            libxkbcommon
            libGL
            libx11
            libxcursor
            libxrandr
            libxi
            vulkan-loader
          ];
        in
        {
          default = pkgs.mkShell {
            nativeBuildInputs = with pkgs; [
              gcc
              pkg-config
              python3
            ];

            buildInputs = libs ++ (with pkgs; [ openssl aws-lc ]);

            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath libs;

            shellHook = ''
              if [ -x "./dev/start-ssh-container.sh" ]; then
                ./dev/start-ssh-container.sh || true
              fi

              cargo() {
                if [ "''${1:-}" = "run" ]; then
                  if [ -x "./dev/start-ssh-container.sh" ]; then
                    ./dev/start-ssh-container.sh || true
                  fi
                  mkdir -p "$PWD/.dev-home/data/rustmius" "$PWD/.dev-home/config" "$PWD/.dev-home/.ssh/conf.d"
                  chmod 700 "$PWD/.dev-home/.ssh"
                  if [ ! -f "$PWD/.dev-home/.ssh/config" ]; then
                    cat > "$PWD/.dev-home/.ssh/config" <<'EOF'
# Fake SSH config for Rustmius dev testing
Host *
    ServerAliveInterval 60

Host prod-api
    HostName 203.0.113.10
    User deploy
    Port 2222
    IdentityFile ~/.ssh/id_ed25519

Host staging-web
    HostName staging.example.internal
    User ubuntu

Host db-replica
    HostName 198.51.100.42
    User postgres
    Port 5432

Host local-docker
    HostName 127.0.0.1
    User dev
    Port 2222

Include conf.d/*.conf
EOF
                    chmod 600 "$PWD/.dev-home/.ssh/config"
                  fi
                  if [ ! -f "$PWD/.dev-home/.ssh/conf.d/extra.conf" ]; then
                    cat > "$PWD/.dev-home/.ssh/conf.d/extra.conf" <<'EOF'
Host backup-nas
    HostName 192.0.2.50
    User admin
    Port 22
EOF
                    chmod 600 "$PWD/.dev-home/.ssh/conf.d/extra.conf"
                  fi
                  if [ ! -f "$PWD/.dev-home/data/rustmius/vault.json" ]; then
                    cat > "$PWD/.dev-home/data/rustmius/vault.json" <<'EOF'
{
  "version": 1,
  "hosts": [
    {
      "id": "00000000-0000-4000-8000-000000000001",
      "label": "Debian Dev (Docker)",
      "hostname": "127.0.0.1",
      "port": 2222,
      "username": "dev",
      "auth": "Password",
      "password": "dev",
      "group_id": null,
      "source": "Manual",
      "ssh_config_alias": null,
      "os": "Debian",
      "updated_at": "2026-01-01T00:00:00Z"
    },
    {
      "id": "00000000-0000-4000-8000-000000000002",
      "label": "Debian Dev (SSH Key)",
      "hostname": "127.0.0.1",
      "port": 2222,
      "username": "dev",
      "auth": {
        "Keychain": {
          "key_id": "00000000-0000-4000-8000-000000000010"
        }
      },
      "password": null,
      "group_id": null,
      "source": "Manual",
      "ssh_config_alias": null,
      "os": "Debian",
      "updated_at": "2026-01-01T00:00:00Z"
    }
  ],
  "groups": [],
  "deleted_hosts": {},
  "deleted_groups": {},
  "known_hosts": [],
  "keys": [
    {
      "id": "00000000-0000-4000-8000-000000000010",
      "label": "Dev Ed25519",
      "key_type": "Ed25519",
      "public_key": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFevcxLK95cSwiUyIjr1phlSb05yvj2VQMweDulYucqA rustmius-dev",
      "fingerprint_sha256": "",
      "private_key_pem": "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\nQyNTUxOQAAACBXr3MSyveXEsIlMiI69aYZUm9Ocr49lUDMHg7pWLnKgAAAAJAnMzCMJzMw\njAAAAAtzc2gtZWQyNTUxOQAAACBXr3MSyveXEsIlMiI69aYZUm9Ocr49lUDMHg7pWLnKgA\nAAAECwoIaJLKr3MlY0V+QomGLGv0eqBi0PYkGsJMOEVFyAs1evcxLK95cSwiUyIjr1phlS\nb05yvj2VQMweDulYucqAAAAADHJ1c3RtaXVzLWRldgE=\n-----END OPENSSH PRIVATE KEY-----\n",
      "passphrase": null,
      "updated_at": "2026-01-01T00:00:00Z"
    }
  ],
  "deleted_keys": {}
}
EOF
                  fi
                  CARGO_HOME="''${CARGO_HOME:-$HOME/.cargo}" \
                  RUSTUP_HOME="''${RUSTUP_HOME:-$HOME/.rustup}" \
                  XAUTHORITY="''${XAUTHORITY:-$HOME/.Xauthority}" \
                  HOME="$PWD/.dev-home" \
                  XDG_DATA_HOME="$PWD/.dev-home/data" \
                  XDG_CONFIG_HOME="$PWD/.dev-home/config" \
                    command cargo "$@"
                  return
                fi
                command cargo "$@"
              }
            '';
          };
        }
      );
    };
}
