//! The real Store package source: `platform`'s
//! `PackageManager` listing behind the
//! [`StorePackageSource`] trait.
//!
//! The listing is enumerated once per source instance
//! and cached, because [`StorePackageSource`] reads
//! one package at a time and re-enumerating for each
//! would list the whole inventory again for every
//! package. A package that fails to load is kept in
//! the cache as a failure, so `scan_store` records it
//! as a problem while the rest are still listed.
//! `read_store_packages` in `platform`, which `safety`
//! uses, is left as it is.

use crate::{ScanProblem, StoreManifest, StorePackage, StorePackageSource};
use std::sync::OnceLock;

/// The current user's Store packages, listed once.
pub struct PlatformStoreSource {
    cache: OnceLock<Result<platform::StoreEnumeration, platform::PlatformError>>,
}

impl PlatformStoreSource {
    pub fn new() -> Self {
        Self {
            cache: OnceLock::new(),
        }
    }

    fn enumeration(&self) -> Result<&platform::StoreEnumeration, ScanProblem> {
        self.cache
            .get_or_init(platform::enumerate_store_packages)
            .as_ref()
            .map_err(|err| {
                ScanProblem::new(
                    "store",
                    "Store packages",
                    format!("{}: {}", err.operation, err.target),
                )
            })
    }
}

impl Default for PlatformStoreSource {
    fn default() -> Self {
        Self::new()
    }
}

impl StorePackageSource for PlatformStoreSource {
    fn package_names(&self) -> Result<Vec<String>, ScanProblem> {
        let enumeration = self.enumeration()?;
        let mut names: Vec<String> = enumeration
            .packages
            .iter()
            .map(|package| package.package_name.clone())
            .collect();
        names.extend(enumeration.failures.iter().map(|(name, _)| name.clone()));
        Ok(names)
    }

    fn read_package(&self, package_name: &str) -> Result<StorePackage, ScanProblem> {
        let enumeration = self.enumeration()?;
        if let Some(raw) = enumeration
            .packages
            .iter()
            .find(|package| package.package_name == package_name)
        {
            return Ok(StorePackage {
                package_name: raw.package_name.clone(),
                short_name: raw.short_name.clone(),
                display_name: raw.display_name.clone(),
                resolved_display_name: raw.resolved_display_name.clone(),
                publisher: raw.publisher.clone(),
                display_version: raw.display_version.clone(),
                install_location: raw.install_location.clone(),
                icon_source: raw.icon_source.clone(),
                uninstall_command: None,
                is_framework: raw.is_framework,
                is_resource_package: raw.is_resource_package,
                is_bundle: raw.is_bundle,
                signature_system: raw.signature_system,
                status_unavailable: raw.status_unavailable,
                manifest: match raw.manifest {
                    platform::ManifestEvidence::Removable => StoreManifest::Removable,
                    platform::ManifestEvidence::ExternalContent => StoreManifest::ExternalContent,
                    platform::ManifestEvidence::CannotTell => StoreManifest::CannotTell,
                },
            });
        }
        if let Some((_, err)) = enumeration
            .failures
            .iter()
            .find(|(name, _)| name == package_name)
        {
            return Err(ScanProblem::new(
                "store",
                package_name,
                format!("{}: {}", err.operation, err.target),
            ));
        }
        Err(ScanProblem::new(
            "store",
            package_name,
            "package not in the current user's Store list",
        ))
    }
}
