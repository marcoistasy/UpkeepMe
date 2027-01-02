//! Read-only listing of the current user's Store
//! packages through the Windows `PackageManager`.
//!
//! Behaviour port of `QueryApps` and `TryCreateAppFromPackage`
//! in `ref/bcu/source/StoreAppHelper/AppManager.cs` (BCU,
//! Apache-2.0): `FindPackagesForUserWithPackageTypes` for
//! the current user with `PackageTypes.Main`, skipping
//! packages whose status is disabled or not available, and
//! reading `AppxManifest.xml` for the display name, the
//! publisher and the logo, with `ms-resource:` names
//! turned into real names through `resources.pri`
//! (`SHLoadIndirectString`, as BCU's `ExtractStringFromPriFile`).
//! The manifest `AllowExternalContent` reading follows
//! `Test-RemovableAppxManifest` in `ref/mole/bin/uninstall.ps1`
//! (Mole, GPL-3.0); the `apps` scan decides hiding.
//!
//! `read_store_packages` in `registry_apps.rs`, which
//! `safety` uses, is left as it is: that inventory is the
//! AppModel Repository registry key, read synchronously.
//! Here the listing call in the `windows` 0.62 bindings,
//! `FindPackagesByUserSecurityIdWithPackageTypes`, is
//! synchronous, so no asynchronous wait is needed; the
//! calls still run on a dedicated STA thread, as the
//! shell code in `recycle.rs` does, because WinRT
//! activation needs an apartment.
//!
//! Nothing here writes, uninstalls or starts a program.

use crate::error::PlatformError;
pub use crate::store_manifest::{
    ManifestEvidence, ManifestProperties, display_icon_path, ms_resource_candidates,
    parse_manifest, read_manifest,
};
use std::path::Path;
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::{PackageManager, PackageTypes};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_INFORMATION,
};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::{HRESULT, HSTRING, PCWSTR, PWSTR};

/// One Store package as read, before the `apps` scan
/// decides whether it is listed, hidden or protected.
/// The full package name is its stable identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawStorePackage {
    pub package_name: String,
    pub short_name: String,
    /// The display name as read, which may be an
    /// `ms-resource:` reference.
    pub display_name: Option<String>,
    /// The `ms-resource:` name turned into a real name,
    /// when it resolved.
    pub resolved_display_name: Option<String>,
    pub publisher: Option<String>,
    pub display_version: Option<String>,
    pub install_location: Option<String>,
    pub icon_source: Option<String>,
    pub is_framework: bool,
    pub is_resource_package: bool,
    pub is_bundle: bool,
    pub signature_system: bool,
    pub status_unavailable: bool,
    pub manifest: ManifestEvidence,
}

/// One enumeration of the current user's main Store
/// packages, with a failure recorded per package whose
/// fields could not be read. The enumeration itself
/// failing is an error; a bad package is not: callers
/// that read one package at a time turn each failure
/// into a problem while the rest are still listed.
pub struct StoreEnumeration {
    pub packages: Vec<RawStorePackage>,
    /// `(full package name, error)` per package that
    /// could not be read.
    pub failures: Vec<(String, PlatformError)>,
}

/// Enumerate the current user's main Store packages
/// once.
pub fn enumerate_store_packages() -> Result<StoreEnumeration, PlatformError> {
    run_on_sta_thread(|| {
        let manager = PackageManager::new()
            .map_err(|err| winrt_err("create package manager", "current user", err))?;
        let sid = current_user_sid()?;
        let packages = manager
            .FindPackagesByUserSecurityIdWithPackageTypes(
                &HSTRING::from(sid.as_str()),
                PackageTypes::Main,
            )
            .map_err(|err| winrt_err("list Store packages", "current user", err))?;
        let mut out = Vec::new();
        let mut failures = Vec::new();
        let iterator = packages
            .First()
            .map_err(|err| winrt_err("list Store packages", "current user", err))?;
        while iterator
            .MoveNext()
            .map_err(|err| winrt_err("list Store packages", "current user", err))?
        {
            let package = iterator
                .Current()
                .map_err(|err| winrt_err("list Store packages", "current user", err))?;
            let full_name = package
                .Id()
                .and_then(|id| id.FullName())
                .map_err(|err| winrt_err("read Store package name", "current user", err))?
                .to_string();
            match raw_from_package(&package, &full_name) {
                Ok(raw) => out.push(raw),
                Err(err) => failures.push((full_name, err)),
            }
        }
        Ok(StoreEnumeration {
            packages: out,
            failures,
        })
    })
}

