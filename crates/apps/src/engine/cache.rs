//! The saved app list, shown at once at the next start while
//! the real scan runs.
//!
//! Behaviour port of the cache in `Get-InstalledApplications`
//! and of `Get-UninstallInventoryFingerprint` in
//! `ref/mole/bin/uninstall.ps1` (Mole, GPL-3.0): the saved list
//! is used only while the installed-app fingerprint matches,
//! and for at most 24 hours.
//!
//! **A saved row can never be used to remove anything.**
//! [`CachedApp`] has no commands, no registry keys and no
//! package names, so there is nothing in it to act on. Only
//! the rows of a live scan have those.

use std::collections::HashSet;
use std::fmt::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use platform::json::{JsonValue, parse_json};
use upkeepme_core::app::{App, AppSource, SizeSource, SizeValue};

/// How long a saved list may be used: Mole's `$script:CacheTTLHours`.
pub const CACHE_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

/// Raise this when the format below changes.
const FORMAT: &str = "1";

/// One saved row, for display only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedApp {
    pub id: String,
    pub name: Option<String>,
    pub publisher: Option<String>,
    pub version: Option<String>,
    pub size: Option<SizeValue>,
    pub install_date: Option<SystemTime>,
    pub install_folder: Option<String>,
    pub source: AppSource,
    pub is_update: bool,
    pub system_component: bool,
    pub protected: bool,
    pub protected_never_unlock: bool,
    pub not_registered: bool,
}

impl From<&App> for CachedApp {
    fn from(app: &App) -> Self {
        Self {
            id: app.id.clone(),
            name: app.name.as_known().cloned(),
            publisher: app.publisher.as_known().cloned(),
            version: app.version.as_known().cloned(),
            size: app.size.as_known().cloned(),
            install_date: app.install_date.as_known().copied(),
            install_folder: app.install_folder.as_known().cloned(),
            source: app.source,
            is_update: app.is_update,
            system_component: app.system_component,
            protected: app.protected,
            protected_never_unlock: app.protected_never_unlock,
            not_registered: app.not_registered,
        }
    }
}

/// Why a saved list was not used. Every reason simply means
/// "scan as if there were none".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheRejection {
    Damaged(String),
    OtherVersion,
    AppsChanged,
    TooOld,
    FromTheFuture,
}

/// Where the saved text lives. Tests use memory.
pub trait CacheStore: Send + Sync {
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, text: &str) -> Result<(), String>;
}

/// The names of everything installed. Both parts must be
/// readable for a saved list to be used or written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// Every uninstall key, or `None` when any location could
    /// not be listed in full.
    pub registry: Option<Vec<String>>,
    /// Every Store package name.
    pub store: Option<Vec<String>>,
}

impl Inventory {
    /// One value that changes whenever a name is added,
    /// removed or changed. The order does not matter.
    pub fn fingerprint(&self) -> Option<String> {
        let (registry, store) = (self.registry.as_ref()?, self.store.as_ref()?);
        let mut hash = OFFSET;
        for (label, names) in [("registry", registry), ("store", store)] {
            let mut names: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
            names.sort_unstable();
            names.dedup();
            hash = mix(hash, label);
            for name in &names {
                hash = mix(hash, name);
            }
        }
        Some(format!("{hash:032x}"))
    }
}

// 128-bit FNV-1a. It only has to notice a change, not resist
// an attacker: a saved list cannot remove anything.
const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

fn mix(mut hash: u128, text: &str) -> u128 {
    // The closing 0 keeps "ab","c" apart from "a","bc".
    for byte in text.bytes().chain(std::iter::once(0)) {
        hash = (hash ^ u128::from(byte)).wrapping_mul(PRIME);
    }
    hash
}

fn version() -> String {
    format!("{FORMAT}/{}", env!("CARGO_PKG_VERSION"))
}

/// The text to save.
pub fn encode(apps: &[App], fingerprint: &str, now: SystemTime) -> String {
    let mut out = String::with_capacity(apps.len() * 320 + 200);
    out.push_str("{\"version\":");
    push_string(&mut out, &version());
    out.push_str(",\"fingerprint\":");
    push_string(&mut out, fingerprint);
    let _ = write!(out, ",\"saved\":{},\"apps\":[", unix_seconds(now));
    for (index, app) in apps.iter().map(CachedApp::from).enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str("\n{\"id\":");
        push_string(&mut out, &app.id);
        for (key, value) in [
            ("name", &app.name),
            ("publisher", &app.publisher),
            ("version", &app.version),
            ("folder", &app.install_folder),
        ] {
            if let Some(value) = value {
                let _ = write!(out, ",\"{key}\":");
                push_string(&mut out, value);
            }
        }
        if let Some(size) = &app.size {
            let _ = write!(
                out,
                ",\"bytes\":{},\"measured\":\"{}\"",
                size.bytes,
                size_source_name(size.source)
            );
        }
        if let Some(date) = app.install_date {
            let _ = write!(out, ",\"installed\":{}", unix_seconds(date));
        }
        let _ = write!(out, ",\"source\":\"{}\"", source_name(app.source));
        for (key, set) in [
            ("update", app.is_update),
            ("system", app.system_component),
            ("protected", app.protected),
            ("locked", app.protected_never_unlock),
            ("unregistered", app.not_registered),
        ] {
            if set {
                let _ = write!(out, ",\"{key}\":true");
            }
        }
        out.push('}');
    }
    out.push_str("\n]}\n");
    out
}

