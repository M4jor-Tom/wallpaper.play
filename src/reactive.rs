//! A reactive wallpaper is one immutable SVG snapshot and typed CSS outputs.
mod binding;
mod contract;
mod css;
mod files;
mod inputs;
mod live;
mod profile;
pub use live::Live;
#[cfg(test)]
mod tests;
mod xml;

use gtk::glib;
use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};
use std::{
    collections::BTreeMap,
    fmt::Write,
    fs::File,
    io::{self, Read},
    path::{Component, Path},
};
use wallpaper_bind::{Output, Samples};

use binding::Binding;
type Bindings = BTreeMap<String, Binding>;

pub struct Artwork {
    svg: glib::Bytes,
    bindings: Bindings,
    inputs: Option<inputs::Inputs>,
}

fn read(file: File, limit: u64, label: &str) -> io::Result<String> {
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("input exceeds {label}"),
        ));
    }
    Ok(text)
}

pub fn extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
}

fn referenced(directory: &File, path: &Path) -> io::Result<(String, File, bool)> {
    if !extension(path, "svg")
        || path.as_os_str().as_encoded_bytes().contains(&b':')
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(io::Error::other(
            "expected a relative local .svg path below the profile directory",
        ));
    }
    let parent = match path.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(parent) => File::from(openat2(
            directory,
            parent,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS,
        )?),
        None => directory.try_clone()?,
    };
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("SVG path has no file name"))?;
    // Check containment during the open, not in a racy canonicalize-then-open pair.
    let (fd, followed) = svg_file(&parent, name)?;
    Ok((read(fd, 16 << 20, "16 MiB")?, parent, followed))
}

fn direct_svg(path: &Path) -> io::Result<(String, File, bool)> {
    let parent = File::open(path.with_file_name("."))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("SVG path has no file name"))?;
    let (fd, followed) = svg_file(&parent, name)?;
    Ok((read(fd, 16 << 20, "16 MiB")?, parent, followed))
}

fn svg_file(parent: &File, name: &std::ffi::OsStr) -> io::Result<(File, bool)> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
    match openat2(
        parent,
        name,
        flags,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_SYMLINKS,
    ) {
        Ok(fd) => Ok((fd.into(), false)),
        Err(strict) => openat2(
            parent,
            name,
            flags,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS,
        )
        .map_or_else(|_| Err(strict.into()), |fd| Ok((fd.into(), true))),
    }
}

pub fn load(path: &Path) -> io::Result<Artwork> {
    let root = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
    load_at(path, root.as_deref())
}

fn load_at(path: &Path, runtime: Option<&Path>) -> io::Result<Artwork> {
    let (text, profile, parent, followed) = if extension(path, "json") {
        let directory = File::open(path.with_file_name("."))?;
        let profile = profile::parse(&read(File::open(path)?, 1 << 20, "1 MiB")?)?;
        let (text, svg_parent, followed) = referenced(&directory, &profile.svg)
            .map_err(|e| io::Error::other(format!("{}: {e}", profile.svg.display())))?;
        (text, Some(profile), Some(svg_parent), followed)
    } else if extension(path, "svg") {
        let (text, parent, followed) = direct_svg(path)?;
        (text, None, Some(parent), followed)
    } else {
        return Err(io::Error::other("expected a reactive .svg or .json"));
    };
    let (mut bindings, contract) =
        xml::parse_snapshot(&text, parent.as_ref(), followed).map_err(io::Error::other)?;
    if let Some(profile) = profile {
        profile::apply(profile, &mut bindings, contract.as_ref())?;
    }
    let inputs = if let Some(contract) = contract {
        let used: std::collections::BTreeSet<_> = bindings
            .values()
            .filter_map(|binding| match binding {
                Binding::User { key, .. } => Some(key.clone()),
                Binding::System(_) => None,
            })
            .collect();
        let root = runtime
            .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is required for signal inputs"))?;
        let mut inputs = inputs::Inputs::open(root, contract)?;
        inputs.retain(&used);
        Some(inputs)
    } else {
        None
    };
    Ok(Artwork {
        svg: glib::Bytes::from_owned(text.into_bytes()),
        bindings,
        inputs,
    })
}

fn stylesheet(
    bindings: &Bindings,
    values: &BTreeMap<String, f64>,
    samples: &Samples,
) -> Result<String, String> {
    let mut declarations = String::new();
    for (name, binding) in bindings {
        let output = match binding {
            Binding::System(cable) => cable.resolve(samples),
            Binding::User { key, map, bounds } => {
                map.resolve_input(values.get(key).copied(), *bounds)
            }
        }
        .map_err(|e| format!("{name}: {e}"))?;
        let value = match output {
            None => None,
            Some(Output::Number(n)) => Some(n.to_string()),
            Some(Output::Color(v)) => Some(v.as_str().to_ascii_lowercase()),
            Some(Output::Flag(_) | Output::Choice(_)) => {
                return Err(format!("{name}: expected a CSS number or color"));
            }
        };
        if let Some(value) = value {
            write!(declarations, "{name}:{value} !important;").map_err(|e| e.to_string())?;
        }
    }
    if declarations.is_empty() {
        Ok(declarations)
    } else {
        Ok(format!(":root{{{declarations}}}"))
    }
}
