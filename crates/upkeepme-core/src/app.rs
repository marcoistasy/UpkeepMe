//! The app record: one found app, as plain types.
//!
//! Port of `ApplicationUninstallerEntry` and `UninstallerType`
//! in `ref/bcu/source/UninstallTools/` (BCU, Apache-2.0; a
//! behaviour port). Derived values in BCU are not stored
//! here: `QuietUninstallPossible` (a quiet string, or an
//! Msiexec app with a bundle key), `UninstallPossible`, the
//! trimmed display name and publisher, and the certificate
//! are computed from the stored fields later. The stable
//! `id` is the registry key or full package name, never the
//! display name: two apps can share a name.
//!
//! A field that could not be read is
//! `KnownOrUnknown::Unknown` with a reason, never an empty
//! string, zero or `false` standing in for it. Size records
//! where it came from: the registry's `EstimatedSize`
//! (kilobytes in BCU) or a measurement of the folder.

use std::time::SystemTime;

/// A field that was read, or a reason it could not be.
/// Unknown is its own value: it is never an empty string,
/// a zero, or a `false` standing in for a failed read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnownOrUnknown<T> {
    /// The value, as read.
    Known(T),
    /// Not read, with the reason.
    Unknown { reason: String },
}

impl<T> KnownOrUnknown<T> {
    /// A value that was read.
    pub fn known(value: T) -> Self {
        Self::Known(value)
    }

    /// A value that could not be read, with the reason.
    pub fn unknown(reason: impl Into<String>) -> Self {
        Self::Unknown {
            reason: reason.into(),
        }
    }

    /// Whether the value was read.
    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known(_))
    }

    /// The value, when it was read.
    pub fn as_known(&self) -> Option<&T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown { .. } => None,
        }
    }
}

/// Where a size came from: the registry's `EstimatedSize`
/// (in kilobytes in BCU, converted when read) or a
/// measurement of the install folder. A source that
/// reports its own estimate (Steam's `SizeOnDisk`, or
/// BCU's fixed estimate for the Steam client, whose
/// folder must never be measured) is `Estimated`: it is
/// neither a registry value nor a measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeSource {
    /// The registry's `EstimatedSize` value.
    Registry,
    /// Measured from the install folder.
    Measured,
    /// An estimate reported by the source itself.
    Estimated,
}

/// A known size, with its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeValue {
    /// The size in bytes.
    pub bytes: u64,
    /// Where the size came from.
    pub source: SizeSource,
}

/// The kind of uninstaller, ported in order from BCU's
/// `UninstallerType`. `Unknown` is the value before
/// detection has run; detection is a later step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallerType {
    /// Not detected yet.
    Unknown,
    /// `msiexec`.
    Msiexec,
    /// Inno Setup.
    InnoSetup,
    /// Handed to Steam.
    Steam,
    /// NSIS.
    Nsis,
    /// InstallShield.
    InstallShield,
    /// `SdbInst`.
    SdbInst,
    /// A Windows Feature.
    WindowsFeature,
    /// A Windows Update.
    WindowsUpdate,
    /// A Store package.
    StoreApp,
    /// Removed by deleting its folder.
    SimpleDelete,
    /// A Chocolatey package.
    Chocolatey,
    /// An Oculus app (not in version 1, kept for parity).
    Oculus,
    /// A PowerShell uninstaller.
    PowerShell,
}

/// Where an app was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// An uninstall registry entry.
    Registry,
    /// A Store package.
    Store,
    /// A Steam game.
    Steam,
    /// A Scoop package.
    Scoop,
    /// A Chocolatey package.
    Chocolatey,
    /// A Windows Feature.
    WindowsFeature,
    /// A folder on disk with no registry entry.
    Unregistered,
}

/// The machine type, ported from BCU's `MachineType`:
/// `X86` is 32-bit and `X64` is 64-bit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppArchitecture {
    /// Not read, with the reason.
    Unknown { reason: String },
    /// 32-bit.
    X86,
    /// 64-bit.
    X64,
    /// IA-64.
    Ia64,
    /// ARM64.
    Arm64,
}

/// Which registry hive a key lives under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryHive {
    /// `HKEY_LOCAL_MACHINE`.
    LocalMachine,
    /// `HKEY_CURRENT_USER`.
    CurrentUser,
}

