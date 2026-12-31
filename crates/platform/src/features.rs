//! Read-only Windows Features through WMI: enabled
//! features only, with BCU's 40-second limit.
//!
//! Behaviour port of `WmiQueries.GetWindowsFeatures`
//! and `WindowsFeatureFactory` in
//! `ref/bcu/source/KlocTools/IO/WmiQueries.cs` and
//! `ref/bcu/source/UninstallTools/Factory/WindowsFeatureFactory.cs`
//! (BCU, Apache-2.0): `select * from Win32_OptionalFeature`
//! (only `Name`, `Caption` and `InstallState` are read),
//! `InstallState` 1 enabled, 2 disabled, anything else
//! skipped, and a query that has not answered in 40
//! seconds is an error, not a hang. The query runs on a
//! worker thread so a hung WMI cannot hold up the other
//! scanners; a timed-out query is reported as a problem
//! and the detached thread is left to finish.
//!
//! Nothing here starts `dism` or any other program, and
//! nothing is written.

use crate::error::PlatformError;
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VARIANT_0_0, VT_BSTR, VT_I4, VT_I8, VT_UI4, VT_UI8, VariantClear, VariantInit,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemContext, IWbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};
use windows::core::{BSTR, HRESULT, PCWSTR};

/// How long a Windows Features query may take before it
/// is reported as a problem. BCU joins its query thread
/// for 40 seconds and then throws.
pub const FEATURE_QUERY_TIMEOUT: Duration = Duration::from_secs(40);

/// `CLSID_WbemLocator`, not present in the `windows`
/// 0.62 bindings.
const WBEM_LOCATOR_CLSID: windows::core::GUID =
    windows::core::GUID::from_u128(0x540c0e2a_5c40_11d1_a3a3_004093ed6d6f);

/// One optional feature, as read from WMI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsFeatureRecord {
    pub feature_name: String,
    /// The `Caption`, when present and non-empty.
    pub display_name: Option<String>,
    pub enabled: bool,
}

/// Map one WMI row to a feature. `InstallState` 1 is
/// enabled and 2 is disabled; any other state, or a
/// missing or empty name, is skipped, as BCU's
/// `GetWindowsFeatures` does.
pub fn feature_from_state(
    name: Option<&str>,
    caption: Option<&str>,
    install_state: Option<u32>,
) -> Option<WindowsFeatureRecord> {
    let name = name.filter(|name| !name.trim().is_empty())?;
    let enabled = match install_state {
        Some(1) => true,
        Some(2) => false,
        _ => return None,
    };
    Some(WindowsFeatureRecord {
        feature_name: name.trim().to_owned(),
        display_name: caption
            .map(str::trim)
            .filter(|caption| !caption.is_empty())
            .map(str::to_owned),
        enabled,
    })
}

/// List all optional features through WMI, enabled and
/// disabled. Fails when the query errors, or when it has
/// not answered within [`FEATURE_QUERY_TIMEOUT`]; the
/// caller reports that as one problem instead of
/// waiting forever.
pub fn list_windows_features() -> Result<Vec<WindowsFeatureRecord>, PlatformError> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(query_features());
    });
    match receiver.recv_timeout(FEATURE_QUERY_TIMEOUT) {
        Ok(result) => result,
        Err(_) => Err(PlatformError::new(
            "query Windows Features",
            "Win32_OptionalFeature (40 second limit)",
        )),
    }
}

fn query_features() -> Result<Vec<WindowsFeatureRecord>, PlatformError> {
    // unsafe: CoInitializeEx sets up the STA apartment
    // for this thread. `S_FALSE` means it was already
    // initialised as an STA, which is fine.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if init != HRESULT(0) && init != HRESULT(1) {
        return Err(PlatformError::with_code(
            "initialise COM",
            "Windows Features",
            init.0 as u32,
        ));
    }
    let result = query_features_inner();
    // unsafe: CoUninitialize balances the successful
    // CoInitializeEx above.
    unsafe { CoUninitialize() };
    result
}

