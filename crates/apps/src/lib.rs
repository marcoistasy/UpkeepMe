//! Discovery, merging, uninstall commands, the queue,
//! leftovers and startup.
//!
//! Step 3a defined the record and the outside-world
//! traits; step 3b reads the uninstall registry through
//! them: [`PlatformRegistrySource`] adapts `platform`'s raw
//! entry reader, which handles hidden values, flags as
//! numbers or text, updates and protected names. Each
//! trait is per-entry, so one bad entry becomes a
//! [`ScanProblem`] and the other entries are still
//! returned. Store packages are read through
//! [`PlatformStoreSource`], Steam games through
//! [`PlatformSteamSource`] and Scoop through
//! [`PlatformScoopSource`]; Windows Features and
//! files still have only fakes.

use std::time::{Duration, SystemTime};
use upkeepme_core::app::{
    App, AppArchitecture, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, SizeSource,
    SizeValue, UninstallerType,
};

pub mod chocolatey_source;
pub mod directory;
pub mod features_source;
pub mod registry_source;
pub mod scoop_source;
pub mod steam_source;
pub mod store_source;
pub use chocolatey_source::PlatformChocolateySource;
pub use features_source::PlatformFeatureSource;
pub use registry_source::PlatformRegistrySource;
pub use scoop_source::PlatformScoopSource;
pub use steam_source::PlatformSteamSource;
pub use store_source::PlatformStoreSource;

#[cfg(test)]
mod chocolatey_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod directory_tests;
#[cfg(test)]
pub(crate) mod fakes;
#[cfg(test)]
mod features_tests;
#[cfg(test)]
mod ids_tests;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod registry_source_tests;
#[cfg(test)]
mod scanner_tests;
#[cfg(test)]
mod scoop_tests;
#[cfg(test)]
mod steam_tests;
#[cfg(test)]
mod store_tests;

/// One problem found while scanning: which source, which
/// entry, and why. A failed read is reported here and as
/// `Unknown` on the app, never as an empty list or a zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanProblem {
    /// The source that failed: `"registry"`, `"store"`,
    /// `"features"`, `"files"`.
    pub source: &'static str,
    /// The entry that failed, by key, package or name.
    pub target: String,
    pub reason: String,
}

impl ScanProblem {
    pub fn new(source: &'static str, target: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            source,
            target: target.into(),
            reason: reason.into(),
        }
    }
}

/// What a scanner found: the apps it could read, plus a
/// list of problems for the ones it could not. Problems
/// are not failure of the whole scan: one bad entry
/// never loses the others.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanResult {
    pub apps: Vec<App>,
    pub problems: Vec<ScanProblem>,
}

/// One uninstall registry entry, as read. Values that
/// were absent are `None`; `estimated_size` and
/// `install_date` keep their raw registry spellings
/// (BCU reads the size with `Convert.ToInt64`, so strings
/// occur, and the date is an eight-character `YYYYMMDD`,
/// sometimes `YYYYDDMM`) so a malformed value becomes
/// `Unknown` with a reason instead of being dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEntry {
    pub key: RegistryKeyRef,
    pub display_name: Option<String>,
    pub publisher: Option<String>,
    pub display_version: Option<String>,
    pub estimated_size: Option<String>,
    pub install_date: Option<String>,
    pub install_location: Option<String>,
    pub display_icon: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    pub modify_path: Option<String>,
    pub about_url: Option<String>,
    pub system_component: Option<bool>,
    pub is_update: Option<bool>,
    pub protected: Option<bool>,
    pub uninstaller_type: UninstallerType,
    /// One problem per value that could not be read, as
    /// `"FieldName: reason"`. The entry still scans.
    pub field_problems: Vec<String>,
}

/// The uninstall registry, read one entry at a time.
pub trait RegistrySource: Send + Sync {
    /// Every uninstall key in all four roots, plus one
    /// problem per root that could not be read. The keys
    /// from the roots that did read are still returned.
    fn uninstall_keys(&self) -> (Vec<RegistryKeyRef>, Vec<ScanProblem>);
    /// One entry by key. A read error is a problem for
    /// this entry only.
    fn read_entry(&self, key: &RegistryKeyRef) -> Result<RegistryEntry, ScanProblem>;
}

