//! A reactive wallpaper is one immutable SVG snapshot and typed CSS outputs.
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
use wallpaper_studio_ui::{Samples, bindings::Cable};

type Bindings = BTreeMap<String, Cable>;

pub struct Artwork {
    svg: glib::Bytes,
    bindings: Bindings,
}

fn read(file: File, mib: u64) -> io::Result<String> {
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut text = String::new();
    let limit = mib << 20;
    file.take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(io::Error::other(format!("input exceeds {mib} MiB")));
    }
    Ok(text)
}

fn extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
}

fn referenced(directory: &File, path: &Path) -> io::Result<String> {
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
    // Check containment during the open, not in a racy canonicalize-then-open pair.
    let fd = openat2(
        directory,
        path,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS,
    )?;
    read(fd.into(), 16)
}

pub fn load(path: &Path) -> io::Result<Artwork> {
    let (text, profile) = if extension(path, "json") {
        let parent = File::open(path.with_file_name("."))?;
        let profile = profile::parse(&read(File::open(path)?, 1)?)?;
        let text = referenced(&parent, &profile.svg)
            .map_err(|e| io::Error::other(format!("{}: {e}", profile.svg.display())))?;
        (text, Some(profile))
    } else if extension(path, "svg") {
        (read(File::open(path)?, 16)?, None)
    } else {
        return Err(io::Error::other("expected a reactive .svg or .json"));
    };
    let mut bindings = xml::parse(&text).map_err(io::Error::other)?;
    if let Some(profile) = profile {
        profile::apply(profile, &mut bindings)?;
    }
    Ok(Artwork {
        svg: glib::Bytes::from_owned(text.into_bytes()),
        bindings,
    })
}

fn stylesheet(bindings: &Bindings, samples: &Samples) -> Result<String, String> {
    let mut declarations = String::new();
    for (name, cable) in bindings {
        if let Some(value) = cable
            .css_value(samples)
            .map_err(|e| format!("{name}: {e}"))?
        {
            write!(declarations, "{name}:{value} !important;").map_err(|e| e.to_string())?;
        }
    }
    if declarations.is_empty() {
        Ok(declarations)
    } else {
        Ok(format!(":root{{{declarations}}}"))
    }
}
