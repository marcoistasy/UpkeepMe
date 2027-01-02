//! Fakes for the discovery traits, for tests only.
//! They answer from what they were built with, and can
//! be told to fail for one entry, so a test can prove
//! that one bad entry does not lose the others.

use crate::{
    DirectoryEntry, EntryKind, FileSystemSource, LeftoverFileSystem, ReadOutcome, RegistryEntry,
    RegistryKeyPath, RegistrySearchSource, RegistrySource, RegistryValue, ScanProblem,
    ShortcutSource, StorePackage, StorePackageSource, WindowsFeature, WindowsFeatureSource,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::SystemTime;
use upkeepme_core::app::RegistryKeyRef;

/// A registry whose entries are supplied by the test.
pub(crate) struct FakeRegistrySource {
    // Insertion order, so a scan returns apps in the
    // order the test supplied them.
    entries: Vec<RegistryEntry>,
    failing: HashSet<String>,
    keys_error: Option<String>,
    location_problem: Option<String>,
}

impl FakeRegistrySource {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            failing: HashSet::new(),
            keys_error: None,
            location_problem: None,
        }
    }

    pub(crate) fn with_entries(entries: Vec<RegistryEntry>) -> Self {
        Self {
            entries,
            failing: HashSet::new(),
            keys_error: None,
            location_problem: None,
        }
    }

    /// Make reading this key fail, as a bad registry value.
    pub(crate) fn failing_key(mut self, key: &RegistryKeyRef) -> Self {
        self.failing.insert(key.full_path());
        self
    }

    /// Make the key list itself fail.
    pub(crate) fn keys_error(mut self, reason: &str) -> Self {
        self.keys_error = Some(reason.to_owned());
        self
    }

    /// Make one registry location unreadable, alongside
    /// the good keys.
    pub(crate) fn location_problem(mut self, reason: &str) -> Self {
        self.location_problem = Some(reason.to_owned());
        self
    }
}

impl RegistrySource for FakeRegistrySource {
    fn uninstall_keys(&self) -> (Vec<RegistryKeyRef>, Vec<ScanProblem>) {
        if let Some(reason) = &self.keys_error {
            return (
                Vec::new(),
                vec![ScanProblem::new(
                    "registry",
                    "uninstall roots",
                    reason.clone(),
                )],
            );
        }
        let mut problems = Vec::new();
        if let Some(reason) = &self.location_problem {
            problems.push(ScanProblem::new(
                "registry",
                "uninstall roots",
                reason.clone(),
            ));
        }
        (
            self.entries.iter().map(|entry| entry.key.clone()).collect(),
            problems,
        )
    }

    fn read_entry(&self, key: &RegistryKeyRef) -> Result<RegistryEntry, ScanProblem> {
        let target = key.full_path();
        if self.failing.contains(&target) {
            return Err(ScanProblem::new(
                "registry",
                target,
                "entry could not be read",
            ));
        }
        self.entries
            .iter()
            .find(|entry| entry.key.full_path() == target)
            .cloned()
            .ok_or_else(|| ScanProblem::new("registry", target, "entry not present in fake"))
    }
}

/// Store packages supplied by the test, in the order
/// they were supplied, so a scan returns them in that
/// order like a real enumeration would.
pub(crate) struct FakeStoreSource {
    packages: Vec<StorePackage>,
    failing: HashSet<String>,
    names_error: Option<String>,
}

impl FakeStoreSource {
    pub(crate) fn with_packages(packages: Vec<StorePackage>) -> Self {
        Self {
            packages,
            failing: HashSet::new(),
            names_error: None,
        }
    }

    pub(crate) fn failing_package(mut self, package_name: &str) -> Self {
        self.failing.insert(package_name.to_owned());
        self
    }

    /// Make the package name list itself fail.
    pub(crate) fn names_error(mut self, reason: &str) -> Self {
        self.names_error = Some(reason.to_owned());
        self
    }
}

impl StorePackageSource for FakeStoreSource {
    fn package_names(&self) -> Result<Vec<String>, ScanProblem> {
        if let Some(reason) = &self.names_error {
            return Err(ScanProblem::new("store", "package names", reason.clone()));
        }
        Ok(self
            .packages
            .iter()
            .map(|package| package.package_name.clone())
            .collect())
    }

    fn read_package(&self, package_name: &str) -> Result<StorePackage, ScanProblem> {
        if self.failing.contains(package_name) {
            return Err(ScanProblem::new(
                "store",
                package_name,
                "package could not be read",
            ));
        }
        self.packages
            .iter()
            .find(|package| package.package_name == package_name)
            .cloned()
            .ok_or_else(|| ScanProblem::new("store", package_name, "package not present in fake"))
    }
}

/// Windows Features supplied by the test.
pub(crate) struct FakeFeatureSource {
    features: Vec<WindowsFeature>,
    listing_error: Option<String>,
}

