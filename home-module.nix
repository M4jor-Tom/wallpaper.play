# home-manager module: runs wallpaper-play as a systemd user service.
# noctalia integration lives in noctalia-module.nix, deliberately separate.
{ self }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.wallpaper-play;
in
{
  # Guard against being imported into a NixOS module set, where
  # systemd.user.services.<name>.Service is a different shape entirely.
  _class = "homeManager";

  options.programs.wallpaper-play = {
    enable = lib.mkEnableOption "the wallpaper-play animated SVG wallpaper";

    svg = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        An optional CSS-animated SVG to pin declaratively. Only the unit's
        `Environment=` fallback, which the noctalia plugin's `EnvironmentFile`
        shadows the moment the user picks an SVG.

        Leave null when the noctalia plugin is active — that is the normal case,
        and it makes the plugin's settings picker the only source of truth.
        Required without the plugin, since nothing else can supply an SVG.
      '';
    };

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.wallpaper-play;
      defaultText = lib.literalExpression "wallpaper-play.packages.\${system}.wallpaper-play";
      description = "The wallpaper-play package to run.";
    };

    pluginManagesLifecycle = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Keep the unit out of the session's wanted-by set because something else
        starts and stops it. Set to true by noctalia-module.nix, where the plugin
        owns the lifecycle; starting it from both would race noctalia's own
        Background surface at boot.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    # Without the plugin nothing else can supply an SVG, and Install.WantedBy
    # below would start a unit guaranteed to fail on an empty --svg.
    assertions = [
      {
        assertion = cfg.pluginManagesLifecycle || cfg.svg != null;
        message = ''
          programs.wallpaper-play.svg is required unless the noctalia plugin manages
          the lifecycle. Either set it, or import homeModules.noctalia so the
          plugin's settings picker can supply the SVG at runtime.
        '';
      }
    ];

    systemd.user.services.wallpaper-play = {
      Unit = {
        Description = "Animated SVG wallpaper (WebKitGTK on a layer-shell surface)";
        PartOf = [ config.wayland.systemd.target ];
        After = [ config.wayland.systemd.target ];
      };

      Service = {
        # No mode on argv: the picker supplies WALLPAPER_PLAY_INPUT; old configs
        # and old environment files can still supply WALLPAPER_PLAY_SVG.
        ExecStart = "${cfg.package}/bin/wallpaper-play";
        Type = "notify";
        RestartPreventExitStatus = "2"; # a rejected selection won't improve on retry
        Environment = lib.optional (cfg.svg != null) "WALLPAPER_PLAY_SVG=${cfg.svg}";
        EnvironmentFile = "-%h/.local/state/wallpaper-play/env";
        Restart = "on-failure";
      };
    }
    # optionalAttrs is safe here: it shapes `systemd.*`, a different top-level
    # attribute from the `programs.*` that holds the option being read, so there
    # is no fixed-point cycle. Contrast Step 2.
    // lib.optionalAttrs (!cfg.pluginManagesLifecycle) {
      Install.WantedBy = [ config.wayland.systemd.target ];
    };
  };
}