/// The registry view a key was read through. The two views
/// of a hive are separate inventories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryView {
    /// The 64-bit view.
    View64,
    /// The 32-bit (WOW6432Node) view.
    View32,
}

/// One uninstall registry key: a leaf subkey under an
/// uninstall root. Keeping every key an app was found under
/// matters for Phase 5, which re-reads each of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryKeyRef {
    pub hive: RegistryHive,
    pub view: RegistryView,
    /// The leaf subkey name, for example `{1234...}`.
    pub subkey: String,
}

impl RegistryKeyRef {
    /// The full registry path of this key, for example
    /// `HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{...}`
    /// for a 32-bit entry. This is the stable ID for a
    /// registry app.
    pub fn full_path(&self) -> String {
        let hive = match self.hive {
            RegistryHive::LocalMachine => "HKEY_LOCAL_MACHINE",
            RegistryHive::CurrentUser => "HKEY_CURRENT_USER",
        };
        let base = match self.view {
            RegistryView::View64 => r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            RegistryView::View32 => {
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
            }
        };
        format!(r"{hive}\{base}\{}", self.subkey)
    }

    /// The stable ID for this key: its full registry path.
    pub fn stable_id(&self) -> String {
        self.full_path()
    }
}

/// One found app. Every field BCU stores is here, as a
/// known value or an unknown with a reason; the flags
/// mirror `IsUpdate`, `SystemComponent`, `IsProtected`,
/// `IsRegistered` (stored negated as `not_registered`) and
/// whether the app is only registered for the current
/// user. `registry_keys` and `package_names` keep every
/// identity the app was found under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// Stable ID: a registry key's full path, or a Store
    /// package's full package name. Never the display name.
    pub id: String,
    /// Display name. BCU falls back to the registry key
    /// name when no name was read; the scanner applies
    /// that, this type stores what the scanner decided.
    pub name: KnownOrUnknown<String>,
    pub publisher: KnownOrUnknown<String>,
    pub version: KnownOrUnknown<String>,
    pub size: KnownOrUnknown<SizeValue>,
    pub install_date: KnownOrUnknown<SystemTime>,
    pub install_folder: KnownOrUnknown<String>,
    pub uninstall_command: KnownOrUnknown<String>,
    pub quiet_command: KnownOrUnknown<String>,
    pub modify_command: KnownOrUnknown<String>,
    /// The icon source as written (`DisplayIcon`).
    pub icon_source: KnownOrUnknown<String>,
    pub source: AppSource,
    pub uninstaller_type: UninstallerType,
    pub architecture: AppArchitecture,
    /// The web link (`AboutUrl`).
    pub web_link: KnownOrUnknown<String>,
    /// BCU's factory-set `RatingId` for entries whose
    /// factory assigns one (Steam `Steam App <id>`,
    /// Scoop, Chocolatey and Windows Features), or
    /// `None` when the entry has none. Step 3e fills
    /// it in; scoring uses it before falling back to
    /// the registry key name.
    pub rating_id: Option<String>,
    pub is_update: bool,
    pub system_component: bool,
    pub protected: bool,
    /// True when this app must never be unlocked, unlike
    /// ordinary protected apps which can be unlocked one
    /// at a time: Mole's protected Store package names
    /// (step 3d). Only Store apps set this.
    pub protected_never_unlock: bool,
    /// True when a Store package's manifest could not be
    /// read, so whether it allows external content is
    /// unknown ("cannot tell"). Only Store apps set this.
    pub external_content_unknown: bool,
    /// True when the app has no uninstall registry entry.
    pub not_registered: bool,
    /// True when the app is registered only for the
    /// current user (a `HKEY_CURRENT_USER` entry, or a
    /// Store package read for this user).
    pub current_user_only: bool,
    /// Every registry key this app was found under.
    pub registry_keys: Vec<RegistryKeyRef>,
    /// Every full package name this app was found under.
    pub package_names: Vec<String>,
}