/// What a Store package's manifest says about external
/// content, ported from `Test-RemovableAppxManifest` in
/// Mole's `bin/uninstall.ps1` (GPL-3.0): no
/// `AllowExternalContent` node, or `false`/`0`, is
/// removable; any other value hides the package; a
/// manifest that cannot be read is "cannot tell".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreManifest {
    /// Removable: no `AllowExternalContent`, or `false`/`0`.
    Removable,
    /// `AllowExternalContent` is set to anything else.
    ExternalContent,
    /// The manifest could not be read, or has no
    /// `Properties` section: the evidence is unknown.
    CannotTell,
}

/// One Store package, as read. The full package name is
/// its stable identity; `short_name` is `Package.Id.Name`,
/// the part before the first `_`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePackage {
    pub package_name: String,
    pub short_name: String,
    /// The display name as read, which may be an
    /// `ms-resource:` reference.
    pub display_name: Option<String>,
    /// The `ms-resource:` name turned into a real name
    /// through `resources.pri`, when one was read and it
    /// resolved. `None` when the name was not an
    /// `ms-resource:` reference or it could not be turned
    /// into a real name.
    pub resolved_display_name: Option<String>,
    pub publisher: Option<String>,
    pub display_version: Option<String>,
    pub install_location: Option<String>,
    pub icon_source: Option<String>,
    pub uninstall_command: Option<String>,
    pub is_framework: bool,
    pub is_resource_package: bool,
    pub is_bundle: bool,
    pub signature_system: bool,
    /// The package status is disabled or not available.
    pub status_unavailable: bool,
    pub manifest: StoreManifest,
}

/// Mole's `$script:ProtectedPackageNames` in
/// `ref/mole/bin/uninstall.ps1` (GPL-3.0), in order.
/// These are listed and marked protected with no
/// unlock, unlike Mole, which hides them.
pub const PROTECTED_PACKAGE_NAMES: &[&str] = &[
    "Microsoft.WindowsStore",
    "Microsoft.StorePurchaseApp",
    "Microsoft.DesktopAppInstaller",
    "Microsoft.SecHealthUI",
    "Microsoft.GetHelp",
    "Microsoft.XboxGamingOverlay",
];

/// Why a Store package is hidden instead of listed,
/// following `Test-ListableAppxPackage` and
/// `Test-RemovableAppxManifest` in Mole's `bin/uninstall.ps1`
/// (GPL-3.0), except that protected package names are
/// listed and locked instead of hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiddenStoreReason {
    /// The package status is disabled or not available.
    Unavailable,
    Framework,
    ResourcePackage,
    Bundle,
    /// Signed as System.
    SystemSignature,
    /// The package name starts with `Microsoft.Windows.`.
    MicrosoftWindowsName,
    /// The install folder is the Windows folder or below it.
    InWindowsFolder,
    /// The manifest allows external content.
    ExternalContent,
}

/// A Store package that was hidden, with its reason.
/// Counts by reason are what a real scan reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenStorePackage {
    pub package_name: String,
    pub reason: HiddenStoreReason,
}

/// What a Store scan found: the listed apps, one problem
/// per package that failed to load, and every hidden
/// package with its reason. A failed package list is one
/// problem, not an empty success.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreScanResult {
    pub apps: Vec<App>,
    pub problems: Vec<ScanProblem>,
    pub hidden: Vec<HiddenStorePackage>,
}

/// Store packages, read one at a time.
pub trait StorePackageSource: Send + Sync {
    fn package_names(&self) -> Result<Vec<String>, ScanProblem>;
    fn read_package(&self, package_name: &str) -> Result<StorePackage, ScanProblem>;
}

/// One Windows Feature, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsFeature {
    pub feature_name: String,
    pub display_name: Option<String>,
    pub installed: bool,
    pub version: Option<String>,
}