impl FakeFeatureSource {
    pub(crate) fn with_features(features: Vec<WindowsFeature>) -> Self {
        Self {
            features,
            listing_error: None,
        }
    }

    /// Make the feature listing itself fail.
    pub(crate) fn listing_error(mut self, reason: &str) -> Self {
        self.listing_error = Some(reason.to_owned());
        self
    }
}

impl WindowsFeatureSource for FakeFeatureSource {
    fn listing(&self) -> Result<Vec<WindowsFeature>, ScanProblem> {
        if let Some(reason) = &self.listing_error {
            return Err(ScanProblem::new(
                "features",
                "Win32_OptionalFeature",
                reason.clone(),
            ));
        }
        Ok(self.features.clone())
    }
}

/// A file system that exists and has sizes only where
/// the test put them.
pub(crate) struct FakeFileSystem {
    existing: HashSet<String>,
    sizes: HashMap<String, u64>,
}

impl FakeFileSystem {
    pub(crate) fn new() -> Self {
        Self {
            existing: HashSet::new(),
            sizes: HashMap::new(),
        }
    }

    pub(crate) fn existing(mut self, path: &str) -> Self {
        self.existing.insert(path.to_owned());
        self
    }

    pub(crate) fn size_of(mut self, path: &str, bytes: u64) -> Self {
        self.existing.insert(path.to_owned());
        self.sizes.insert(path.to_owned(), bytes);
        self
    }
}

impl FileSystemSource for FakeFileSystem {
    fn exists(&self, path: &str) -> Result<bool, ScanProblem> {
        Ok(self.existing.contains(path))
    }

    fn directory_size(&self, path: &str) -> Result<u64, ScanProblem> {
        self.sizes
            .get(path)
            .copied()
            .ok_or_else(|| ScanProblem::new("files", path, "folder size could not be measured"))
    }
}

/// A pretend file system for leftover searches: kinds and
/// folder listings are supplied by the test, and a path can
/// be told to be unreadable. Anything not put in is not
/// there.
pub(crate) struct FakeLeftoverFileSystem {
    kinds: HashMap<String, EntryKind>,
    folders: HashMap<String, Vec<DirectoryEntry>>,
    failing: HashSet<String>,
}

impl FakeLeftoverFileSystem {
    pub(crate) fn new() -> Self {
        Self {
            kinds: HashMap::new(),
            folders: HashMap::new(),
            failing: HashSet::new(),
        }
    }

    pub(crate) fn entry(mut self, path: &str, kind: EntryKind) -> Self {
        self.kinds.insert(path.to_owned(), kind);
        self
    }

    pub(crate) fn children(mut self, path: &str, entries: Vec<DirectoryEntry>) -> Self {
        self.folders.insert(path.to_owned(), entries);
        self
    }

    pub(crate) fn unreadable(mut self, path: &str) -> Self {
        self.failing.insert(path.to_owned());
        self
    }
}

impl LeftoverFileSystem for FakeLeftoverFileSystem {
    fn entry_kind(&self, path: &str) -> ReadOutcome<EntryKind> {
        if self.failing.contains(path) {
            return ReadOutcome::unreadable("pretend read failed");
        }
        match self.kinds.get(path) {
            Some(kind) => ReadOutcome::found(*kind),
            None => ReadOutcome::not_there(),
        }
    }

    fn list_folder(&self, path: &str) -> ReadOutcome<Vec<DirectoryEntry>> {
        if self.failing.contains(path) {
            return ReadOutcome::unreadable("pretend read failed");
        }
        match self.folders.get(path) {
            Some(entries) => ReadOutcome::found(entries.clone()),
            None => ReadOutcome::not_there(),
        }
    }
}

/// A pretend shortcut source: targets are supplied by the
/// test, and a path can be told to be unreadable. Anything
/// not put in is not there.
pub(crate) struct FakeShortcutSource {
    targets: HashMap<String, String>,
    failing: HashSet<String>,
}

impl FakeShortcutSource {
    pub(crate) fn new() -> Self {
        Self {
            targets: HashMap::new(),
            failing: HashSet::new(),
        }
    }

    pub(crate) fn target(mut self, path: &str, target: &str) -> Self {
        self.targets.insert(path.to_owned(), target.to_owned());
        self
    }

    pub(crate) fn failing(mut self, path: &str) -> Self {
        self.failing.insert(path.to_owned());
        self
    }
}

impl ShortcutSource for FakeShortcutSource {
    fn resolve(&self, path: &str) -> ReadOutcome<String> {
        if self.failing.contains(path) {
            return ReadOutcome::unreadable("pretend read failed");
        }
        match self.targets.get(path) {
            Some(target) => ReadOutcome::found(target.clone()),
            None => ReadOutcome::not_there(),
        }
    }
}

/// A stable identity for a fake registry key: hive, view
/// and subpath, case-insensitively, as the registry does.
fn registry_key_id(key: &RegistryKeyPath) -> String {
    key.full_path().to_lowercase()
}

