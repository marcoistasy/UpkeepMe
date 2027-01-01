//! Removing one Store package for the current user.
//!
//! Behaviour port of `UninstallApp` in
//! `ref/bcu/source/StoreAppHelper/AppManager.cs` (BCU,
//! Apache-2.0): `PackageManager.RemovePackageAsync` with the exact
//! full package name. No PowerShell.
//!
//! This is the only code in UpkeepMe that removes a package.
//! Windows does the work in its own deployment service, so it
//! goes on if UpkeepMe closes.

use std::sync::{Arc, Mutex, PoisonError};

use windows::Management::Deployment::{PackageManager, PackageTypes};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::{Error, HSTRING};

use crate::error::PlatformError;
use crate::store_packages::{
    RawStorePackage, current_user_sid, raw_from_package, run_on_sta_thread, winrt_err,
};

/// One package as it is now, and every package's full name.
#[derive(Debug, Clone)]
pub struct StoreLookup {
    /// `None` when the current user has no such package.
    pub package: Option<RawStorePackage>,
    pub names: Vec<String>,
}

/// Looks for one package by its exact full name. A list that
/// cannot be read to its end is an error, never "not there".
pub fn look_up_store_package(full_name: &str) -> Result<StoreLookup, PlatformError> {
    let wanted = full_name.to_owned();
    run_on_sta_thread(move || {
        let list = |err: Error| winrt_err("list Store packages", "current user", err);
        let manager = PackageManager::new()
            .map_err(|err| winrt_err("create package manager", "current user", err))?;
        let packages = manager
            .FindPackagesByUserSecurityIdWithPackageTypes(
                &HSTRING::from(current_user_sid()?),
                PackageTypes::Main,
            )
            .map_err(list)?
            .First()
            .map_err(list)?;
        let mut found = StoreLookup {
            package: None,
            names: Vec::new(),
        };
        while packages.MoveNext().map_err(list)? {
            let package = packages.Current().map_err(list)?;
            let name = package
                .Id()
                .and_then(|id| id.FullName())
                .map_err(list)?
                .to_string();
            if name == wanted {
                found.package = Some(raw_from_package(&package, &name)?);
            }
            found.names.push(name);
        }
        Ok(found)
    })
}

/// A removal that has been asked for. Dropping it does not stop
/// it.
pub struct StoreRemoval {
    /// Zero, or the error code, once Windows has answered.
    answer: Arc<Mutex<Option<u32>>>,
}

impl StoreRemoval {
    /// `None` while Windows is at work, then zero or its error.
    pub fn code(&self) -> Option<u32> {
        *self.answer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Asks Windows to remove exactly this package for the current
/// user. Anything that is not a full package name is refused.
pub fn start_store_removal(full_name: &str) -> Result<StoreRemoval, PlatformError> {
    if !is_full_package_name(full_name) {
        return Err(PlatformError::new("remove Store package", full_name));
    }
    let name = HSTRING::from(full_name);
    let answer = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&answer);
    std::thread::Builder::new()
        .name("store-removal".to_owned())
        .spawn(move || {
            let code = remove_and_wait(&name);
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(code);
        })
        .map_err(|_| PlatformError::new("remove Store package", full_name))?;
    Ok(StoreRemoval { answer })
}

fn remove_and_wait(name: &HSTRING) -> u32 {
    // unsafe: sets up COM for this thread, which waits here and
    // so must not be one that has to answer messages.
    let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if ready.is_err() {
        return ready.0 as u32;
    }
    let code = PackageManager::new()
        .and_then(|manager| manager.RemovePackageAsync(name))
        .and_then(|removal| removal.join())
        .and_then(|result| result.ExtendedErrorCode())
        .map_or_else(|err| err.code().0 as u32, |code| code.0 as u32);
    // unsafe: balances the successful call above. Every object
    // made since has been dropped.
    unsafe { CoUninitialize() };
    code
}

/// `Name_Version_Architecture_ResourceId_PublisherId`, of which
/// only the resource ID may be empty.
pub fn is_full_package_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('_').collect();
    let [package, version, architecture, resource, publisher] = parts.as_slice() else {
        return false;
    };
    let plain = |part: &str| {
        part.chars()
            .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '.' | '-' | '~'))
    };
    [package, version, architecture, publisher]
        .iter()
        .all(|part| !part.is_empty() && plain(part))
        && plain(resource)
}