/// Windows Features, read as one WMI listing. A
/// failed or timed-out query is one problem; there
/// is no partial list to fall back on.
pub trait WindowsFeatureSource: Send + Sync {
    fn listing(&self) -> Result<Vec<WindowsFeature>, ScanProblem>;
}

/// One Steam game, as read from its `appmanifest_*.acf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamGame {
    pub app_id: u32,
    pub name: Option<String>,
    /// The manifest `SizeOnDisk`, in bytes, when it parsed.
    pub size_on_disk: Option<u64>,
    pub install_dir: Option<String>,
}

/// What a Steam scan found. `root` is `None` when Steam
/// is not installed, which is an empty result with no
/// problem; `problems` carries one entry per library or
/// manifest that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamListing {
    pub root: Option<String>,
    pub games: Vec<SteamGame>,
    pub problems: Vec<ScanProblem>,
}

/// Steam, read from the registry and its library files.
/// A failed install-folder read is a problem for the
/// whole scan; individual libraries and manifests are
/// problems in the listing.
pub trait SteamSource: Send + Sync {
    fn listing(&self) -> Result<SteamListing, ScanProblem>;
}

/// One Scoop app, as read from its `current` folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoopApp {
    pub name: String,
    pub version: Option<String>,
    pub global: bool,
    pub homepage: Option<String>,
    pub install_dir: Option<String>,
}

/// What a Scoop scan found. `installed` is false when no
/// `shims\scoop.ps1` exists: then `apps` and `problems`
/// are both empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScoopListing {
    pub installed: bool,
    pub user_root: Option<String>,
    pub global_root: Option<String>,
    pub apps: Vec<ScoopApp>,
    pub problems: Vec<ScanProblem>,
}

/// Scoop, read from its own files without starting
/// PowerShell or `scoop` itself.
pub trait ScoopSource: Send + Sync {
    fn listing(&self) -> ScoopListing;
}

/// One Chocolatey package, as read from its `.nuspec`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChocolateyApp {
    pub id: String,
    pub title: Option<String>,
    pub version: Option<String>,
    pub authors: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub project_url: Option<String>,
    pub install_dir: Option<String>,
    pub is_itself: bool,
}

/// What a Chocolatey scan found. `installed` is false
/// when no `choco.exe` is found: then `apps` and
/// `problems` are both empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChocolateyListing {
    pub installed: bool,
    pub executable: Option<String>,
    pub apps: Vec<ChocolateyApp>,
    pub problems: Vec<ScanProblem>,
}

/// Chocolatey, read from `.nuspec` files without
/// starting `choco`.
pub trait ChocolateySource: Send + Sync {
    fn listing(&self) -> ChocolateyListing;
}

/// File system reads used by discovery: existence and
/// measured folder sizes. Real implementations go
/// through `platform`; tests use a fake.
pub trait FileSystemSource: Send + Sync {
    fn exists(&self, path: &str) -> Result<bool, ScanProblem>;
    /// The measured size of a folder, in bytes.
    fn directory_size(&self, path: &str) -> Result<u64, ScanProblem>;
}

/// The clock, behind a trait so tests can fix the time.
pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;
}

/// Scan the uninstall registry through `source`: every
/// entry that reads becomes an app, every entry that
/// does not becomes a problem, and a failed key list is
/// one problem rather than an empty success.
pub fn scan_registry(source: &dyn RegistrySource) -> ScanResult {
    let mut result = ScanResult::default();
    let (keys, key_problems) = source.uninstall_keys();
    result.problems.extend(key_problems);
    for key in keys {
        match source.read_entry(&key) {
            Ok(entry) => {
                for reason in &entry.field_problems {
                    result.problems.push(ScanProblem::new(
                        "registry",
                        key.full_path(),
                        reason.clone(),
                    ));
                }
                if let Some(app) = app_from_registry_entry(entry) {
                    result.apps.push(app);
                }
            }
            Err(problem) => result.problems.push(problem),
        }
    }
    result
}

