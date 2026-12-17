//! Select and validate exactly one input before GTK can take over an output.
use std::{io, path::PathBuf};

use crate::reactive;
use clap::{CommandFactory, Parser, error::ErrorKind};
use wallpaper_bind::Samples;
use wallpaper_studio_project::{Frames, load_project};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    /// Ordinary SVG, without system readings (legacy fallback: `WL_SVG_BG_SVG`).
    #[arg(long, conflicts_with = "project")]
    svg: Option<PathBuf>,
    /// Saved Patch Bay project. Restart to pick up later saves.
    #[arg(long)]
    project: Option<PathBuf>,
    /// Hand-authored reactive SVG or JSON profile with CSS variable overrides.
    #[arg(long, conflicts_with_all = ["svg", "project"])]
    reactive: Option<PathBuf>,
}

pub enum Input {
    Svg(PathBuf),
    Project(Frames, String),
    Reactive(reactive::Artwork),
}

impl Cli {
    pub fn prepare(self) -> Result<Input, clap::Error> {
        if let Some(path) = self.reactive {
            return preflight(path, |p| reactive::load(&p).map(Input::Reactive));
        }
        if let Some(path) = self.project {
            return preflight(path, |p| project_input(&p));
        }
        if let Some(svg) = self.svg {
            return preflight(svg, |p| Ok(Input::Svg(p)));
        }
        if let Some(path) = std::env::var_os("WL_SVG_BG_INPUT") {
            return preflight(path.into(), picked_input);
        }
        let svg = std::env::var_os("WL_SVG_BG_SVG")
            .map(PathBuf::from)
            .ok_or_else(|| {
                Self::command().error(
                    ErrorKind::MissingRequiredArgument,
                    "pass --svg, --project or --reactive",
                )
            })?;
        preflight(svg, |path| Ok(Input::Svg(path)))
    }
}

fn picked_input(path: PathBuf) -> io::Result<Input> {
    let reactive = path
        .file_stem()
        .and_then(|s| std::path::Path::new(s).extension())
        .is_some_and(|s| s.eq_ignore_ascii_case("reactive"));
    if reactive {
        return reactive::load(&path).map(Input::Reactive);
    }
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("svg") => Ok(Input::Svg(path)),
        Some(ext) if ext.eq_ignore_ascii_case("json") => project_input(&path),
        _ => Err(io::Error::other("expected .svg or .json")),
    }
}

fn project_input(path: &std::path::Path) -> io::Result<Input> {
    let mut frames = Frames::new(load_project(path)?);
    let svg = frames
        .step(&Samples::default())
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other("no initial frame"))?;
    Ok(Input::Project(frames, svg))
}

fn preflight(
    path: PathBuf,
    open: impl FnOnce(PathBuf) -> io::Result<Input>,
) -> Result<Input, clap::Error> {
    let label = path.display().to_string();
    std::path::absolute(path)
        .and_then(|p| {
            if !p.metadata()?.is_file() {
                return Err(io::Error::other("not a regular file"));
            }
            open(p)
        })
        .map_err(|e| Cli::command().error(ErrorKind::ValueValidation, format!("{label}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn rejects_empty_missing_and_directory_paths() {
        for path in ["", "/nonexistent/wall.svg", "."] {
            assert!(preflight(path.into(), |p| Ok(Input::Svg(p))).is_err());
        }
    }

    #[test]
    fn picker_requires_an_opt_in_suffix_but_svg_always_means_plain() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
        for name in ["aurora.reactive.svg", "cpu.reactive.json"] {
            assert!(matches!(
                picked_input(root.join(name)).unwrap(),
                Input::Reactive(_)
            ));
        }
        let path = root.join("aurora.reactive.svg");
        let args = Cli::parse_from(["wl-svg-bg", "--svg", path.to_str().unwrap()]);
        assert!(matches!(args.prepare().unwrap(), Input::Svg(_)));
        assert!(matches!(
            picked_input("wall.svg".into()).unwrap(),
            Input::Svg(_)
        ));
        let err = picked_input("bad.Reactive.SVG".into()).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn relative_paths_remain_unresolved_but_absolute() {
        let input = preflight("Cargo.toml".into(), |p| Ok(Input::Svg(p))).unwrap();
        assert!(matches!(input, Input::Svg(p) if p.is_absolute() && p.ends_with("Cargo.toml")));
    }
}
