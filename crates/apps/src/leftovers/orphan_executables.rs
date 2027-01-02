//! Which file extensions count as executable for the
//! orphan search.
//!
//! Behaviour port of `IsExectuable` and its
//! `LibraryTypes`, `SystemExecutableTypes` and
//! `ThirdPartyExecutableTypes` lists in
//! `ref/bcu/source/KlocTools/Tools/WindowsTools.cs`
//! (BCU, Apache-2.0). The orphan search calls it with
//! `onlySystemTypes` false and `includeLibraries` true,
//! as `ProgramFilesOrphans.cs` does, so all three lists
//! count. BCU tests the file's extension against the
//! lists by suffix, ignoring case; here the extension
//! itself (without the dot) is compared, case-insensitively.

/// Library, system and third-party executable
/// extensions, without the dot, as in
/// `WindowsTools.cs`.
pub(crate) const EXECUTABLE_EXTENSIONS: &[&str] = &[
    // LibraryTypes
    "DLL", "SYS", // SystemExecutableTypes
    "BAT", "BIN", "CMD", "COM", "CPL", "EXE", "GADGET", "INF1", "INS", "INX", "ISU", "JOB", "JSE",
    "LNK", "MSC", "MSI", "MSP", "MST", "PAF", "PIF", "PS1", "REG", "RGS", "SCT", "SHB", "SHS",
    "U3P", "VB", "VBE", "VBS", "VBSCRIPT", "WS", "WSF",
    // ThirdPartyExecutableTypes (BCU lists "MS" twice;
    // one copy is enough here)
    "0XE", "73K", "89K", "A6P", "AC", "ACC", "ACR", "ACTM", "AHK", "AIR", "APP", "ARSCRIPT", "AS",
    "ASB", "AWK", "AZW2", "BEAM", "BTM", "CEL", "CELX", "CHM", "COF", "CRT", "DEK", "DLD", "DMC",
    "DOCM", "DOTM", "DXL", "EAR", "EBM", "EBS", "EBS2", "ECF", "EHAM", "ELF", "ES", "EX4", "EXOPC",
    "EZS", "FAS", "FKY", "FPI", "FRS", "FXP", "GS", "HAM", "HMS", "HPF", "HTA", "IIM", "IPF",
    "ISP", "JAR", "JS", "JSX", "KIX", "LO", "LS", "MAM", "MCR", "MEL", "MPX", "MRC", "MS", "MXE",
    "NEXE", "OBS", "ORE", "OTM", "PEX", "PLX", "POTM", "PPAM", "PPSM", "PPTM", "PRC", "PVD", "PWC",
    "PYC", "PYO", "QPX", "RBX", "ROX", "RPJ", "S2A", "SBS", "SCA", "SCAR", "SCB", "SCR", "SCRIPT",
    "SMM", "SPR", "TCP", "THM", "TLB", "TMS", "UDF", "UPX", "URL", "VLX", "VPM", "WCM", "WIDGET",
    "WIZ", "WPK", "WPM", "XAP", "XBAP", "XLAM", "XLM", "XLSM", "XLTM", "XQT", "XYS", "ZL9",
];

/// Whether `file_name` has an executable extension,
/// by its last dot, ignoring case. A name with no
/// dot, or a bare leading dot, has no extension.
pub(crate) fn is_executable_extension(file_name: &str) -> bool {
    let Some(dot) = file_name.rfind('.') else {
        return false;
    };
    if dot == 0 {
        return false;
    }
    let extension = &file_name[dot + 1..];
    if extension.is_empty() {
        return false;
    }
    EXECUTABLE_EXTENSIONS
        .iter()
        .any(|listed| listed.eq_ignore_ascii_case(extension))
}