/// Scan Store packages through `source`: every package
/// that reads and is listable becomes an app, every
/// package that fails to load becomes a problem while
/// the rest are still listed, and every hidden package
/// is recorded with its reason. `windows_root` is the
/// Windows folder (`SystemRoot`); when it is unknown the
/// in-Windows-folder check cannot fire.
///
/// Hiding follows `Test-ListableAppxPackage` and
/// `Test-RemovableAppxManifest` in Mole's `bin/uninstall.ps1`
/// (GPL-3.0), with two differences recorded in
/// `docs/PARITY.md`: a package whose manifest cannot be
/// read is kept and marked `external_content_unknown`
/// instead of hidden, and the six protected package
/// names are listed with `protected` and
/// `protected_never_unlock` instead of hidden. The
/// precedence is status, framework, resource, bundle,
/// protected names (kept), System signature,
/// `Microsoft.Windows.`, Windows folder, then external
/// content.
pub fn scan_store(source: &dyn StorePackageSource, windows_root: Option<&str>) -> StoreScanResult {
    let mut result = StoreScanResult::default();
    let names = match source.package_names() {
        Ok(names) => names,
        Err(problem) => {
            result.problems.push(problem);
            return result;
        }
    };
    for name in names {
        match source.read_package(&name) {
            Ok(package) => {
                if let Some(reason) = hidden_store_reason(&package, windows_root) {
                    result.hidden.push(HiddenStorePackage {
                        package_name: package.package_name.clone(),
                        reason,
                    });
                } else {
                    result.apps.push(app_from_store_package(package));
                }
            }
            Err(problem) => result.problems.push(problem),
        }
    }
    result
}

/// Scan Steam games through `source`: every game that
/// reads becomes an app with BCU's `Steam App <id>`
/// rating id, and the Steam client itself becomes one
/// more app. A failed install-folder read is one
/// problem; a library or manifest that cannot be read
/// is a problem while the rest still list. Steam not
/// installed is an empty result with no problem.
///
/// Port of `SteamFactory` and `SteamHelper` (BCU,
/// Apache-2.0), reading files instead of running the
/// helper. The client size is BCU's fixed 700 MiB
/// estimate, never a measurement of the folder that
/// contains the games.
pub fn scan_steam(source: &dyn SteamSource) -> ScanResult {
    let mut result = ScanResult::default();
    let listing = match source.listing() {
        Ok(listing) => listing,
        Err(problem) => {
            result.problems.push(problem);
            return result;
        }
    };
    result.problems.extend(listing.problems);
    for game in &listing.games {
        result
            .apps
            .push(app_from_steam_game(game, listing.root.as_deref()));
    }
    if let Some(root) = &listing.root {
        result.apps.push(steam_client_app(root));
    }
    result
}

/// Scan Scoop through `source`: Scoop itself first, then
/// every app it found. Not installed is an empty result
/// with no problem; a damaged manifest is a problem in
/// the listing while the other apps still list.
///
/// Port of `ScoopFactory` (BCU, Apache-2.0), reading
/// the files instead of running `scoop export` through
/// PowerShell. Uninstall commands keep BCU's shape
/// (`powershell.exe -NoProfile -ex unrestricted
/// "<user root>\shims\scoop.ps1" uninstall <name>`,
/// `--global` for global apps); Phase 4 decides how
/// they are launched.
pub fn scan_scoop(source: &dyn ScoopSource) -> ScanResult {
    let mut result = ScanResult::default();
    let listing = source.listing();
    result.problems.extend(listing.problems);
    if !listing.installed {
        return result;
    }
    if let Some(user_root) = &listing.user_root {
        result.apps.push(scoop_client_app(user_root));
    }
    for app in &listing.apps {
        result
            .apps
            .push(app_from_scoop_app(app, listing.user_root.as_deref()));
    }
    result
}

