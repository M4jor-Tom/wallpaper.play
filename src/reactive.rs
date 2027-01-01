//! A reactive wallpaper is one immutable SVG snapshot and typed CSS outputs.
mod contract;
mod css;
mod files;
mod inputs;
mod live;
mod mappings;
pub use live::Live;
#[cfg(test)]
mod tests;
mod xml;

use contract::CssValue;
use gtk::glib;
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::Path,
};
use wallpaper_bind::Sampler;

type Values = BTreeMap<String, CssValue>;

pub struct Artwork {
    svg: glib::Bytes,
    mappings: mappings::Mappings,
    inputs: Option<inputs::Inputs>,
}

impl Artwork {
    fn sampler(&self) -> Option<Sampler> {
        let (sources, events) = mappings::needs(&self.mappings);
        (!self.mappings.is_empty()).then(|| Sampler::default().only(&sources, &events))
    }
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

pub fn is_reactive_svg(path: &Path) -> bool {
    extension(path, "svg")
        && path
            .file_stem()
            .is_some_and(|stem| extension(Path::new(stem), "reactive"))
}

pub fn load(path: &Path) -> io::Result<Artwork> {
    let root = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
    load_at(path, root.as_deref())
}

fn load_at(path: &Path, runtime: Option<&Path>) -> io::Result<Artwork> {
    if !extension(path, "svg") {
        return Err(io::Error::other("expected .svg"));
    }
    let parent = File::from(openat2(
        CWD,
        path.with_file_name("."),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )?);
    let name = Path::new(path.file_name().unwrap_or_default());
    let text = files::read_local(&parent, name, 16 << 20, "16 MiB")?;
    let mut contract = xml::parse(&text, &parent).map_err(io::Error::other)?;
    let mappings = if is_reactive_svg(name) {
        let sibling = name.with_extension("json");
        mappings::load(&parent, &sibling, &mut contract)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", sibling.display())))?
    } else {
        mappings::Mappings::new()
    };
    let inputs = if contract.signals.is_empty() {
        None
    } else {
        let root = runtime
            .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is required for signal inputs"))?;
        Some(inputs::Inputs::open(root, contract)?)
    };
    Ok(Artwork {
        svg: glib::Bytes::from_owned(text.into_bytes()),
        mappings,
        inputs,
    })
}