fn query_features_inner() -> Result<Vec<WindowsFeatureRecord>, PlatformError> {
    // unsafe: CoCreateInstance returns an IWbemLocator
    // for the WMI namespace connection.
    let locator: IWbemLocator = unsafe {
        CoCreateInstance(
            &WBEM_LOCATOR_CLSID,
            None::<&windows::core::IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
        .map_err(|err| com_err("create WMI locator", "Windows Features", err))?
    };
    // unsafe: ConnectServer opens `root\default` for the
    // current user; the empty user/password strings
    // mean "the current security context".
    let services = unsafe {
        locator
            .ConnectServer(
                &BSTR::from("ROOT\\DEFAULT"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None::<&IWbemContext>,
            )
            .map_err(|err| com_err("connect to WMI", "ROOT\\DEFAULT", err))?
    };
    // unsafe: ExecQuery runs the feature query; the
    // forward-only and return-immediately flags match
    // BCU's enumeration options.
    let enumerator = unsafe {
        services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT Name, Caption, InstallState FROM Win32_OptionalFeature"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None::<&IWbemContext>,
            )
            .map_err(|err| com_err("query Windows Features", "Win32_OptionalFeature", err))?
    };
    let mut features = Vec::new();
    loop {
        let mut objects: [Option<IWbemClassObject>; 1] = [None];
        let mut returned: u32 = 0;
        // unsafe: Next fills `objects` with one row; a
        // zero return count means the enumeration is
        // exhausted, whatever the success code.
        let status = unsafe { enumerator.Next(WBEM_INFINITE, &mut objects, &mut returned) };
        if status.is_err() {
            return Err(PlatformError::with_code(
                "query Windows Features",
                "Win32_OptionalFeature",
                status.0 as u32,
            ));
        }
        if returned == 0 {
            break;
        }
        let Some(object) = objects[0].take() else {
            break;
        };
        if let Some(feature) = read_feature_object(&object) {
            features.push(feature);
        }
    }
    Ok(features)
}

fn read_feature_object(object: &IWbemClassObject) -> Option<WindowsFeatureRecord> {
    let name = property_string(object, "Name")?;
    let caption = property_string(object, "Caption");
    let install_state = property_uint(object, "InstallState")?;
    feature_from_state(Some(&name), caption.as_deref(), Some(install_state))
}

fn property_string(object: &IWbemClassObject, name: &str) -> Option<String> {
    let mut value = property(object, name)?;
    let inner = variant_inner(&value)?;
    if inner.vt != VT_BSTR {
        clear_variant(&mut value);
        return None;
    }
    // unsafe: reading a union field; `vt` was checked
    // above, so `bstrVal` is the active field.
    let text = unsafe { inner.Anonymous.bstrVal.to_string() };
    clear_variant(&mut value);
    (!text.trim().is_empty()).then_some(text)
}

fn property_uint(object: &IWbemClassObject, name: &str) -> Option<u32> {
    let mut value = property(object, name)?;
    let inner = variant_inner(&value)?;
    // unsafe: reading a union field; the arm was
    // chosen by `vt` above, so it is the active field.
    let result = unsafe {
        match inner.vt {
            VT_UI4 => Some(inner.Anonymous.uintVal),
            VT_I4 => Some(inner.Anonymous.lVal as u32),
            VT_UI8 => u32::try_from(inner.Anonymous.ullVal).ok(),
            VT_I8 => u32::try_from(inner.Anonymous.llVal).ok(),
            _ => None,
        }
    };
    clear_variant(&mut value);
    result
}

fn property(object: &IWbemClassObject, name: &str) -> Option<VARIANT> {
    let buffer = wide(name);
    // unsafe: VariantInit zeroes the variant.
    let mut value = unsafe { VariantInit() };
    // unsafe: Get writes the property into `value`,
    // which outlives the call, and reads `buffer`,
    // which also outlives it.
    let status =
        unsafe { object.Get(PCWSTR::from_raw(buffer.as_ptr()), 0, &mut value, None, None) };
    if status.is_err() {
        // A missing property is an absent value, not a
        // failure of the row.
        clear_variant(&mut value);
        return None;
    }
    Some(value)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn variant_inner(value: &VARIANT) -> Option<&VARIANT_0_0> {
    // unsafe: reading a union field to reach the
    // variant's inner struct.
    let inner = unsafe { &value.Anonymous.Anonymous };
    // `VARENUM(0)` is `VT_EMPTY`: a property that was
    // not returned.
    (inner.vt != VARENUM(0)).then_some(inner)
}

fn clear_variant(value: &mut VARIANT) {
    // unsafe: VariantClear frees a BSTR the property
    // read wrote into `value`.
    unsafe {
        let _ = VariantClear(value);
    }
}

fn com_err(operation: &'static str, target: &str, err: windows::core::Error) -> PlatformError {
    PlatformError::with_code(operation, target, err.code().0 as u32)
}
