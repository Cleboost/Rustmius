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
            version = "3.1.1";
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
                  mkdir -p "$PWD/.dev-home/data/rustmius" "$PWD/.dev-home/config"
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
    }
  ],
  "groups": [],
  "deleted_hosts": {},
  "deleted_groups": {},
  "known_hosts": []
}
EOF
                  fi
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