/// List the current user's main Store packages. Fails
/// when the enumeration fails or when any one package
/// could not be read, because a partial list would be
/// mistaken for a complete one by a caller that needs
/// the inventory; `apps` uses [`enumerate_store_packages`]
/// so one bad package is a problem there instead.
pub fn list_store_packages() -> Result<Vec<RawStorePackage>, PlatformError> {
    let enumeration = enumerate_store_packages()?;
    if let Some((_, err)) = enumeration.failures.first() {
        return Err(err.clone());
    }
    Ok(enumeration.packages)
}

/// The full names of the current user's main Store
/// packages.
pub fn list_store_package_names() -> Result<Vec<String>, PlatformError> {
    run_on_sta_thread(|| {
        let manager = PackageManager::new()
            .map_err(|err| winrt_err("create package manager", "current user", err))?;
        let sid = current_user_sid()?;
        let packages = manager
            .FindPackagesByUserSecurityIdWithPackageTypes(
                &HSTRING::from(sid.as_str()),
                PackageTypes::Main,
            )
            .map_err(|err| winrt_err("list Store packages", "current user", err))?;
        let mut names = Vec::new();
        let iterator = packages
            .First()
            .map_err(|err| winrt_err("list Store packages", "current user", err))?;
        while iterator
            .MoveNext()
            .map_err(|err| winrt_err("list Store packages", "current user", err))?
        {
            let package = iterator
                .Current()
                .map_err(|err| winrt_err("list Store packages", "current user", err))?;
            let full_name = package
                .Id()
                .and_then(|id| id.FullName())
                .map_err(|err| winrt_err("read Store package name", "current user", err))?;
            names.push(full_name.to_string());
        }
        Ok(names)
    })
}

pub(crate) fn run_on_sta_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, PlatformError> + Send + 'static,
) -> Result<T, PlatformError> {
    std::thread::spawn(move || {
        // unsafe: CoInitializeEx sets up the STA apartment
        // for this thread. `S_FALSE` means it was already
        // initialised as an STA, which is fine.
        let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if init != HRESULT(0) && init != HRESULT(1) {
            return Err(PlatformError::with_code(
                "initialise COM",
                "Store packages",
                init.0 as u32,
            ));
        }
        let result = work();
        // unsafe: CoUninitialize balances the successful
        // CoInitializeEx above.
        unsafe { CoUninitialize() };
        result
    })
    .join()
    .map_err(|_| PlatformError::new("Store package thread", "Store packages"))?
}

pub(crate) fn winrt_err(
    operation: &'static str,
    target: &str,
    err: windows::core::Error,
) -> PlatformError {
    PlatformError::with_code(operation, target, err.code().0 as u32)
}

/// The user of `process`, as a security identifier string
/// such as `S-1-5-21-...`, from that process's token. The
/// helper uses it to compare the app that connected with
/// itself: an administrator can be a different user.
pub fn process_user_sid(process: u32) -> Result<String, PlatformError> {
    // unsafe: OpenProcess opens the process; the handle is
    // closed below on every return path.
    let handle =
        unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, false, process) }.map_err(|err| {
            PlatformError::with_code("open process", process.to_string(), err.code().0 as u32)
        })?;
    let mut token: HANDLE = HANDLE::default();
    // unsafe: OpenProcessToken writes the token handle;
    // it is closed below on every return path.
    let status = unsafe { OpenProcessToken(handle, TOKEN_QUERY, &mut token) };
    let result = match status {
        Ok(()) => {
            let result = current_user_sid_from_token(token);
            // unsafe: CloseHandle closes the token opened above.
            let _ = unsafe { CloseHandle(token) };
            result
        }
        Err(err) => Err(PlatformError::with_code(
            "open process token",
            process.to_string(),
            err.code().0 as u32,
        )),
    };
    // unsafe: CloseHandle closes the process opened above.
    let _ = unsafe { CloseHandle(handle) };
    result
}

/// The current user's security identifier, as a string
/// such as `S-1-5-21-...`, from the process token.
pub fn current_user_sid() -> Result<String, PlatformError> {
    let mut token: HANDLE = HANDLE::default();
    // unsafe: OpenProcessToken writes the token handle;
    // it is closed below on every return path.
    let status = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if let Err(err) = status {
        return Err(PlatformError::with_code(
            "open process token",
            "current user",
            err.code().0 as u32,
        ));
    }
    let result = current_user_sid_from_token(token);
    // unsafe: CloseHandle closes the token opened above.
    let _ = unsafe { CloseHandle(token) };
    result
}

