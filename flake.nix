{
  description = "cosmox media server";

  inputs = {
    nixpkgs.url = "https://channels.nixos.org/nixos-26.05/nixexprs.tar.zst";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      version = cargoToml.workspace.package.version;

      supportedSystems = [ "x86_64-linux" ];

      forAllSystems =
        f:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          f {
            inherit system;
            pkgs = import nixpkgs {
              inherit system;
              overlays = [ (import rust-overlay) ];
              config.allowUnfree = false;
            };
          }
        );

      # Only the root package and its dependency graph are built here.
      # Other workspace members are left to the devShell.
      mkCosmoxServer =
        pkgs:
        let
          rustToolchain = pkgs.rust-bin.stable."1.100.1".default;
          rustPlatform = pkgs.makeRustPlatform {
            rustc = rustToolchain;
            cargo = rustToolchain;
          };
        in
        rustPlatform.buildRustPackage {
          pname = "cosmox";
          inherit version;

          # Do not let edits to the flake itself invalidate the whole Rust
          # build: only the application sources are part of the derivation.
          src = builtins.path {
            path = ./.;
            name = "cosmox-server-source";
            filter =
              path: _type:
              let
                base = baseNameOf path;
              in
              base != "flake.nix" && base != "flake.lock" && base != "result" && base != "target";
          };
          cargoLock.lockFile = ./Cargo.lock;

          # Native build dependencies of the server package.
          nativeBuildInputs = with pkgs; [
            pkg-config
            cmake
            perl
          ];
          buildInputs = with pkgs; [ zstd ];

          cargoBuildFlags = [ "--locked" ];

          # The backend-data integration tests require a live MySQL/MariaDB
          # instance (`DATABASE_URL`), which a Nix build sandbox cannot provide.
          doCheck = false;

          postInstall = ''
            install -Dm644 application.yaml $out/share/cosmox-server/application.yaml
            install -Dm644 README.md $out/share/cosmox-server/README.md
            install -Dm644 docs/openapi.yaml $out/share/cosmox-server/docs/openapi.yaml
            mkdir -p $out/share/cosmox-server/static
            cp -a static/. $out/share/cosmox-server/static/
          '';

          meta = {
            description = "All-in-one platform for multimedia management and expansion";
            homepage = "https://github.com/niniconi/cosmox";
            license = pkgs.lib.licenses.gpl3Plus;
            mainProgram = "cosmox";
            platforms = pkgs.lib.platforms.linux;
          };
        };

      nixosModule =
        {
          config,
          lib,
          pkgs,
          ...
        }:
        let
          cfg = config.services.cosmox-server;
          yaml = pkgs.formats.yaml { };

          escapeSqlString = s: lib.replaceStrings [ "\\" "'" ] [ "\\\\" "''" ] s;
          escapeSqlIdentifier = s: lib.replaceStrings [ "`" ] [ "``" ] s;

          defaultSettings = {
            server = {
              host = "0.0.0.0";
              port = 8080;
            };
            database = {
              host = "127.0.0.1";
              port = 3306;
              user = "cosmox";
              password = "cosmox";
              database = "cosmox";
            };
            cosmox = {
              name = "cosmox server";
              scanner.metadata-path = "/var/lib/cosmox-server/metadata";
              library.path = "/var/lib/cosmox-server/library";
              data.path = "/var/lib/cosmox-server/data";
              plugin.path = "/var/lib/cosmox-server/plugins";
              cache.path = "/var/cache/cosmox-server";
              log.path = "/var/log/cosmox-server";
              state.path = "/var/lib/cosmox-server/state";
              auth = {
                token-expire-secs = 3600;
                refresh-threshold-secs = 900;
              };
              proxy = { };
            };
          };

          settings =
            let
              merged = lib.recursiveUpdate defaultSettings cfg.settings;
            in
            if cfg.database.createLocally then
              lib.recursiveUpdate merged {
                database.host = "127.0.0.1";
                database.port = lib.toInt (toString (config.services.mysql.settings.mysqld.port or 3306));
              }
            else
              merged;
        in
        {
          options.services.cosmox-server = {
            enable = lib.mkEnableOption "cosmox media server";

            package = lib.mkOption {
              type = lib.types.package;
              default = self.packages.${pkgs.stdenv.hostPlatform.system}.cosmox-server;
              defaultText = lib.literalExpression "self.packages.${pkgs.stdenv.hostPlatform.system}.cosmox-server";
              description = "The cosmox server package to use.";
            };

            settings = lib.mkOption {
              type = lib.types.attrsOf lib.types.anything;
              default = { };
              example = lib.literalExpression ''
                {
                  server.port = 9090;
                  database = {
                    host = "db.example.com";
                    user = "cosmox";
                    database = "cosmox";
                  };
                }
              '';
              description = ''
                Configuration merged over the built-in defaults and written to
                {file}`/etc/cosmox-server/application.yaml`. The structure matches
                {file}`application.yaml` in the source tree (kebab-case keys).

                Note that values written here end up in the world-readable Nix
                store. Put secrets such as `database.password` in
                {option}`services.cosmox-server.environmentFile` instead, using
                the `COSMX_DATABASE__PASSWORD` environment variable.
              '';
            };

            environmentFile = lib.mkOption {
              type = lib.types.nullOr lib.types.path;
              default = null;
              example = "/run/secrets/cosmox.env";
              description = ''
                Optional systemd environment file layered on top of the YAML
                configuration. Use it for secrets, for example
                `COSMX_DATABASE__PASSWORD=...`.
              '';
            };

            openFirewall = lib.mkOption {
              type = lib.types.bool;
              default = false;
              description = "Whether to open the server port in the firewall.";
            };

            database.createLocally = lib.mkOption {
              type = lib.types.bool;
              default = false;
              description = ''
                Whether to enable a local MariaDB instance managed by NixOS and
                create the database and user described by `settings.database`.

                When disabled, cosmox expects an external MySQL/MariaDB server
                reachable at the configured `database.host`/`database.port`.
                The local database password is taken from
                `settings.database.password` and therefore lives in the Nix
                store; use an external database plus
                {option}`services.cosmox-server.environmentFile` when the
                password must stay out of the store.
              '';
            };
          };

          config = lib.mkIf cfg.enable {
            assertions = [
              {
                assertion =
                  !cfg.database.createLocally
                  || lib.getName config.services.mysql.package == lib.getName pkgs.mariadb;
                message = ''
                  services.cosmox-server.database.createLocally currently only supports
                  MariaDB; set services.mysql.package to a MariaDB package or use an
                  external database with createLocally = false.
                '';
              }
            ];

            networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
              settings.server.port
            ];

            users.groups.cosmox = { };
            users.users.cosmox = {
              isSystemUser = true;
              group = "cosmox";
              home = "/var/lib/cosmox-server";
              description = "cosmox media server";
            };

            environment.etc."cosmox-server/application.yaml".source =
              yaml.generate "cosmox-server-application.yaml" settings;

            systemd.tmpfiles.rules = [
              "d /var/lib/cosmox-server/metadata 0750 cosmox cosmox -"
              "d /var/lib/cosmox-server/library 0750 cosmox cosmox -"
              "d /var/lib/cosmox-server/data 0750 cosmox cosmox -"
              "d /var/lib/cosmox-server/plugins 0750 cosmox cosmox -"
              "d /var/lib/cosmox-server/state 0750 cosmox cosmox -"
              # The server reads these paths relative to its working directory.
              "L+ /var/lib/cosmox-server/static - - - - ${cfg.package}/share/cosmox-server/static"
              "L+ /var/lib/cosmox-server/docs - - - - ${cfg.package}/share/cosmox-server/docs"
              "L+ /var/lib/cosmox-server/README.md - - - - ${cfg.package}/share/cosmox-server/README.md"
            ];

            services.mysql = lib.mkIf cfg.database.createLocally {
              enable = true;
              package = lib.mkDefault pkgs.mariadb;
              settings.mysqld = {
                bind-address = lib.mkDefault "127.0.0.1";
                character-set-server = lib.mkDefault "utf8mb4";
                collation-server = lib.mkDefault "utf8mb4_general_ci";
              };
            };

            systemd.services.cosmox-server-db = lib.mkIf cfg.database.createLocally {
              description = "Create the cosmox database and database user";
              wantedBy = [ "multi-user.target" ];
              before = [ "cosmox-server.service" ];
              after = [ "mysql.service" ];
              requires = [ "mysql.service" ];

              serviceConfig = {
                Type = "oneshot";
                User = config.services.mysql.user;
                Group = config.services.mysql.group;
              };

              script = ''
                set -eu
                ${config.services.mysql.package}/bin/mysql -u ${config.services.mysql.user} <<'SQL'
                CREATE DATABASE IF NOT EXISTS `${escapeSqlIdentifier settings.database.database}`
                  CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci;
                CREATE USER IF NOT EXISTS '${escapeSqlString settings.database.user}'@'localhost'
                  IDENTIFIED BY '${escapeSqlString settings.database.password}';
                ALTER USER '${escapeSqlString settings.database.user}'@'localhost'
                  IDENTIFIED BY '${escapeSqlString settings.database.password}';
                CREATE USER IF NOT EXISTS '${escapeSqlString settings.database.user}'@'127.0.0.1'
                  IDENTIFIED BY '${escapeSqlString settings.database.password}';
                ALTER USER '${escapeSqlString settings.database.user}'@'127.0.0.1'
                  IDENTIFIED BY '${escapeSqlString settings.database.password}';
                GRANT ALL PRIVILEGES ON `${escapeSqlIdentifier settings.database.database}`.*
                  TO '${escapeSqlString settings.database.user}'@'localhost';
                GRANT ALL PRIVILEGES ON `${escapeSqlIdentifier settings.database.database}`.*
                  TO '${escapeSqlString settings.database.user}'@'127.0.0.1';
                FLUSH PRIVILEGES;
                SQL
              '';
            };

            systemd.services.cosmox-server = {
              description = "cosmox media server";
              wantedBy = [ "multi-user.target" ];
              after = [
                "network-online.target"
              ]
              ++ lib.optional cfg.database.createLocally "cosmox-server-db.service";
              wants = [ "network-online.target" ];
              requires = lib.optional cfg.database.createLocally "cosmox-server-db.service";

              environment.RUST_LOG = lib.mkDefault "info";

              serviceConfig = {
                Type = "simple";
                User = "cosmox";
                Group = "cosmox";
                WorkingDirectory = "/var/lib/cosmox-server";
                ExecStart = lib.getExe cfg.package;
                Restart = "on-failure";
                RestartSec = 5;

                StateDirectory = "cosmox-server";
                StateDirectoryMode = "0750";
                CacheDirectory = "cosmox-server";
                CacheDirectoryMode = "0750";
                LogsDirectory = "cosmox-server";
                LogsDirectoryMode = "0750";

                NoNewPrivileges = true;
                PrivateTmp = true;
                ProtectSystem = "strict";
                ProtectHome = true;
                ReadWritePaths = [
                  "/var/lib/cosmox-server"
                  "/var/cache/cosmox-server"
                  "/var/log/cosmox-server"
                ];
              }
              // lib.optionalAttrs (cfg.environmentFile != null) {
                EnvironmentFile = cfg.environmentFile;
              };
            };
          };
        };
    in
    {
      packages = forAllSystems (
        { pkgs, ... }:
        let
          server = mkCosmoxServer pkgs;
        in
        {
          cosmox-server = server;
          cosmox = server;
          default = server;
        }
      );

      apps = forAllSystems (
        { pkgs, ... }:
        {
          default = {
            type = "app";
            program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.cosmox-server}/bin/cosmox";
          };
          cosmox-server = {
            type = "app";
            program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.cosmox-server}/bin/cosmox";
          };
        }
      );

      devShells = forAllSystems (
        { pkgs, ... }:
        {
          default = pkgs.mkShell {
            nativeBuildInputs = with pkgs; [
              pkg-config
              cmake
              perl
              clang
              rustPlatform.bindgenHook
            ];

            # Toolchain and libraries for building the full workspace.
            packages = with pkgs; [
              (rust-bin.stable."1.100.1".default)
              ffmpeg
              lua5_4
              python3
              openssl
              zstd
            ];

            env.PYO3_PYTHON = "${pkgs.python3}/bin/python3";
          };
        }
      );

      overlays.default = final: _prev: {
        cosmox-server = mkCosmoxServer final;
      };

      nixosModules.cosmox-server = nixosModule;
      nixosModules.default = nixosModule;

      checks = forAllSystems (
        { pkgs, ... }:
        {
          inherit (self.packages.${pkgs.stdenv.hostPlatform.system}) cosmox-server;
        }
      );

      formatter = forAllSystems ({ pkgs, ... }: pkgs.nixfmt);
    };
}