impl App {
    /// An app found under one registry key, with every
    /// other field unknown until the scanner fills it in.
    /// The ID is the key's full path; the architecture
    /// follows the view the key was read through (64-bit
    /// view, 64-bit app; 32-bit view, 32-bit app), as
    /// BCU's registry factory does.
    pub fn from_registry_key(key: RegistryKeyRef, name: KnownOrUnknown<String>) -> Self {
        let architecture = match key.view {
            RegistryView::View64 => AppArchitecture::X64,
            RegistryView::View32 => AppArchitecture::X86,
        };
        Self {
            id: key.stable_id(),
            name,
            publisher: KnownOrUnknown::unknown("not read yet"),
            version: KnownOrUnknown::unknown("not read yet"),
            size: KnownOrUnknown::unknown("not read yet"),
            install_date: KnownOrUnknown::unknown("not read yet"),
            install_folder: KnownOrUnknown::unknown("not read yet"),
            uninstall_command: KnownOrUnknown::unknown("not read yet"),
            quiet_command: KnownOrUnknown::unknown("not read yet"),
            modify_command: KnownOrUnknown::unknown("not read yet"),
            icon_source: KnownOrUnknown::unknown("not read yet"),
            source: AppSource::Registry,
            uninstaller_type: UninstallerType::Unknown,
            architecture,
            web_link: KnownOrUnknown::unknown("not read yet"),
            rating_id: None,
            is_update: false,
            system_component: false,
            protected: false,
            protected_never_unlock: false,
            external_content_unknown: false,
            not_registered: false,
            current_user_only: key.hive == RegistryHive::CurrentUser,
            registry_keys: vec![key],
            package_names: Vec::new(),
        }
    }

    /// An app found by any other source (Steam, Scoop,
    /// Chocolatey, Windows Features), with every other field
    /// unknown until the scanner fills it in. The ID is the
    /// source's stable identity (a `Steam App <id>`, a
    /// `Scoop <name>`, a `Choco <id>` or a
    /// `WindowsFeature_<name>`), never the display name.
    pub fn from_source(source: AppSource, id: &str, name: KnownOrUnknown<String>) -> Self {
        Self {
            id: id.to_owned(),
            name,
            publisher: KnownOrUnknown::unknown("not read yet"),
            version: KnownOrUnknown::unknown("not read yet"),
            size: KnownOrUnknown::unknown("not read yet"),
            install_date: KnownOrUnknown::unknown("not read yet"),
            install_folder: KnownOrUnknown::unknown("not read yet"),
            uninstall_command: KnownOrUnknown::unknown("not read yet"),
            quiet_command: KnownOrUnknown::unknown("not read yet"),
            modify_command: KnownOrUnknown::unknown("not read yet"),
            icon_source: KnownOrUnknown::unknown("not read yet"),
            source,
            uninstaller_type: UninstallerType::Unknown,
            architecture: AppArchitecture::Unknown {
                reason: "not detected yet".to_owned(),
            },
            web_link: KnownOrUnknown::unknown("not read yet"),
            rating_id: None,
            is_update: false,
            system_component: false,
            protected: false,
            protected_never_unlock: false,
            external_content_unknown: false,
            not_registered: false,
            current_user_only: false,
            registry_keys: Vec::new(),
            package_names: Vec::new(),
        }
    }