fn current_user_sid_from_token(token: HANDLE) -> Result<String, PlatformError> {
    // unsafe: the first call sizes the TOKEN_USER buffer.
    let mut needed: u32 = 0;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return Err(PlatformError::new("read current user", "current user"));
    }
    let mut buffer = vec![0u8; needed as usize];
    // unsafe: GetTokenInformation writes the TOKEN_USER
    // into `buffer`, which outlives the call.
    let status = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast::<std::ffi::c_void>()),
            needed,
            &mut needed,
        )
    };
    if let Err(err) = status {
        return Err(PlatformError::with_code(
            "read current user",
            "current user",
            err.code().0 as u32,
        ));
    }
    // unsafe: TOKEN_USER is `#[repr(C)]` with the user
    // SID first; `buffer` holds a complete, valid copy
    // for the conversion below.
    let token_user = unsafe { &*(buffer.as_ptr().cast::<TOKEN_USER>()) };
    let mut string_sid: PWSTR = PWSTR::null();
    // unsafe: ConvertSidToStringSidW writes a
    // LocalAlloc'd string through `string_sid`.
    let status = unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut string_sid) };
    if let Err(err) = status {
        return Err(PlatformError::with_code(
            "read current user",
            "current user",
            err.code().0 as u32,
        ));
    }
    let sid = unsafe {
        let mut units = Vec::new();
        let mut cursor = string_sid.as_ptr();
        while !cursor.is_null() && *cursor != 0 {
            units.push(*cursor);
            cursor = cursor.add(1);
        }
        String::from_utf16(&units).unwrap_or_default()
    };
    // unsafe: LocalFree frees the LocalAlloc'd string.
    unsafe { LocalFree(Some(HLOCAL(string_sid.0.cast::<std::ffi::c_void>()))) };
    if sid.is_empty() {
        return Err(PlatformError::new("read current user", "current user"));
    }
    Ok(sid)
}

/// One package's fields, read from the WinRT `Package`
/// and its `AppxManifest.xml`. A property that fails to
/// read is a problem for this package only.
pub(crate) fn raw_from_package(
    package: &Package,
    target: &str,
) -> Result<RawStorePackage, PlatformError> {
    let id = package
        .Id()
        .map_err(|err| winrt_err("read Store package identity", target, err))?;
    let package_name = id
        .FullName()
        .map_err(|err| winrt_err("read Store package name", target, err))?
        .to_string();
    let short_name = id
        .Name()
        .map_err(|err| winrt_err("read Store package name", target, err))?
        .to_string();
    let is_framework = package
        .IsFramework()
        .map_err(|err| winrt_err("read Store package IsFramework", target, err))?;
    let is_resource_package = package
        .IsResourcePackage()
        .map_err(|err| winrt_err("read Store package IsResourcePackage", target, err))?;
    let is_bundle = package
        .IsBundle()
        .map_err(|err| winrt_err("read Store package IsBundle", target, err))?;
    let signature_system = package
        .SignatureKind()
        .map_err(|err| winrt_err("read Store package SignatureKind", target, err))?
        == PackageSignatureKind::System;
    let status = package
        .Status()
        .map_err(|err| winrt_err("read Store package Status", target, err))?;
    let status_unavailable = status
        .Disabled()
        .map_err(|err| winrt_err("read Store package Disabled", target, err))?
        || status
            .NotAvailable()
            .map_err(|err| winrt_err("read Store package NotAvailable", target, err))?;
    let display_version = id.Version().ok().map(|version| {
        format!(
            "{}.{}.{}.{}",
            version.Major, version.Minor, version.Build, version.Revision
        )
    });
    let install_location = package
        .InstalledLocation()
        .and_then(|folder| folder.Path())
        .ok()
        .map(|path| path.to_string());
    let properties = install_location
        .as_deref()
        .and_then(|location| read_manifest(Path::new(location)));
    let manifest = properties
        .as_ref()
        .map_or(ManifestEvidence::CannotTell, |properties| {
            properties.evidence
        });
    let manifest_display = properties
        .as_ref()
        .and_then(|properties| properties.display_name.clone());
    let manifest_publisher = properties
        .as_ref()
        .and_then(|properties| properties.publisher_display_name.clone());
    let package_display = package.DisplayName().ok().map(|name| name.to_string());
    let package_publisher = package
        .PublisherDisplayName()
        .ok()
        .map(|name| name.to_string());
    let install_dir = install_location.as_deref().map(Path::new);
    let pri_path = install_dir.map(|dir| dir.join("resources.pri"));
    let resolved_display_name = manifest_display
        .as_deref()
        .and_then(|raw| resolve_ms_resource_name(raw, &short_name, pri_path.as_deref()));
    // If the manifest name cannot be resolved, the
    // package's own DisplayName comes before the
    // package name (the `apps` fallback).
    let raw_display = choose_display_name(
        manifest_display.as_deref(),
        package_display.as_deref(),
        resolved_display_name.as_deref(),
    );
    let resolved_publisher = manifest_publisher
        .as_deref()
        .and_then(|raw| resolve_ms_resource_name(raw, &short_name, pri_path.as_deref()));
    // A publisher is never `ms-resource:` text: when
    // the manifest publisher cannot be resolved, fall
    // back to the package's PublisherDisplayName, and
    // drop it entirely if that is also unresolved.
    let publisher = choose_publisher(
        manifest_publisher.as_deref(),
        package_publisher.as_deref(),
        resolved_publisher.as_deref(),
    );
    let icon_source = match (
        install_dir,
        properties.as_ref().and_then(|p| p.logo.as_deref()),
    ) {
        (Some(dir), Some(logo)) => {
            display_icon_path(dir, logo).and_then(|path| path.to_str().map(str::to_owned))
        }
        _ => None,
    };
    Ok(RawStorePackage {
        package_name,
        short_name,
        display_name: raw_display,
        resolved_display_name,
        publisher,
        display_version,
        install_location,
        icon_source,
        is_framework,
        is_resource_package,
        is_bundle,
        signature_system,
        status_unavailable,
        manifest,
    })
}

