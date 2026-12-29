#[cfg(test)]
mod tests;

use super::contract::{Contract, Kind};
use rustix::fs::{AtFlags, Dir, Mode, OFlags, ResolveFlags, mkdirat, openat2, unlinkat};
use std::{collections::BTreeMap, fs::File, io, os::unix::fs::MetadataExt, path::Path};

// Reject special files after opening without blocking on a FIFO or acquiring a tty.
const READ_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::CLOEXEC)
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOCTTY);

pub(super) fn sibling(dir: &File, name: &str) -> io::Result<String> {
    if !name.ends_with(".signals.schema.json") {
        return Err(io::Error::other("expected a *.signals.schema.json sibling"));
    }
    read_local(dir, Path::new(name), 1 << 20, "1 MiB")
}

pub(super) fn read_local(dir: &File, name: &Path, limit: u64, label: &str) -> io::Result<String> {
    super::read(open_local(dir, name)?, limit, label)
}

pub(super) fn open_local(dir: &File, name: &Path) -> io::Result<File> {
    if name.file_name() != Some(name.as_os_str()) {
        return Err(io::Error::other("expected a local basename"));
    }
    let fd = openat2(
        dir,
        name,
        READ_FLAGS,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
    )?;
    Ok(File::from(fd))
}

pub(super) struct Store {
    data: File,
    events: BTreeMap<String, File>,
}

impl Store {
    pub(super) fn open(root: &Path, contract: &Contract) -> io::Result<Self> {
        if root.is_relative() {
            return Err(io::Error::other("runtime path must be absolute"));
        }
        let runtime = open_root(root)?;
        check_directory(&runtime, 0o077)?;
        let wallpaper = child(&runtime, "wallpaper")?;
        let id = child(&wallpaper, &contract.id)?;
        let version = child(&id, &format!("v{}", contract.version))?;
        let data = child(&version, "data")?;
        let event_root = child(&version, "events")?;
        let events = contract
            .signals
            .iter()
            .filter(|(_, signal)| signal.kind == Kind::Event)
            .map(|(key, _)| Ok((key.clone(), child(&event_root, key)?)))
            .collect::<io::Result<_>>()?;
        Ok(Self { data, events })
    }

    pub(super) fn data(&self, key: &str) -> io::Result<Option<String>> {
        match read_local(
            &self.data,
            Path::new(&format!("{key}.json")),
            64 << 10,
            "64 KiB",
        ) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            result => result.map(Some),
        }
    }

    pub(super) fn event(&self, key: &str) -> io::Result<Option<(String, String)>> {
        let events = self
            .events
            .get(key)
            .ok_or_else(|| io::Error::other("unknown event signal"))?;
        next_event(self, key, events)
    }

    pub(super) fn remove(&self, key: &str, file: &str) -> io::Result<()> {
        if !valid_event(file) {
            return Err(io::Error::other("invalid event file"));
        }
        let parent = self
            .events
            .get(key)
            .ok_or_else(|| io::Error::other("invalid event file"))?;
        let fd = openat2(
            parent,
            file,
            READ_FLAGS,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
        )?;
        if !File::from(fd).metadata()?.is_file() {
            return Err(io::Error::other("not a regular event file"));
        }
        Ok(unlinkat(parent, file, AtFlags::empty())?)
    }
}

fn open_root(path: &Path) -> io::Result<File> {
    path.components()
        .skip(1)
        .try_fold(File::open("/")?, |directory, component| {
            let std::path::Component::Normal(name) = component else {
                return Err(io::Error::other("invalid runtime path"));
            };
            open_directory(&directory, name)
        })
}

fn child(parent: &File, name: &str) -> io::Result<File> {
    match mkdirat(parent, name, Mode::from_raw_mode(0o700)) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
        Err(error) => return Err(error.into()),
    }
    let file = open_directory(parent, name)?;
    // The runtime root already excludes other users. A publisher may have
    // created descendants with umask 022; never accept shared writers.
    check_directory(&file, 0o022)?;
    Ok(file)
}

fn open_directory(parent: &File, name: impl rustix::path::Arg) -> io::Result<File> {
    Ok(File::from(openat2(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
    )?))
}

fn check_directory(file: &File, forbidden: u32) -> io::Result<()> {
    let metadata = file.metadata()?;
    if metadata.uid() != rustix::process::geteuid().as_raw() || metadata.mode() & forbidden != 0 {
        return Err(io::Error::other("runtime directory is not private"));
    }
    Ok(())
}

fn next_event(store: &Store, key: &str, events: &File) -> io::Result<Option<(String, String)>> {
    let mut dir = Dir::read_from(events)?;
    while let Some(entry) = dir.read().transpose()? {
        let name = entry.file_name().to_string_lossy().into_owned();
        match event_text(events, &name) {
            Ok(Some(text)) => return Ok(Some((name, text))),
            Err(error) => discard_event(store, key, &name, &error),
            Ok(None) => {}
        }
    }
    Ok(None)
}

fn event_text(events: &File, name: &str) -> Result<Option<String>, io::Error> {
    if !valid_event(name) {
        return Ok(None);
    }
    read_local(events, Path::new(name), 64 << 10, "64 KiB")
        .map(Some)
        .or_else(|error| match error.kind() {
            io::ErrorKind::InvalidData | io::ErrorKind::FileTooLarge => Err(error),
            _ => Ok(None),
        })
}

fn discard_event(store: &Store, key: &str, name: &str, error: &io::Error) {
    eprintln!(
        "reactive event {name}: {error}; discard: {:?}",
        store.remove(key, name)
    );
}

fn valid_event(name: &str) -> bool {
    name.strip_suffix(".json")
        .is_some_and(|uuid| uuid.len() == 36 && uuid.bytes().enumerate().all(valid_uuid_byte))
}

fn valid_uuid_byte((index, byte): (usize, u8)) -> bool {
    let dash = [8, 13, 18, 23].contains(&index);
    dash == (byte == b'-') && (dash || (byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()))
}
