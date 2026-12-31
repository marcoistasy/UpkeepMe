//! Fakes for the discovery traits, for tests only.
//! They answer from what they were built with, and can
//! be told to fail for one entry, so a test can prove
//! that one bad entry does not lose the others.

use crate::{
    FileSystemSource, RegistryEntry, RegistrySource, ScanProblem, StorePackage, StorePackageSource,
    WindowsFeature, WindowsFeatureSource,
};
use std::collections::{HashMap, HashSet};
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
    features: HashMap<String, WindowsFeature>,
}

impl FakeFeatureSource {
    pub(crate) fn with_features(features: Vec<WindowsFeature>) -> Self {
        let mut source = Self {
            features: HashMap::new(),
        };
        for feature in features {
            source
                .features
                .insert(feature.feature_name.clone(), feature);
        }
        source
    }
}

impl WindowsFeatureSource for FakeFeatureSource {
    fn feature_names(&self) -> Result<Vec<String>, ScanProblem> {
        Ok(self.features.keys().cloned().collect())
    }

    fn read_feature(&self, feature_name: &str) -> Result<WindowsFeature, ScanProblem> {
        self.features.get(feature_name).cloned().ok_or_else(|| {
            ScanProblem::new("features", feature_name, "feature not present in fake")
        })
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
