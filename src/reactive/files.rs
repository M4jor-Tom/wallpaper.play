#[cfg(test)]
mod tests;

use super::contract::{Contract, Kind};
use rustix::fs::{AtFlags, Dir, Mode, OFlags, ResolveFlags, mkdirat, openat2, unlinkat};
use std::{collections::BTreeMap, fs::File, io, os::unix::fs::MetadataExt, path::Path};

pub(super) fn sibling(dir: &File, name: &str) -> io::Result<String> {
    if name.contains('/') || name.contains('\0') || !name.ends_with(".signals.schema.json") {
        return Err(io::Error::other("expected a *.signals.schema.json sibling"));
    }
    let fd = openat2(
        dir,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
    )?;
    super::read(File::from(fd), 1 << 20, "1 MiB")
}

pub(super) struct Store {
    data: File,
    events: BTreeMap<String, File>,
    signals: BTreeMap<String, Kind>,
}

impl Store {
    pub(super) fn open(root: &Path, contract: &Contract) -> io::Result<Self> {
        if root.is_relative() {
            return Err(io::Error::other("runtime path must be absolute"));
        }
        let runtime = open_root(root)?;
        private(&runtime)?;
        let wallpaper = child(&runtime, "wallpaper")?;
        let id = child(&wallpaper, &contract.id)?;
        let version = child(&id, &format!("v{}", contract.version))?;
        let data = child(&version, "data")?;
        let event_root = child(&version, "events")?;
        let signals = contract
            .signals
            .iter()
            .map(|(key, signal)| (key.clone(), signal.kind))
            .collect();
        let events = contract
            .signals
            .iter()
            .filter(|(_, signal)| signal.kind == Kind::Event)
            .map(|(key, _)| Ok((key.clone(), child(&event_root, key)?)))
            .collect::<io::Result<_>>()?;
        Ok(Self {
            data,
            events,
            signals,
        })
    }

    pub(super) fn data(&self, key: &str) -> io::Result<Option<String>> {
        self.value(key, Kind::Data)
    }

    pub(super) fn event(&self, key: &str) -> io::Result<Option<(String, String)>> {
        let events = self
            .events
            .get(key)
            .filter(|_| self.signals.get(key) == Some(&Kind::Event))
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
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
        )?;
        if !File::from(fd).metadata()?.is_file() {
            return Err(io::Error::other("not a regular event file"));
        }
        Ok(unlinkat(parent, file, AtFlags::empty())?)
    }

    fn value(&self, key: &str, kind: Kind) -> io::Result<Option<String>> {
        if self.signals.get(key) != Some(&kind) {
            return Err(io::Error::other("unknown data signal"));
        }
        match open_read(&self.data, &format!("{key}.json"), 64 << 10) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            result => result.map(Some),
        }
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
    private(&file)?;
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

fn private(file: &File) -> io::Result<()> {
    let metadata = file.metadata()?;
    if !metadata.is_dir()
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o077 != 0
    {
        return Err(io::Error::other("runtime directory is not private"));
    }
    Ok(())
}

fn open_read(parent: &File, name: &str, limit: u64) -> io::Result<String> {
    let fd = openat2(
        parent,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
    )?;
    super::read(File::from(fd), limit, "64 KiB")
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
    open_read(events, name, 64 << 10)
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