    /// An app found as a Store package, with every other
    /// field unknown until the scanner fills it in. The ID
    /// is the full package name.
    pub fn from_package(package_name: &str, name: KnownOrUnknown<String>) -> Self {
        Self {
            id: package_name.to_owned(),
            name,
            publisher: KnownOrUnknown::unknown("not read yet"),
            version: KnownOrUnknown::unknown("not read yet"),
            size: KnownOrUnknown::unknown("not read yet"),
            install_date: KnownOrUnknown::unknown("not read yet"),
            install_folder: KnownOrUnknown::unknown("not read yet"),
            uninstall_command: KnownOrUnknown::unknown("not read yet"),
            quiet_command: KnownOrUnknown::unknown("not read yet"),
            modify_command: KnownOrUnknown::unknown("not read yet"),
            icon_source: KnownOrUnknown::unknown("not read yet"),
            source: AppSource::Store,
            uninstaller_type: UninstallerType::StoreApp,
            architecture: AppArchitecture::Unknown {
                reason: "not detected yet".to_owned(),
            },
            web_link: KnownOrUnknown::unknown("not read yet"),
            rating_id: None,
            is_update: false,
            system_component: false,
            protected: false,
            protected_never_unlock: false,
            external_content_unknown: false,
            not_registered: false,
            current_user_only: true,
            registry_keys: Vec::new(),
            package_names: vec![package_name.to_owned()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn key(hive: RegistryHive, view: RegistryView, subkey: &str) -> RegistryKeyRef {
        RegistryKeyRef {
            hive,
            view,
            subkey: subkey.to_owned(),
        }
    }

    #[test]
    fn known_and_unknown_keep_the_reason() {
        let known: KnownOrUnknown<String> = KnownOrUnknown::known("Acme".to_owned());
        assert!(known.is_known());
        assert_eq!(known.as_known(), Some(&"Acme".to_owned()));
        let unknown: KnownOrUnknown<String> =
            KnownOrUnknown::unknown("DisplayName value is missing");
        assert!(!unknown.is_known());
        assert_eq!(unknown.as_known(), None);
        assert_eq!(
            unknown,
            KnownOrUnknown::Unknown {
                reason: "DisplayName value is missing".to_owned()
            }
        );
    }

    #[test]
    fn size_records_whether_it_came_from_the_registry_or_a_measurement() {
        let registry = KnownOrUnknown::known(SizeValue {
            bytes: 1_048_576,
            source: SizeSource::Registry,
        });
        assert_eq!(
            registry.as_known().map(|s| s.source),
            Some(SizeSource::Registry)
        );
        let measured = KnownOrUnknown::known(SizeValue {
            bytes: 900,
            source: SizeSource::Measured,
        });
        assert_eq!(
            measured.as_known().map(|s| s.source),
            Some(SizeSource::Measured)
        );
        let unknown: KnownOrUnknown<SizeValue> =
            KnownOrUnknown::unknown("EstimatedSize is not a number");
        assert!(!unknown.is_known());
    }

    #[test]
    fn registry_key_full_path_names_the_view_it_was_read_through() {
        assert_eq!(
            key(RegistryHive::LocalMachine, RegistryView::View64, "{ABC}").full_path(),
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{ABC}"
        );
        assert_eq!(
            key(RegistryHive::CurrentUser, RegistryView::View32, "Acme").full_path(),
            r"HKEY_CURRENT_USER\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Acme"
        );
    }

    #[test]
    fn stable_ids_come_from_the_key_or_package_name_never_the_display_name() {
        let first = App::from_registry_key(
            key(RegistryHive::LocalMachine, RegistryView::View64, "{ONE}"),
            KnownOrUnknown::known("Same Name".to_owned()),
        );
        let second = App::from_registry_key(
            key(RegistryHive::LocalMachine, RegistryView::View64, "{TWO}"),
            KnownOrUnknown::known("Same Name".to_owned()),
        );
        assert_ne!(first.id, second.id);
        assert!(first.id.contains("{ONE}"));
        assert!(second.id.contains("{TWO}"));
        let package = App::from_package(
            "Acme.App_1.0.0.0_x64__publisher",
            KnownOrUnknown::known("Same Name".to_owned()),
        );
        assert_eq!(package.id, "Acme.App_1.0.0.0_x64__publisher");
        assert_eq!(
            package.package_names,
            vec!["Acme.App_1.0.0.0_x64__publisher"]
        );
    }

    #[test]
    fn every_registry_key_and_package_name_is_kept() {
        let mut app = App::from_registry_key(
            key(RegistryHive::LocalMachine, RegistryView::View64, "{ONE}"),
            KnownOrUnknown::known("Acme".to_owned()),
        );
        app.registry_keys.push(key(
            RegistryHive::CurrentUser,
            RegistryView::View32,
            "{ONE}",
        ));
        app.package_names
            .push("Acme.App_1.0.0.0_x64__publisher".to_owned());
        assert_eq!(app.registry_keys.len(), 2);
        assert_eq!(app.package_names.len(), 1);
        assert_eq!(app.registry_keys[1].hive, RegistryHive::CurrentUser);
    }

    #[test]
    fn a_registry_app_defaults_to_unread_fields_not_to_empty_or_zero() {
        let app = App::from_registry_key(
            key(RegistryHive::LocalMachine, RegistryView::View64, "{ONE}"),
            KnownOrUnknown::unknown("DisplayName value is missing"),
        );
        assert!(!app.name.is_known());
        assert!(!app.size.is_known());
        assert!(!app.install_date.is_known());
        assert!(!app.publisher.is_known());
        assert!(!app.install_folder.is_known());
        assert!(!app.uninstall_command.is_known());
        assert!(!app.quiet_command.is_known());
        assert!(!app.modify_command.is_known());
        assert!(!app.icon_source.is_known());
        assert!(!app.web_link.is_known());
        assert_eq!(app.source, AppSource::Registry);
        assert_eq!(app.uninstaller_type, UninstallerType::Unknown);
        assert_eq!(app.architecture, AppArchitecture::X64);
        assert!(!app.is_update);
        assert!(!app.system_component);
        assert!(!app.protected);
        assert!(!app.not_registered);
        assert!(!app.current_user_only);
    }

    #[test]
    fn a_current_user_registry_app_is_marked_as_only_the_current_users() {
        let app = App::from_registry_key(
            key(RegistryHive::CurrentUser, RegistryView::View32, "Acme"),
            KnownOrUnknown::known("Acme".to_owned()),
        );
        assert!(app.current_user_only);
        assert_eq!(app.architecture, AppArchitecture::X86);
    }

    #[test]
    fn a_package_app_is_a_store_app_for_the_current_user() {
        let app = App::from_package(
            "Acme.App_1.0.0.0_x64__publisher",
            KnownOrUnknown::known("Acme".to_owned()),
        );
        assert_eq!(app.source, AppSource::Store);
        assert_eq!(app.uninstaller_type, UninstallerType::StoreApp);
        assert!(app.current_user_only);
        assert!(!app.not_registered);
        assert_eq!(app.registry_keys, Vec::<RegistryKeyRef>::new());
    }

    #[test]
    fn architecture_unknown_carries_a_reason() {
        let app = App {
            architecture: AppArchitecture::Unknown {
                reason: "executable machine type could not be read".to_owned(),
            },
            ..App::from_registry_key(
                key(RegistryHive::LocalMachine, RegistryView::View64, "{ONE}"),
                KnownOrUnknown::known("Acme".to_owned()),
            )
        };
        assert_eq!(
            app.architecture,
            AppArchitecture::Unknown {
                reason: "executable machine type could not be read".to_owned()
            }
        );
    }

    #[test]
    fn every_uninstaller_type_from_bcu_is_present() {
        let names: Vec<&str> = [
            UninstallerType::Unknown,
            UninstallerType::Msiexec,
            UninstallerType::InnoSetup,
            UninstallerType::Steam,
            UninstallerType::Nsis,
            UninstallerType::InstallShield,
            UninstallerType::SdbInst,
            UninstallerType::WindowsFeature,
            UninstallerType::WindowsUpdate,
            UninstallerType::StoreApp,
            UninstallerType::SimpleDelete,
            UninstallerType::Chocolatey,
            UninstallerType::Oculus,
            UninstallerType::PowerShell,
        ]
        .iter()
        .map(|kind| match kind {
            UninstallerType::Unknown => "Unknown",
            UninstallerType::Msiexec => "Msiexec",
            UninstallerType::InnoSetup => "InnoSetup",
            UninstallerType::Steam => "Steam",
            UninstallerType::Nsis => "Nsis",
            UninstallerType::InstallShield => "InstallShield",
            UninstallerType::SdbInst => "SdbInst",
            UninstallerType::WindowsFeature => "WindowsFeature",
            UninstallerType::WindowsUpdate => "WindowsUpdate",
            UninstallerType::StoreApp => "StoreApp",
            UninstallerType::SimpleDelete => "SimpleDelete",
            UninstallerType::Chocolatey => "Chocolatey",
            UninstallerType::Oculus => "Oculus",
            UninstallerType::PowerShell => "PowerShell",
        })
        .collect();
        assert_eq!(names.len(), 14);
        assert_eq!(names[0], "Unknown");
        assert_eq!(names[13], "PowerShell");
    }

    #[test]
    fn known_install_date_is_a_system_time() {
        let date = KnownOrUnknown::known(UNIX_EPOCH + Duration::from_secs(1_736_803_200));
        assert_eq!(
            date.as_known(),
            Some(&(UNIX_EPOCH + Duration::from_secs(1_736_803_200)))
        );
        let _ = SystemTime::UNIX_EPOCH;
    }
}