/// A pretend registry for leftover searches. Keys are
/// known when the test put them in, with subkeys and
/// values; a key or a single value can be told to be
/// unreadable. `value_names` comes from the values put
/// in, with `""` for the default value, in sorted order.
pub(crate) struct FakeRegistrySearchSource {
    keys: HashSet<String>,
    subkeys: HashMap<String, Vec<String>>,
    values: BTreeMap<(String, Option<String>), RegistryValue>,
    failing_keys: HashSet<String>,
    failing_values: HashSet<(String, Option<String>)>,
}

impl FakeRegistrySearchSource {
    pub(crate) fn new() -> Self {
        Self {
            keys: HashSet::new(),
            subkeys: HashMap::new(),
            values: BTreeMap::new(),
            failing_keys: HashSet::new(),
            failing_values: HashSet::new(),
        }
    }

    pub(crate) fn with_key(mut self, key: &RegistryKeyPath) -> Self {
        self.keys.insert(registry_key_id(key));
        self
    }

    pub(crate) fn with_subkeys(mut self, key: &RegistryKeyPath, subkeys: Vec<&str>) -> Self {
        self.keys.insert(registry_key_id(key));
        self.subkeys.insert(
            registry_key_id(key),
            subkeys.into_iter().map(str::to_owned).collect(),
        );
        self
    }

    pub(crate) fn with_value(
        mut self,
        key: &RegistryKeyPath,
        name: Option<&str>,
        value: RegistryValue,
    ) -> Self {
        let id = registry_key_id(key);
        self.keys.insert(id.clone());
        self.values.insert((id, name.map(str::to_owned)), value);
        self
    }

    pub(crate) fn with_unreadable_key(mut self, key: &RegistryKeyPath) -> Self {
        self.failing_keys.insert(registry_key_id(key));
        self
    }

    pub(crate) fn with_unreadable_value(
        mut self,
        key: &RegistryKeyPath,
        name: Option<&str>,
    ) -> Self {
        self.failing_values
            .insert((registry_key_id(key), name.map(str::to_owned)));
        self
    }

    fn key_known(&self, key: &RegistryKeyPath) -> bool {
        self.keys.contains(&registry_key_id(key))
    }

    fn key_unreadable(&self, key: &RegistryKeyPath) -> Option<ReadOutcome<()>> {
        if self.failing_keys.contains(&registry_key_id(key)) {
            Some(ReadOutcome::unreadable("pretend read failed"))
        } else {
            None
        }
    }
}

impl RegistrySearchSource for FakeRegistrySearchSource {
    fn key_exists(&self, key: &RegistryKeyPath) -> ReadOutcome<()> {
        if let Some(unreadable) = self.key_unreadable(key) {
            return unreadable;
        }
        if self.key_known(key) {
            ReadOutcome::found(())
        } else {
            ReadOutcome::not_there()
        }
    }

    fn subkeys(&self, key: &RegistryKeyPath) -> ReadOutcome<Vec<String>> {
        if let Some(unreadable) = self.key_unreadable(key) {
            return unreadable.map(|_| Vec::new());
        }
        if !self.key_known(key) {
            return ReadOutcome::not_there();
        }
        ReadOutcome::found(
            self.subkeys
                .get(&registry_key_id(key))
                .cloned()
                .unwrap_or_default(),
        )
    }

    fn value_names(&self, key: &RegistryKeyPath) -> ReadOutcome<Vec<String>> {
        if let Some(unreadable) = self.key_unreadable(key) {
            return unreadable.map(|_| Vec::new());
        }
        if !self.key_known(key) {
            return ReadOutcome::not_there();
        }
        let id = registry_key_id(key);
        let mut names: Vec<String> = self
            .values
            .iter()
            .filter(|((key_id, _), _)| *key_id == id)
            .map(|((_, name), _)| name.clone().unwrap_or_default())
            .collect();
        names.sort();
        ReadOutcome::found(names)
    }

    fn read_value(&self, key: &RegistryKeyPath, name: Option<&str>) -> ReadOutcome<RegistryValue> {
        let id = registry_key_id(key);
        if self.failing_keys.contains(&id)
            || self
                .failing_values
                .contains(&(id.clone(), name.map(str::to_owned)))
        {
            return ReadOutcome::unreadable("pretend read failed");
        }
        if !self.key_known(key) {
            return ReadOutcome::not_there();
        }
        match self.values.get(&(id, name.map(str::to_owned))) {
            Some(value) => ReadOutcome::found(value.clone()),
            None => ReadOutcome::not_there(),
        }
    }
}

/// A clock fixed at the time it was made with.
pub(crate) struct FakeClock {
    now: SystemTime,
}

impl FakeClock {
    pub(crate) fn at(now: SystemTime) -> Self {
        Self { now }
    }
}

impl crate::Clock for FakeClock {
    fn now(&self) -> SystemTime {
        self.now
    }
}
