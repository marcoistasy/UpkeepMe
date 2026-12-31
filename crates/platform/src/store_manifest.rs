//! Pure reading of a Store package's `AppxManifest.xml`:
//! the `Properties` display name, publisher display name,
//! logo and `AllowExternalContent`, plus the
//! `ms-resource:` candidate keys `resources.pri` is asked
//! for. No Windows calls, so every rule is tested
//! directly.
//!
//! Behaviour port of `TryGetAppManifest`, `ExtractDisplayName`
//! and `ExtractDisplayIcon` in
//! `ref/bcu/source/StoreAppHelper/AppManager.cs` (BCU,
//! Apache-2.0) and of `Test-RemovableAppxManifest` in
//! `ref/mole/bin/uninstall.ps1` (Mole, GPL-3.0): the
//! `Package`/`Properties` lookup uses local names, so a
//! namespace prefix does not matter, and
//! `AllowExternalContent` absent, `false` or `0` is
//! removable while any other value is not. Mole's
//! `Get-AppxPackageManifest` is replaced by reading the
//! file BCU reads, `AppxManifest.xml` in the install
//! folder.

use std::path::{Path, PathBuf};

/// What a manifest says about external content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestEvidence {
    /// No `AllowExternalContent`, or `false` / `0`.
    Removable,
    /// `AllowExternalContent` is set to anything else.
    ExternalContent,
    /// The manifest could not be read, or has no
    /// `Properties` section: the evidence is unknown.
    CannotTell,
}

/// The `Properties` section of one manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestProperties {
    pub display_name: Option<String>,
    pub publisher_display_name: Option<String>,
    pub logo: Option<String>,
    pub evidence: ManifestEvidence,
}

/// Read and parse `AppxManifest.xml` in `install_dir`.
/// `None` when the file cannot be read or has no
/// `Properties` section: callers mark the evidence
/// "cannot tell" instead of guessing.
pub fn read_manifest(install_dir: &Path) -> Option<ManifestProperties> {
    let text = std::fs::read_to_string(install_dir.join("AppxManifest.xml")).ok()?;
    parse_manifest(&text)
}

/// Parse the `Properties` section of a manifest text.
/// `None` when there is no `Properties` element.
pub fn parse_manifest(text: &str) -> Option<ManifestProperties> {
    let inner = crate::xml::section_inner(text, "Properties")?;
    let mut properties = ManifestProperties {
        display_name: crate::xml::child_text(inner, "DisplayName"),
        publisher_display_name: crate::xml::child_text(inner, "PublisherDisplayName"),
        logo: crate::xml::child_text(inner, "Logo"),
        evidence: ManifestEvidence::Removable,
    };
    if let Some(value) = crate::xml::child_text(inner, "AllowExternalContent") {
        properties.evidence = if value.eq_ignore_ascii_case("false") || value == "0" {
            ManifestEvidence::Removable
        } else {
            ManifestEvidence::ExternalContent
        };
    }
    Some(properties)
}

/// The `resources.pri` keys BCU asks for an `ms-resource:`
/// name, in BCU's order: the last segment under
/// `resources/`, then the path after the first segment,
/// then the name as written. Empty when `raw` is not an
/// `ms-resource:` reference.
pub fn ms_resource_candidates(raw: &str, short_name: &str) -> Vec<String> {
    let Some(rest) = raw
        .get(.."ms-resource:".len())
        .filter(|prefix| prefix.eq_ignore_ascii_case("ms-resource:"))
        .map(|_| &raw["ms-resource:".len()..])
    else {
        return Vec::new();
    };
    // The authority (package name) is the first component;
    // BCU's second key is the path after it, as written.
    let mut segments = rest.split('/').filter(|segment| !segment.is_empty());
    if segments.next().is_none() {
        return Vec::new();
    }
    let mut keys = Vec::new();
    if let Some(last) = rest.rsplit('/').next().filter(|s| !s.is_empty()) {
        keys.push(format!("ms-resource://{short_name}/resources/{last}"));
    }
    let rest_path = segments.collect::<Vec<_>>().join("/");
    if !rest_path.is_empty() {
        keys.push(format!("ms-resource://{short_name}/{rest_path}"));
    }
    keys.push(raw.to_owned());
    keys
}

/// The logo file BCU would show: the logo itself, then
/// its `scale-100` variant, then the `en-us` variant.
/// BCU stops there, but many packages ship only a larger
/// size, so those are tried last. `None` when none exist.
pub fn display_icon_path(install_dir: &Path, logo: &str) -> Option<PathBuf> {
    let candidate = install_dir.join(logo);
    if candidate.is_file() {
        return Some(candidate);
    }
    let scaled = candidate.with_extension("scale-100.png");
    if scaled.is_file() {
        return Some(scaled);
    }
    let localized = install_dir.join("en-us").join(logo);
    let localized = localized.with_extension("scale-100.png");
    if localized.is_file() {
        return Some(localized);
    }
    // Sharp enough first: `Logo.scale-200.png`, or the same
    // name in a `scale-200` folder.
    ["200", "150", "125", "400", "100"]
        .iter()
        .flat_map(|scale| {
            let beside = candidate.with_extension(format!("scale-{scale}.png"));
            let folder = candidate
                .parent()
                .zip(candidate.file_name())
                .map(|(parent, name)| parent.join(format!("scale-{scale}")).join(name));
            [Some(beside), folder]
        })
        .flatten()
        .find(|path| path.is_file())
}