/// Turn an `ms-resource:` name into a real name through
/// `resources.pri`, trying BCU's candidate keys in order.
/// `None` when the name is not an `ms-resource:`
/// reference, there is no `resources.pri`, or no
/// candidate resolves.
pub fn resolve_ms_resource_name(
    raw: &str,
    short_name: &str,
    pri_path: Option<&Path>,
) -> Option<String> {
    let candidates = crate::store_manifest::ms_resource_candidates(raw, short_name);
    if candidates.is_empty() {
        return None;
    }
    let pri_path = pri_path?;
    if !pri_path.is_file() {
        return None;
    }
    candidates
        .into_iter()
        .find_map(|candidate| extract_from_pri(pri_path, &candidate))
}

/// BCU's `ExtractStringFromPriFile`: ask
/// `SHLoadIndirectString` for the indirect string
/// `@{{pri}? resource}` and return its trimmed text.
fn extract_from_pri(pri_path: &Path, resource_key: &str) -> Option<String> {
    let source = format!("@{{{}? {resource_key}}}", pri_path.display());
    let wide_source: Vec<u16> = source.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = vec![0u16; 1024];
    // unsafe: SHLoadIndirectString writes the resolved
    // string into `buffer`, whose length is passed as
    // its capacity, so it cannot overrun.
    let status =
        unsafe { SHLoadIndirectString(PCWSTR::from_raw(wide_source.as_ptr()), &mut buffer, None) };
    if status.is_err() {
        return None;
    }
    pri_text_from_buffer(&buffer)
}

/// The resolved text of a `SHLoadIndirectString`
/// buffer: everything before the first NUL, trimmed.
/// `trim` alone does not remove a NUL, so the empty
/// part after it would otherwise be kept in the name.
pub(crate) fn pri_text_from_buffer(buffer: &[u16]) -> Option<String> {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..end]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn is_ms_resource(value: &str) -> bool {
    value
        .get(.."ms-resource:".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ms-resource:"))
}

/// A plain, non-empty, non-`ms-resource:` name,
/// trimmed.
fn plain_name(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty() && !is_ms_resource(text))
        .map(str::to_owned)
}

/// The display name to carry: a `resources.pri`
/// resolution, then a plain manifest name, then the
/// package's own `DisplayName`. When every candidate
/// is still `ms-resource:` text, the manifest value is
/// returned as written so the `apps` scan can fall
/// back to the package name.
pub(crate) fn choose_display_name(
    manifest: Option<&str>,
    package: Option<&str>,
    resolved: Option<&str>,
) -> Option<String> {
    plain_name(resolved)
        .or_else(|| plain_name(manifest))
        .or_else(|| plain_name(package))
        .or_else(|| {
            manifest
                .map(str::to_owned)
                .or_else(|| package.map(str::to_owned))
        })
}

/// The publisher to carry: a `resources.pri`
/// resolution, then a plain manifest publisher, then
/// the package's `PublisherDisplayName`. `None` when
/// every candidate is still `ms-resource:` text: a
/// publisher must never show that text.
pub(crate) fn choose_publisher(
    manifest: Option<&str>,
    package: Option<&str>,
    resolved: Option<&str>,
) -> Option<String> {
    plain_name(resolved)
        .or_else(|| plain_name(manifest))
        .or_else(|| plain_name(package))
}
