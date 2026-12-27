//! Select and validate exactly one input before GTK can take over an output.
use std::{
    io::{self, Read},
    path::PathBuf,
};

use crate::reactive;
use clap::{CommandFactory, Parser, error::ErrorKind};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    /// Ordinary SVG, without system readings (legacy fallback: `WALLPAPER_PLAY_SVG`).
    #[arg(long)]
    svg: Option<PathBuf>,
    /// Reactive SVG or JSON profile with CSS variable overrides.
    #[arg(long, conflicts_with = "svg")]
    reactive: Option<PathBuf>,
}

pub enum Input {
    Svg(PathBuf),
    Reactive(Box<reactive::Artwork>),
}

impl Cli {
    pub fn prepare(self) -> Result<Input, clap::Error> {
        if let Some(path) = self.reactive {
            return preflight(path, |p| reactive_input(&p));
        }
        if let Some(svg) = self.svg {
            return preflight(svg, plain_svg);
        }
        if let Some(path) = std::env::var_os("WALLPAPER_PLAY_INPUT") {
            return preflight(path.into(), picked_input);
        }
        let svg = std::env::var_os("WALLPAPER_PLAY_SVG")
            .map(PathBuf::from)
            .ok_or_else(|| {
                Self::command().error(
                    ErrorKind::MissingRequiredArgument,
                    "pass --svg or --reactive",
                )
            })?;
        preflight(svg, plain_svg)
    }
}

fn picked_input(path: PathBuf) -> io::Result<Input> {
    let reactive = path
        .file_stem()
        .and_then(|s| std::path::Path::new(s).extension())
        .is_some_and(|s| s.eq_ignore_ascii_case("reactive"));
    if reactive {
        return reactive_input(&path);
    }
    if reactive::extension(&path, "svg") {
        return plain_svg(path);
    }
    Err(io::Error::other("expected .svg or .reactive.json"))
}

fn reactive_input(path: &std::path::Path) -> io::Result<Input> {
    reactive::load(path).map(Box::new).map(Input::Reactive)
}

fn plain_svg(path: PathBuf) -> io::Result<Input> {
    // Explicit paths may be extensionless, unlike picker selections.
    if path.extension().is_some() && !reactive::extension(&path, "svg") {
        return Err(io::Error::other("expected .svg"));
    }
    let mut file = std::fs::File::open(&path)?;
    if file.read(&mut [0])? == 0 {
        return Err(io::Error::other("empty SVG"));
    }
    Ok(Input::Svg(path))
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
        let args = Cli::parse_from(["wallpaper-play", "--svg", path.to_str().unwrap()]);
        assert!(matches!(args.prepare().unwrap(), Input::Svg(_)));
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("wall.svg");
        std::fs::copy(path, &plain).unwrap();
        assert!(matches!(picked_input(plain.clone()), Ok(Input::Svg(_))));
        std::fs::write(&plain, "").unwrap();
        assert!(picked_input(plain).is_err());
        let err = picked_input("bad.Reactive.SVG".into()).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn explicit_svg_accepts_an_extensionless_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("wallpaper");
        let art = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/aurora.reactive.svg");
        std::os::unix::fs::symlink(art, &link).unwrap();
        let args = Cli::parse_from(["wallpaper-play", "--svg", link.to_str().unwrap()]);
        assert!(matches!(args.prepare().unwrap(), Input::Svg(p) if p == link));
    }

    #[test]
    fn relative_paths_remain_unresolved_but_absolute() {
        let input = preflight("Cargo.toml".into(), |p| Ok(Input::Svg(p))).unwrap();
        assert!(matches!(input, Input::Svg(p) if p.is_absolute() && p.ends_with("Cargo.toml")));
    }
}