/// Scan Chocolatey through `source`: every package that
/// reads becomes an app with BCU's `Choco <id>` rating
/// id. Not installed is an empty result with no problem;
/// a damaged `.nuspec` is a problem while the other
/// packages still list. BCU runs `choco`; this reads
/// `.nuspec` files instead (see `docs/PARITY.md`).
pub fn scan_chocolatey(source: &dyn ChocolateySource) -> ScanResult {
    let mut result = ScanResult::default();
    let listing = source.listing();
    result.problems.extend(listing.problems);
    if !listing.installed {
        return result;
    }
    for package in &listing.apps {
        result.apps.push(app_from_chocolatey_package(
            package,
            listing.executable.as_deref(),
        ));
    }
    result
}

/// Scan Windows Features through `source`: enabled
/// features only, as BCU's `WindowsFeatureFactory`
/// does, with the Dism commands from `DismTools`.
/// A failed query is one problem, not an empty list.
/// The query itself is bounded by `platform`'s
/// 40-second limit on a worker thread.
pub fn scan_features(source: &dyn WindowsFeatureSource) -> ScanResult {
    let mut result = ScanResult::default();
    let features = match source.listing() {
        Ok(features) => features,
        Err(problem) => {
            result.problems.push(problem);
            return result;
        }
    };
    for feature in features.into_iter().filter(|feature| feature.installed) {
        result.apps.push(app_from_windows_feature(&feature));
    }
    result
}

