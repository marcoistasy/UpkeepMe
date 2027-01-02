//! The discovery record types and the outside-world
//! traits each scanner reads through. Each trait is
//! per-entry, so one bad entry becomes a
//! [`ScanProblem`](crate::ScanProblem) and the other
//! entries are still returned.

use std::time::SystemTime;
use upkeepme_core::app::{App, RegistryHive, RegistryKeyRef, RegistryView, UninstallerType};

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

/// The answer to one read a leftover search makes:
/// found, not there, or could not be read. A failed read
/// is never empty, zero or false: it is `Unreadable` with
/// a reason, so a search reports unknown instead of
/// acting on a guess. Later leftover searches take only
/// the traits below, never `platform` or `std::fs`
/// directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOutcome<T> {
    Found(T),
    NotThere,
    Unreadable { reason: String },
}

impl<T> ReadOutcome<T> {
    pub fn found(value: T) -> Self {
        Self::Found(value)
    }

    pub fn not_there() -> Self {
        Self::NotThere
    }

    pub fn unreadable(reason: impl Into<String>) -> Self {
        Self::Unreadable {
            reason: reason.into(),
        }
    }

    /// Turn the found value with `f`, keeping not-there
    /// and unreadable as they are.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> ReadOutcome<U> {
        match self {
            Self::Found(value) => ReadOutcome::Found(f(value)),
            Self::NotThere => ReadOutcome::NotThere,
            Self::Unreadable { reason } => ReadOutcome::Unreadable { reason },
        }
    }
}

/// What a path is, without following a link: a junction
/// or symbolic link is [`EntryKind::Link`] itself, and a
/// search must not descend into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
    Link,
    Other,
}

/// One entry of a folder listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryEntry {
    pub name: String,
    pub path: String,
    pub kind: EntryKind,
    /// Whether the entry carries the Windows system
    /// attribute (`FILE_ATTRIBUTE_SYSTEM`). A search
    /// leaves such an entry alone, as BCU's
    /// `IsSystemDirectory` does.
    pub system: bool,
}

/// Folders and files, read one at a time. The real
/// version goes through `platform::leftover_reads`;
/// tests use a fake.
pub trait LeftoverFileSystem: Send + Sync {
    /// The kind of `path`, without following a link.
    fn entry_kind(&self, path: &str) -> ReadOutcome<EntryKind>;
    /// Every entry of `path`, in an order the search does
    /// not rely on. A folder that could not be read is
    /// `Unreadable`, never a partial list.
    fn list_folder(&self, path: &str) -> ReadOutcome<Vec<DirectoryEntry>>;
}

/// Shortcut targets, read one `.lnk` file at a time. The
/// real version goes through `platform::leftover_reads`.
pub trait ShortcutSource: Send + Sync {
    /// The target of the shortcut at `path`. A file that
    /// is not there is `NotThere`; a file that is not a
    /// shortcut, or whose target cannot be read, is
    /// `Unreadable`.
    fn resolve(&self, path: &str) -> ReadOutcome<String>;
}

/// One registry value's type, as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryValueType {
    Sz,
    ExpandSz,
    MultiSz,
    Dword,
    Qword,
    Binary,
    None,
}

/// One registry value's data, as written. `Text` keeps a
/// `REG_EXPAND_SZ` value unexpanded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryValueData {
    Text(String),
    MultiText(Vec<String>),
    Number(u64),
    Binary(Vec<u8>),
}

/// One registry value with its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryValue {
    pub value_type: RegistryValueType,
    pub data: RegistryValueData,
}

/// A registry key under one hive and view, by the subpath
/// below the hive root, such as
/// `Software\Microsoft\...`. The real version goes
/// through `platform::leftover_reads`, which opens the
/// current user's 32-bit view of `Software` through the
/// literal `WOW6432Node` path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryKeyPath {
    pub hive: RegistryHive,
    pub view: RegistryView,
    pub subpath: String,
}

impl RegistryKeyPath {
    /// The display path of the key, hive and subpath joined.
    pub fn full_path(&self) -> String {
        let hive = match self.hive {
            RegistryHive::LocalMachine => "HKEY_LOCAL_MACHINE",
            RegistryHive::CurrentUser => "HKEY_CURRENT_USER",
        };
        format!(r"{hive}\{}", self.subpath.trim_start_matches('\\'))
    }
}

/// Registry keys and values, read one at a time. The
/// real version goes through `platform::leftover_reads`.
pub trait RegistrySearchSource: Send + Sync {
    fn key_exists(&self, key: &RegistryKeyPath) -> ReadOutcome<()>;
    /// The subkey names under `key`.
    fn subkeys(&self, key: &RegistryKeyPath) -> ReadOutcome<Vec<String>>;
    /// The value names under `key`, with `""` for the
    /// default value.
    fn value_names(&self, key: &RegistryKeyPath) -> ReadOutcome<Vec<String>>;
    /// One value by name, or the default value when
    /// `name` is `None`.
    fn read_value(&self, key: &RegistryKeyPath, name: Option<&str>) -> ReadOutcome<RegistryValue>;
}

/// The clock, behind a trait so tests can fix the time.
pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;
}
