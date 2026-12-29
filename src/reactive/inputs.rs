#[cfg(test)]
mod tests;

use super::files::Store;
use super::{
    CssValue, Values,
    contract::{Contract, Kind},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

pub(super) struct Inputs {
    contract: Contract,
    store: Store,
    values: Values,
    events: BTreeMap<String, (String, CssValue)>,
    delivered: BTreeSet<String>,
    gaps: BTreeSet<String>,
    invalid_data: BTreeSet<String>,
}

impl Inputs {
    pub(super) fn open(root: &Path, contract: Contract) -> io::Result<Self> {
        let store = Store::open(root, &contract)?;
        let values = contract
            .signals
            .iter()
            .filter_map(|(key, signal)| signal.default.clone().map(|v| (key.clone(), v)))
            .collect();
        Ok(Self {
            contract,
            store,
            values,
            events: BTreeMap::new(),
            delivered: BTreeSet::new(),
            gaps: BTreeSet::new(),
            invalid_data: BTreeSet::new(),
        })
    }

    pub(super) fn sample(&mut self) -> Values {
        let keys: Vec<_> = self.contract.signals.keys().cloned().collect();
        for key in keys {
            let kind = self.contract.signals[&key].kind;
            match kind {
                Kind::Data => self.sample_data(&key),
                Kind::Event => self.sample_event(&key),
            }
        }
        let mut values = self.values.clone();
        values.extend(
            self.events
                .iter()
                .filter(|(key, _)| !self.delivered.contains(*key))
                .map(|(key, (_, value))| (key.clone(), value.clone())),
        );
        values
    }

    fn sample_data(&mut self, key: &str) {
        let signal = &self.contract.signals[key];
        let result = match self.store.data(key) {
            Ok(None) => Ok(signal.default.clone()),
            Ok(Some(text)) => signal.decode(&text).map(Some),
            Err(error) => Err(error.to_string()),
        };
        match result {
            Ok(Some(value)) => {
                self.values.insert(key.into(), value);
            }
            Ok(None) => {
                self.values.remove(key);
            }
            Err(error) if self.invalid_data.insert(key.into()) => {
                eprintln!("reactive data {key}: {error}");
                return;
            }
            Err(_) => return,
        }
        self.invalid_data.remove(key);
    }

    fn sample_event(&mut self, key: &str) {
        if self.gaps.contains(key) || self.events.contains_key(key) {
            return;
        }
        match self.store.event(key) {
            Ok(Some((file, text))) => match self.contract.signals[key].decode(&text) {
                Ok(value) => {
                    self.events.insert(key.into(), (file, value));
                }
                Err(error) => {
                    eprintln!("reactive event {key}: {error}");
                    self.remove_event(key, &file);
                }
            },
            Ok(None) => {}
            Err(error) => eprintln!("reactive event {key}: {error}"),
        }
    }

    fn remove_event(&self, key: &str, file: &str) {
        if let Err(error) = self.store.remove(key, file) {
            eprintln!("reactive event {key}: failed removal: {error}");
        }
    }

    pub(super) fn ack(&mut self) {
        let completed_gap = self.gaps.clone();
        let delivered: Vec<_> = self
            .events
            .iter()
            .map(|(key, (file, _))| (key.clone(), file.clone()))
            .collect();
        for (key, file) in delivered {
            self.ack_event(&key, &file);
        }
        for key in completed_gap {
            self.gaps.remove(&key);
        }
    }

    fn ack_event(&mut self, key: &str, file: &str) {
        if self.delivered.insert(key.into()) {
            self.gaps.insert(key.into());
        }
        match self.store.remove(key, file) {
            Ok(()) => self.complete_event(key),
            Err(error) if error.kind() == io::ErrorKind::NotFound => self.complete_event(key),
            Err(error) => eprintln!("reactive event {key}: failed removal: {error}"),
        }
    }

    fn complete_event(&mut self, key: &str) {
        self.events.remove(key);
        self.delivered.remove(key);
    }
}
