//! Exporting the app list to CSV and JSON, as pure functions.
//!
//! `to_csv` and `to_json` take `&[App]` and return bytes or
//! text: no file, no dialog and no Windows call. The caller
//! decides where the result goes. The field order is the same
//! in both formats: name, publisher, version, size in bytes,
//! size source, install date, source, install folder,
//! uninstall command, registry keys and package names.
//!
//! Unknown is its own value in both formats: an empty field
//! in CSV and `null` in JSON, never `0`, never an empty
//! string standing in for a failed read. In CSV a value that
//! starts with `=`, `+`, `-`, `@`, a tab or a carriage
//! return is prefixed with a single quote, so Excel cannot
//! run it as a formula. The CSV starts with a UTF-8 byte
//! order mark, so Excel reads accented and non-Latin names
//! correctly.

use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::app::{App, AppSource, SizeSource};

const HEADERS: [&str; 11] = [
    "name",
    "publisher",
    "version",
    "size_bytes",
    "size_source",
    "install_date",
    "source",
    "install_folder",
    "uninstall_command",
    "registry_keys",
    "package_names",
];

/// The CSV bytes, starting with the UTF-8 byte order mark.
pub fn to_csv(apps: &[App]) -> Vec<u8> {
    let mut out = String::new();
    out.push_str(&HEADERS.join(","));
    out.push_str("\r\n");
    for app in apps {
        let fields: Vec<String> = app
            .csv_fields()
            .iter()
            .map(|field| csv_escape(field))
            .collect();
        out.push_str(&fields.join(","));
        out.push_str("\r\n");
    }
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(out.as_bytes());
    bytes
}

/// The JSON text, one object per app in the order given.
pub fn to_json(apps: &[App]) -> String {
    if apps.is_empty() {
        return "[]\n".to_owned();
    }
    let mut out = String::new();
    out.push_str("[\n");
    for (index, app) in apps.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        out.push_str("  {\n");
        for (field_index, (key, value)) in app.json_fields().into_iter().enumerate() {
            if field_index > 0 {
                out.push_str(",\n");
            }
            out.push_str(&format!("    \"{key}\": "));
            push_json_value(&mut out, &value);
        }
        out.push_str("\n  }");
    }
    out.push_str("\n]\n");
    out
}

/// One value in a JSON object: a string, a number, an array
/// of strings, or `null` for unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
enum JsonField {
    Text(String),
    Number(u64),
    List(Vec<String>),
    Null,
}

impl App {
    /// The CSV fields, in header order, before escaping.
    fn csv_fields(&self) -> Vec<String> {
        let mut fields = Vec::with_capacity(HEADERS.len());
        fields.push(text_or_empty(self.name.as_known()));
        fields.push(text_or_empty(self.publisher.as_known()));
        fields.push(text_or_empty(self.version.as_known()));
        let size = self.size.as_known();
        fields.push(size.map_or(String::new(), |size| size.bytes.to_string()));
        fields.push(size.map_or(String::new(), |size| {
            size_source_name(size.source).to_owned()
        }));
        fields.push(
            self.install_date
                .as_known()
                .and_then(|date| iso_date(*date))
                .unwrap_or_default(),
        );
        fields.push(source_name(self.source).to_owned());
        fields.push(text_or_empty(self.install_folder.as_known()));
        fields.push(text_or_empty(self.uninstall_command.as_known()));
        let keys = self.registry_keys_full();
        fields.push(join_paths(&keys));
        fields.push(join_paths(&self.package_names));
        fields
    }

    /// The JSON fields, in header order.
    fn json_fields(&self) -> Vec<(&'static str, JsonField)> {
        let size = self.size.as_known();
        Vec::from([
            ("name", text_field(self.name.as_known())),
            ("publisher", text_field(self.publisher.as_known())),
            ("version", text_field(self.version.as_known())),
            (
                "size_bytes",
                size.map_or(JsonField::Null, |size| JsonField::Number(size.bytes)),
            ),
            (
                "size_source",
                size.map_or(JsonField::Null, |size| {
                    JsonField::Text(size_source_name(size.source).to_owned())
                }),
            ),
            (
                "install_date",
                self.install_date
                    .as_known()
                    .and_then(|date| iso_date(*date))
                    .map_or(JsonField::Null, JsonField::Text),
            ),
            (
                "source",
                JsonField::Text(source_name(self.source).to_owned()),
            ),
            ("install_folder", text_field(self.install_folder.as_known())),
            (
                "uninstall_command",
                text_field(self.uninstall_command.as_known()),
            ),
            ("registry_keys", JsonField::List(self.registry_keys_full())),
            ("package_names", JsonField::List(self.package_names.clone())),
        ])
    }

    fn registry_keys_full(&self) -> Vec<String> {
        self.registry_keys
            .iter()
            .map(|key| key.full_path())
            .collect()
    }
}

fn join_paths(values: &[String]) -> String {
    values.join(";")
}

fn text_or_empty(value: Option<&String>) -> String {
    value.map_or(String::new(), String::clone)
}

fn text_field(value: Option<&String>) -> JsonField {
    value.map_or(JsonField::Null, |text| JsonField::Text(text.clone()))
}

fn size_source_name(source: SizeSource) -> &'static str {
    match source {
        SizeSource::Registry => "registry",
        SizeSource::Measured => "measured",
        SizeSource::Estimated => "estimated",
    }
}

fn source_name(source: AppSource) -> &'static str {
    match source {
        AppSource::Registry => "registry",
        AppSource::Store => "store",
        AppSource::Steam => "steam",
        AppSource::Scoop => "scoop",
        AppSource::Chocolatey => "chocolatey",
        AppSource::WindowsFeature => "windows-feature",
        AppSource::Unregistered => "unregistered",
    }
}

/// Escape one CSV field. A leading `=`, `+`, `-`, `@`, tab or
/// carriage return is prefixed with a single quote so Excel
/// cannot run it as a formula; a field containing a comma, a
/// quote or a line break is quoted, with quotes doubled.
fn csv_escape(field: &str) -> String {
    let mut value = field.to_owned();
    if value
        .chars()
        .next()
        .is_some_and(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'))
    {
        value.insert(0, '\'');
    }
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

fn push_json_value(out: &mut String, value: &JsonField) {
    match value {
        JsonField::Text(text) => push_json_string(out, text),
        JsonField::Number(number) => {
            let _ = write!(out, "{number}");
        }
        JsonField::List(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                push_json_string(out, item);
            }
            out.push(']');
        }
        JsonField::Null => out.push_str("null"),
    }
}

fn push_json_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `YYYY-MM-DD` for a date at or after the epoch. There is no
/// date crate in the workspace, so the civil conversion is
/// written out here, as in `crates/app/src/records.rs`.
fn iso_date(date: SystemTime) -> Option<String> {
    let days = date.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64 / 86_400 + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    Some(format!("{year:04}-{month:02}-{day:02}"))
}