fn app_from_windows_feature(feature: &WindowsFeature) -> App {
    let rating_id = format!("WindowsFeature_{}", feature.feature_name);
    let name = feature
        .display_name
        .as_deref()
        .filter(|display| !display.trim().is_empty())
        .map(|display| KnownOrUnknown::known(display.trim().to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::known(feature.feature_name.trim().to_owned()));
    let mut app = App::from_source(AppSource::WindowsFeature, &rating_id, name);
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::WindowsFeature;
    app.publisher = KnownOrUnknown::known("Microsoft Corporation".to_owned());
    // Port of `DismTools.GetDismUninstallString`:
    // `/quiet` goes after `/norestart` for the quiet
    // command only.
    app.uninstall_command = KnownOrUnknown::known(format!(
        "Dism.exe /norestart /online /disable-feature /featurename=\"{}\"",
        feature.feature_name
    ));
    app.quiet_command = KnownOrUnknown::known(format!(
        "Dism.exe /norestart /quiet /online /disable-feature /featurename=\"{}\"",
        feature.feature_name
    ));
    app
}

fn app_from_chocolatey_package(package: &ChocolateyApp, executable: Option<&str>) -> App {
    let rating_id = format!("Choco {}", package.id);
    let name = package
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .map(|title| KnownOrUnknown::known(title.trim().to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::known(package.id.trim().to_owned()));
    let mut app = App::from_source(AppSource::Chocolatey, &rating_id, name);
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::Chocolatey;
    app.publisher = text(package.authors.clone());
    app.version = text(package.version.clone());
    app.web_link = text(package.project_url.clone());
    app.install_folder = text(package.install_dir.clone());
    app.uninstall_command = match executable {
        Some(executable) => {
            KnownOrUnknown::known(format!("\"{executable}\" uninstall {} -y -r", package.id))
        }
        None => KnownOrUnknown::unknown("choco.exe location is unknown"),
    };
    app
}

fn scoop_uninstall_command(user_root: Option<&str>, name: &str, global: bool) -> Option<String> {
    let user_root = user_root?;
    let mut command = format!(
        "powershell.exe -NoProfile -ex unrestricted \"{user_root}\\shims\\scoop.ps1\" uninstall {name}"
    );
    if global {
        command.push_str(" --global");
    }
    Some(command)
}

fn scoop_client_app(user_root: &str) -> App {
    let mut app = App::from_source(
        AppSource::Scoop,
        "Scoop",
        KnownOrUnknown::known("Scoop".to_owned()),
    );
    app.rating_id = Some("Scoop".to_owned());
    app.uninstaller_type = UninstallerType::PowerShell;
    app.install_folder = KnownOrUnknown::known(user_root.to_owned());
    app.uninstall_command = text(scoop_uninstall_command(Some(user_root), "scoop", false));
    app.web_link = KnownOrUnknown::known("https://github.com/ScoopInstaller/Scoop".to_owned());
    app
}

fn app_from_scoop_app(record: &ScoopApp, user_root: Option<&str>) -> App {
    let rating_id = format!("Scoop {}", record.name);
    let mut app = App::from_source(
        AppSource::Scoop,
        &rating_id,
        KnownOrUnknown::known(record.name.trim().to_owned()),
    );
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::PowerShell;
    app.version = text(record.version.clone());
    app.web_link = text(record.homepage.clone());
    app.install_folder = text(record.install_dir.clone());
    app.uninstall_command = text(scoop_uninstall_command(
        user_root,
        &record.name,
        record.global,
    ));
    app
}

fn app_from_steam_game(game: &SteamGame, root: Option<&str>) -> App {
    let rating_id = format!("Steam App {}", game.app_id);
    let name = game
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .map(|name| KnownOrUnknown::known(name.trim().to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::unknown("appmanifest has no name"));
    let mut app = App::from_source(AppSource::Steam, &rating_id, name);
    app.rating_id = Some(rating_id);
    app.uninstaller_type = UninstallerType::Steam;
    app.install_folder = text(game.install_dir.clone());
    app.size = match game.size_on_disk {
        Some(bytes) => KnownOrUnknown::known(SizeValue {
            bytes,
            source: SizeSource::Estimated,
        }),
        None => KnownOrUnknown::unknown("SizeOnDisk could not be read"),
    };
    if let Some(root) = root {
        app.uninstall_command = KnownOrUnknown::known(format!(
            "\"{root}\\Steam.exe\" steam://uninstall/{}",
            game.app_id
        ));
    }
    app
}

/// BCU's Steam client entry: the install folder, its
/// `uninstall.exe`, `Valve Corporation`, the fixed
/// 700 MiB estimate and the `Steam` rating id.
fn steam_client_app(root: &str) -> App {
    let mut app = App::from_source(
        AppSource::Steam,
        "Steam",
        KnownOrUnknown::known("Steam".to_owned()),
    );
    app.rating_id = Some("Steam".to_owned());
    app.publisher = KnownOrUnknown::known("Valve Corporation".to_owned());
    app.size = KnownOrUnknown::known(SizeValue {
        bytes: 700 * 1024 * 1024,
        source: SizeSource::Estimated,
    });
    app.install_folder = KnownOrUnknown::known(root.to_owned());
    app.uninstall_command = KnownOrUnknown::known(format!("{root}\\uninstall.exe"));
    app.icon_source = KnownOrUnknown::known(format!("{root}\\Steam.exe"));
    app.web_link = KnownOrUnknown::known("http://steampowered.com/".to_owned());
    app.uninstaller_type = UninstallerType::Nsis;
    app
}

fn hidden_store_reason(
    package: &StorePackage,
    windows_root: Option<&str>,
) -> Option<HiddenStoreReason> {
    if package.status_unavailable {
        return Some(HiddenStoreReason::Unavailable);
    }
    if package.is_framework {
        return Some(HiddenStoreReason::Framework);
    }
    if package.is_resource_package {
        return Some(HiddenStoreReason::ResourcePackage);
    }
    if package.is_bundle {
        return Some(HiddenStoreReason::Bundle);
    }
    if PROTECTED_PACKAGE_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&package.short_name))
    {
        // Listed and locked, never hidden: see `scan_store`.
        return None;
    }
    if package.signature_system {
        return Some(HiddenStoreReason::SystemSignature);
    }
    if package
        .short_name
        .get(.."Microsoft.Windows.".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Microsoft.Windows."))
    {
        return Some(HiddenStoreReason::MicrosoftWindowsName);
    }
    if let (Some(root), Some(location)) = (windows_root, package.install_location.as_deref())
        && path_is_at_or_below(location, root)
    {
        return Some(HiddenStoreReason::InWindowsFolder);
    }
    if package.manifest == StoreManifest::ExternalContent {
        return Some(HiddenStoreReason::ExternalContent);
    }
    None
}

/// Whether `path` is `prefix` itself or below it,
/// comparing whole segments case-insensitively, so
/// `C:\Windows2` is not below `C:\Windows`.
fn path_is_at_or_below(path: &str, prefix: &str) -> bool {
    fn segments(value: &str) -> Vec<&str> {
        value
            .trim_matches(['\\', '/', '"', ' '])
            .split(['\\', '/'])
            .filter(|segment| !segment.is_empty())
            .collect()
    }
    let path = segments(path);
    let prefix = segments(prefix);
    !prefix.is_empty()
        && prefix.len() <= path.len()
        && prefix
            .iter()
            .zip(&path)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

fn app_from_store_package(package: StorePackage) -> App {
    let protected = PROTECTED_PACKAGE_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&package.short_name));
    let mut app = App::from_package(&package.package_name, store_display_name(&package));
    // A publisher that is still `ms-resource:` text is
    // unknown, never shown.
    app.publisher = usable_name(package.publisher.as_deref())
        .map(|publisher| KnownOrUnknown::known(publisher.to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::unknown("publisher could not be resolved"));
    app.icon_source = text(package.icon_source);
    app.version = text(package.display_version);
    app.install_folder = text(package.install_location);
    app.uninstall_command = text(package.uninstall_command);
    app.protected = protected;
    app.protected_never_unlock = protected;
    app.external_content_unknown = package.manifest == StoreManifest::CannotTell;
    app
}

/// The first usable name: the `resources.pri` resolution
/// of an `ms-resource:` name, then the name as read when
/// it is not an `ms-resource:` reference, then the
/// package name. Never returns `ms-resource:` text.
fn store_display_name(package: &StorePackage) -> KnownOrUnknown<String> {
    for candidate in [&package.resolved_display_name, &package.display_name] {
        if let Some(name) = usable_name(candidate.as_deref()) {
            return KnownOrUnknown::known(name.to_owned());
        }
    }
    if let Some(name) = usable_name(Some(&package.short_name)) {
        return KnownOrUnknown::known(name.to_owned());
    }
    KnownOrUnknown::unknown("display name could not be resolved")
}

/// A non-empty, non-`ms-resource:` name, trimmed.
fn usable_name(value: Option<&str>) -> Option<&str> {
    let value = value?.trim();
    (!value.is_empty()
        && !value
            .get(.."ms-resource:".len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ms-resource:")))
    .then_some(value)
}

/// A bare key: no name, no publisher and no command. BCU
/// drops it; a key with a publisher or a command but no
/// name is kept and labelled with its key name instead.
fn is_bare_entry(entry: &RegistryEntry) -> bool {
    let blank = |value: &Option<String>| value.as_deref().is_none_or(|text| text.trim().is_empty());
    blank(&entry.display_name)
        && blank(&entry.publisher)
        && blank(&entry.uninstall_string)
        && blank(&entry.quiet_uninstall_string)
}

fn app_from_registry_entry(entry: RegistryEntry) -> Option<App> {
    if is_bare_entry(&entry) {
        return None;
    }
    let key = entry.key.clone();
    // BCU's DisplayName falls back to the registry key name
    // when no name was read.
    let name = match entry.display_name.as_deref() {
        Some(name) if !name.trim().is_empty() => KnownOrUnknown::known(name.trim().to_owned()),
        _ => KnownOrUnknown::known(key.subkey.clone()),
    };
    let mut app = App::from_registry_key(key, name);
    app.publisher = text(entry.publisher);
    app.version = text(entry.display_version);
    app.size = size_from_registry(entry.estimated_size);
    app.install_date = date_from_registry(entry.install_date);
    app.install_folder = text(entry.install_location);
    app.uninstall_command = text(entry.uninstall_string);
    app.quiet_command = text(entry.quiet_uninstall_string);
    app.modify_command = text(entry.modify_path);
    app.icon_source = text(entry.display_icon);
    app.web_link = text(entry.about_url);
    app.system_component = entry.system_component.unwrap_or(false);
    app.is_update = entry.is_update.unwrap_or(false);
    app.protected = entry.protected.unwrap_or(false);
    app.uninstaller_type = entry.uninstaller_type;
    app.architecture = match entry.key.view {
        upkeepme_core::app::RegistryView::View64 => AppArchitecture::X64,
        upkeepme_core::app::RegistryView::View32 => AppArchitecture::X86,
    };
    app.current_user_only = entry.key.hive == RegistryHive::CurrentUser;
    Some(app)
}

/// A plain text value: trimmed, and `Unknown` with a
/// reason when absent or blank.
fn text(value: Option<String>) -> KnownOrUnknown<String> {
    match value {
        Some(value) if !value.trim().is_empty() => KnownOrUnknown::known(value.trim().to_owned()),
        _ => KnownOrUnknown::unknown("value is missing or blank"),
    }
}

/// The registry `EstimatedSize`, in kilobytes: a number
/// as a string is accepted, as BCU accepts it. A value
/// above the signed DWORD range reads back negative (in
/// the references, a signed `int` or a text spelling of
/// one), so a negative number in the signed range wraps
/// by 2^32, as Mole's `Get-EstimatedSizeKB` does. A
/// non-number, a more negative value or an overflow is
/// `Unknown`, never zero.
fn size_from_registry(raw: Option<String>) -> KnownOrUnknown<SizeValue> {
    let Some(raw) = raw else {
        return KnownOrUnknown::unknown("EstimatedSize value is missing");
    };
    let Ok(signed) = raw.trim().parse::<i64>() else {
        return KnownOrUnknown::unknown(format!("EstimatedSize value {raw:?} is not a number"));
    };
    let kilobytes = if signed >= 0 {
        signed as u64
    } else if signed >= i32::MIN as i64 {
        (signed as i32 as u32) as u64
    } else {
        return KnownOrUnknown::unknown(format!(
            "EstimatedSize value {raw:?} is negative and does not fit a DWORD"
        ));
    };
    if kilobytes == 0 {
        return KnownOrUnknown::unknown(format!(
            "EstimatedSize value {raw:?} is 0, which is not a measured size"
        ));
    }
    match kilobytes.checked_mul(1024) {
        Some(bytes) => KnownOrUnknown::known(SizeValue {
            bytes,
            source: SizeSource::Registry,
        }),
        None => KnownOrUnknown::unknown(format!(
            "EstimatedSize value {raw:?} is too large to convert from kilobytes"
        )),
    }
}

/// The registry `InstallDate`: eight digits, `YYYYMMDD`,
/// with BCU's fallback to `YYYYDDMM` when the first
/// reading is not a real date. Anything else is
/// `Unknown`, never the epoch.
fn date_from_registry(raw: Option<String>) -> KnownOrUnknown<SystemTime> {
    let Some(raw) = raw else {
        return KnownOrUnknown::unknown("InstallDate value is missing");
    };
    let bytes = raw.as_bytes();
    if raw.len() != 8 || !bytes.iter().all(|byte| byte.is_ascii_digit()) {
        return KnownOrUnknown::unknown(format!(
            "InstallDate value {raw:?} is not an eight-digit date"
        ));
    }
    let digits = |start: usize| raw[start..start + 2].parse::<u32>().unwrap_or(0);
    let year = raw[..4].parse::<i64>().unwrap_or(0);
    let first = digits(4);
    let second = digits(6);
    for (month, day) in [(first, second), (second, first)] {
        if valid_date(year, month, day) {
            let seconds = days_from_civil(year, month, day) * 86_400;
            let when = if seconds >= 0 {
                SystemTime::UNIX_EPOCH + Duration::from_secs(seconds as u64)
            } else {
                SystemTime::UNIX_EPOCH - Duration::from_secs((-seconds) as u64)
            };
            return KnownOrUnknown::known(when);
        }
    }
    KnownOrUnknown::unknown(format!("InstallDate value {raw:?} is not a YYYYMMDD date"))
}

fn valid_date(year: i64, month: u32, day: u32) -> bool {
    (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Days from 1970-01-01 to a civil date, using the
/// Howard Hinnant `days_from_civil` algorithm.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let month_prime = ((month + 9) % 12) as i64;
    let day_of_year = (153 * month_prime + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
