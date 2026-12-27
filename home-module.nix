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
  pinned = "${cfg.svg}";
  reactive = builtins.any (suffix: lib.hasSuffix suffix (lib.toLower pinned)) [
    ".reactive.svg"
    ".reactive.json"
  ];
  variable = if reactive then "WALLPAPER_PLAY_INPUT" else "WALLPAPER_PLAY_SVG";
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
        Optional wallpaper pin. As in the picker, `.reactive.svg` and
        `.reactive.json` opt into reactive playback. A Noctalia selection
        takes precedence until the picker is cleared. For a profile or v2
        sidecar, keep sibling files together: pin a string such as
        `"''${./art}/scene.reactive.json"`, not just the profile path.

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
    # A standalone session unit needs a selection at login.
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
        ExecStart = "${cfg.package}/bin/wallpaper-play";
        Type = "notify";
        RestartPreventExitStatus = "2"; # a rejected selection won't improve on retry
        # Quote the whole assignment and escape systemd's % specifiers.
        Environment = lib.optional (cfg.svg != null) (
          builtins.toJSON (lib.replaceStrings [ "%" ] [ "%%" ] "${variable}=${pinned}")
        );
        Restart = "on-failure";
      }
      // lib.optionalAttrs cfg.pluginManagesLifecycle {
        EnvironmentFile = "-%h/.local/state/wallpaper-play/env";
      };
    }
    # optionalAttrs is safe here: it shapes `systemd.*`, a different top-level
    # attribute from the `programs.*` that holds the option being read, so there
    # is no fixed-point cycle.
    // lib.optionalAttrs (!cfg.pluginManagesLifecycle) {
      Install.WantedBy = [ config.wayland.systemd.target ];
    };
  };
}