/// Read saved text, or say why it cannot be used. One bad row
/// rejects the whole list: a list with a silent gap would look
/// complete.
pub fn decode(
    text: &str,
    fingerprint: &str,
    now: SystemTime,
) -> Result<Vec<CachedApp>, CacheRejection> {
    let root = parse_json(text).map_err(CacheRejection::Damaged)?;
    if required_text(&root, "version")? != version() {
        return Err(CacheRejection::OtherVersion);
    }
    if required_text(&root, "fingerprint")? != fingerprint {
        return Err(CacheRejection::AppsChanged);
    }
    let saved = root
        .get("saved")
        .and_then(number::<i64>)
        .ok_or_else(|| damaged("saved"))?;
    let age = unix_seconds(now).saturating_sub(saved);
    if age < 0 {
        return Err(CacheRejection::FromTheFuture);
    }
    if u64::try_from(age).map_or(true, |age| age >= CACHE_LIFETIME.as_secs()) {
        return Err(CacheRejection::TooOld);
    }
    let rows = root
        .get("apps")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| damaged("apps"))?;
    let apps: Vec<CachedApp> = rows.iter().map(read_row).collect::<Result<_, _>>()?;
    let mut ids = HashSet::new();
    if !apps.iter().all(|app| ids.insert(app.id.as_str())) {
        return Err(damaged("two rows share an id"));
    }
    Ok(apps)
}

fn read_row(row: &JsonValue) -> Result<CachedApp, CacheRejection> {
    let flag = |key: &str| match row.get(key) {
        None => Ok(false),
        Some(JsonValue::Bool(value)) => Ok(*value),
        Some(_) => Err(damaged(key)),
    };
    let size = match (row.get("bytes"), row.get("measured")) {
        (None, None) => None,
        (Some(bytes), Some(source)) => Some(SizeValue {
            bytes: number(bytes).ok_or_else(|| damaged("bytes"))?,
            source: source
                .as_str()
                .and_then(size_source_from_name)
                .ok_or_else(|| damaged("measured"))?,
        }),
        _ => return Err(damaged("bytes")),
    };
    let install_date = match row.get("installed") {
        None => None,
        Some(value) => Some(
            number(value)
                .and_then(from_unix_seconds)
                .ok_or_else(|| damaged("installed"))?,
        ),
    };
    let id = required_text(row, "id")?.to_owned();
    if id.is_empty() {
        return Err(damaged("id"));
    }
    Ok(CachedApp {
        id,
        name: optional_text(row, "name")?,
        publisher: optional_text(row, "publisher")?,
        version: optional_text(row, "version")?,
        size,
        install_date,
        install_folder: optional_text(row, "folder")?,
        source: source_from_name(required_text(row, "source")?).ok_or_else(|| damaged("source"))?,
        is_update: flag("update")?,
        system_component: flag("system")?,
        protected: flag("protected")?,
        protected_never_unlock: flag("locked")?,
        not_registered: flag("unregistered")?,
    })
}

fn damaged(what: &str) -> CacheRejection {
    CacheRejection::Damaged(what.to_owned())
}

fn required_text<'a>(value: &'a JsonValue, key: &str) -> Result<&'a str, CacheRejection> {
    value
        .get(key)
        .and_then(JsonValue::as_str)
        .ok_or_else(|| damaged(key))
}

fn optional_text(value: &JsonValue, key: &str) -> Result<Option<String>, CacheRejection> {
    match value.get(key) {
        None => Ok(None),
        Some(text) => text
            .as_str()
            .map(|text| Some(text.to_owned()))
            .ok_or_else(|| damaged(key)),
    }
}

fn number<T: std::str::FromStr>(value: &JsonValue) -> Option<T> {
    value.as_number()?.parse().ok()
}

/// Seconds since 1970, negative before it.
fn unix_seconds(when: SystemTime) -> i64 {
    match when.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.duration().as_secs()).map_or(i64::MIN, |s| -s),
    }
}

fn from_unix_seconds(seconds: i64) -> Option<SystemTime> {
    let distance = Duration::from_secs(seconds.unsigned_abs());
    if seconds >= 0 {
        UNIX_EPOCH.checked_add(distance)
    } else {
        UNIX_EPOCH.checked_sub(distance)
    }
}

fn push_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

const SOURCES: [(AppSource, &str); 7] = [
    (AppSource::Registry, "registry"),
    (AppSource::Store, "store"),
    (AppSource::Steam, "steam"),
    (AppSource::Scoop, "scoop"),
    (AppSource::Chocolatey, "chocolatey"),
    (AppSource::WindowsFeature, "feature"),
    (AppSource::Unregistered, "folder"),
];

pub(crate) fn source_name(source: AppSource) -> &'static str {
    SOURCES
        .iter()
        .find(|(known, _)| *known == source)
        .map_or("", |(_, name)| name)
}

fn source_from_name(name: &str) -> Option<AppSource> {
    SOURCES
        .iter()
        .find(|(_, known)| *known == name)
        .map(|(source, _)| *source)
}

fn size_source_name(source: SizeSource) -> &'static str {
    match source {
        SizeSource::Registry => "registry",
        SizeSource::Measured => "folder",
        SizeSource::Estimated => "estimate",
    }
}

fn size_source_from_name(name: &str) -> Option<SizeSource> {
    match name {
        "registry" => Some(SizeSource::Registry),
        "folder" => Some(SizeSource::Measured),
        "estimate" => Some(SizeSource::Estimated),
        _ => None,
    }
}
