//! Pure parts of the save dialog: the filter list and the
//! format chosen from a file type index. The dialog itself
//! is a real Windows prompt and is driven through a fake in
//! the app crate's tests, never here.

use crate::save_dialog::{ExportFormat, filters, format_for, format_from_type_index, is_cancel};

#[test]
fn the_filters_offer_csv_first_then_json() {
    let filters = filters();
    assert_eq!(filters.len(), 2);
    assert_eq!(filters[0].name, "CSV file");
    assert_eq!(filters[0].spec, "*.csv");
    assert_eq!(filters[1].name, "JSON file");
    assert_eq!(filters[1].spec, "*.json");
}

#[test]
fn the_file_type_index_is_one_based_and_unknown_indexes_refuse() {
    assert_eq!(format_from_type_index(1), Some(ExportFormat::Csv));
    assert_eq!(format_from_type_index(2), Some(ExportFormat::Json));
    assert_eq!(format_from_type_index(0), None);
    assert_eq!(format_from_type_index(3), None);
}

#[test]
fn each_format_carries_its_extension_and_index() {
    assert_eq!(ExportFormat::Csv.extension(), "csv");
    assert_eq!(ExportFormat::Csv.type_index(), 1);
    assert_eq!(ExportFormat::Json.extension(), "json");
    assert_eq!(ExportFormat::Json.type_index(), 2);
}

#[test]
fn cancelling_is_the_win32_cancel_code() {
    // HRESULT_FROM_WIN32(ERROR_CANCELLED): 0x800704C7.
    assert!(is_cancel(0x8007_04C7));
    assert!(!is_cancel(0));
    assert!(!is_cancel(0x8000_0005));
}

#[test]
fn the_file_name_decides_the_format_and_the_type_list_decides_the_rest() {
    let format = |path: &str, index| format_for(std::path::Path::new(path), index);
    // What is in a file must match what its name says.
    assert_eq!(format(r"C:\a\apps.json", 1), Some(ExportFormat::Json));
    assert_eq!(format(r"C:\a\apps.CSV", 2), Some(ExportFormat::Csv));
    assert_eq!(format(r"C:\a\apps.txt", 2), Some(ExportFormat::Json));
    assert_eq!(format(r"C:\a\apps", 1), Some(ExportFormat::Csv));
    assert_eq!(format(r"C:\a\apps", 9), None);
}
