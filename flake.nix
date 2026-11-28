{
  description = "Expressive Notes - Material 3 Expressive GTK4 markdown notes";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      # Hunspell dictionaries offered by the spell checker
      dicts = pkgs: with pkgs.hunspellDicts; [ en_US it_IT es_ES de_DE pt_BR nl_NL ];
      dictShare = pkgs: pkgs.lib.concatMapStringsSep ":" (d: "${d}/share") (dicts pkgs);
    in
    {
      packages = forAll (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "expressive-notes";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./src ./data ];
          };
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.pkg-config pkgs.wrapGAppsHook4 pkgs.desktop-file-utils ];
          buildInputs = [ pkgs.gtk4 pkgs.libadwaita pkgs.adwaita-icon-theme ] ++ dicts pkgs;

          preFixup = ''
            gappsWrapperArgs+=(--prefix XDG_DATA_DIRS : "${dictShare pkgs}")
          '';

          postInstall = ''
            install -Dm644 data/dev.expressive.Notes.desktop \
              $out/share/applications/dev.expressive.Notes.desktop
            install -Dm644 data/icons/hicolor/scalable/apps/dev.expressive.Notes.svg \
              $out/share/icons/hicolor/scalable/apps/dev.expressive.Notes.svg
          '';

          doInstallCheck = true;
          installCheckPhase = ''
            desktop-file-validate $out/share/applications/dev.expressive.Notes.desktop
          '';

          meta = {
            description = "Markdown notes with a Material 3 Expressive look";
            mainProgram = "expressive-notes";
            platforms = pkgs.lib.platforms.linux;
          };
        };
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.system}.default}/bin/expressive-notes";
        };
      });

      # pkgs.expressive-notes, for `environment.systemPackages` / home-manager
      overlays.default = final: _prev: {
        expressive-notes = self.packages.${final.system}.default;
      };

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = with pkgs; [
            cargo
            rustc
            rust-analyzer
            clippy
            rustfmt
            gtk4
            libadwaita
            glib
            pango
            cairo
            gdk-pixbuf
            graphene
            gsettings-desktop-schemas
            adwaita-icon-theme
            hicolor-icon-theme
          ] ++ dicts pkgs;
          RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
          shellHook = ''
            export XDG_DATA_DIRS="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:${pkgs.gtk4}/share/gsettings-schemas/${pkgs.gtk4.name}:${pkgs.adwaita-icon-theme}/share:${pkgs.hicolor-icon-theme}/share:${dictShare pkgs}:''${XDG_DATA_DIRS:-}"
            echo "Expressive Notes dev shell - run: cargo run"
          '';
        };
      });
    };
}
