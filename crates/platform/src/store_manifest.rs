//! Pure reading of a Store package's `AppxManifest.xml`:
//! the `Properties` display name, publisher display name,
//! logo and `AllowExternalContent`, plus the
//! `ms-resource:` candidate keys `resources.pri` is asked
//! for. No Windows calls, so every rule is tested
//! directly.
//!
//! Behaviour port of `TryGetAppManifest`, `ExtractDisplayName`
//! and `ExtractDisplayIcon` in
//! `ref/bcu/source/StoreAppHelper/AppManager.cs` (BCU,
//! Apache-2.0) and of `Test-RemovableAppxManifest` in
//! `ref/mole/bin/uninstall.ps1` (Mole, GPL-3.0): the
//! `Package`/`Properties` lookup uses local names, so a
//! namespace prefix does not matter, and
//! `AllowExternalContent` absent, `false` or `0` is
//! removable while any other value is not. Mole's
//! `Get-AppxPackageManifest` is replaced by reading the
//! file BCU reads, `AppxManifest.xml` in the install
//! folder.

use std::path::{Path, PathBuf};

/// What a manifest says about external content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestEvidence {
    /// No `AllowExternalContent`, or `false` / `0`.
    Removable,
    /// `AllowExternalContent` is set to anything else.
    ExternalContent,
    /// The manifest could not be read, or has no
    /// `Properties` section: the evidence is unknown.
    CannotTell,
}

/// The `Properties` section of one manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestProperties {
    pub display_name: Option<String>,
    pub publisher_display_name: Option<String>,
    pub logo: Option<String>,
    pub evidence: ManifestEvidence,
}

/// Read and parse `AppxManifest.xml` in `install_dir`.
/// `None` when the file cannot be read or has no
/// `Properties` section: callers mark the evidence
/// "cannot tell" instead of guessing.
pub fn read_manifest(install_dir: &Path) -> Option<ManifestProperties> {
    let text = std::fs::read_to_string(install_dir.join("AppxManifest.xml")).ok()?;
    parse_manifest(&text)
}

/// Parse the `Properties` section of a manifest text.
/// `None` when there is no `Properties` element.
pub fn parse_manifest(text: &str) -> Option<ManifestProperties> {
    let inner = properties_inner(text)?;
    let mut properties = ManifestProperties {
        display_name: child_text(inner, "DisplayName"),
        publisher_display_name: child_text(inner, "PublisherDisplayName"),
        logo: child_text(inner, "Logo"),
        evidence: ManifestEvidence::Removable,
    };
    if let Some(value) = child_text(inner, "AllowExternalContent") {
        properties.evidence = if value.eq_ignore_ascii_case("false") || value == "0" {
            ManifestEvidence::Removable
        } else {
            ManifestEvidence::ExternalContent
        };
    }
    Some(properties)
}

/// The text between the first `<Properties>` and its
/// matching close tag, skipping XML comments.
fn properties_inner(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(tag) = next_tag(rest) {
        if tag.name == "Properties" && !tag.closing && !tag.self_closing {
            let after = &rest[tag.end..];
            let close = find_close_tag(after, "Properties")?;
            return Some(&after[..close.0]);
        }
        rest = &rest[tag.end..];
    }
    None
}

/// The text of the first child element called `name`
/// inside `inner`, entity-decoded and trimmed. `None`
/// when the child is absent or empty.
fn child_text(inner: &str, name: &str) -> Option<String> {
    let mut rest = inner;
    while let Some(tag) = next_tag(rest) {
        if tag.name == name && !tag.closing {
            if tag.self_closing {
                return None;
            }
            let after = &rest[tag.end..];
            let close = find_close_tag(after, name)?;
            let value = decode_entities(after[..close.0].trim());
            return (!value.is_empty()).then_some(value);
        }
        rest = &rest[tag.end..];
    }
    None
}

struct Tag {
    /// Local name, without any namespace prefix.
    name: String,
    closing: bool,
    self_closing: bool,
    /// Byte offset of the `<`.
    start: usize,
    /// Byte offset just past the `>`.
    end: usize,
}

/// The next `<...>` tag in `text`, skipping comments and
/// processing instructions. `end` is the byte offset just
/// past the `>` from the start of `text`. `None` when
/// there is none.
fn next_tag(text: &str) -> Option<Tag> {
    let mut pos = 0;
    loop {
        let open = pos + text[pos..].find('<')?;
        if text[open..].starts_with("<!--") {
            let close = open + text[open..].find("-->")? + 3;
            pos = close;
            continue;
        }
        if text[open..].starts_with("<?") || text[open..].starts_with("<!") {
            let close = open + text[open..].find('>')? + 1;
            pos = close;
            continue;
        }
        let close = open + text[open..].find('>')?;
        let inside = text[open + 1..close].trim();
        let closing = inside.starts_with('/');
        let body = inside.strip_prefix('/').unwrap_or(inside).trim();
        let self_closing = body.ends_with('/');
        let name = body
            .split([' ', '/', '\t', '\r', '\n'])
            .next()
            .unwrap_or("")
            .trim_start_matches('/')
            .rsplit(':')
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .to_owned();
        if name.is_empty() {
            pos = close + 1;
            continue;
        }
        return Some(Tag {
            name,
            closing,
            self_closing,
            start: open,
            end: close + 1,
        });
    }
}

/// `(start, end)` of the first `</name>` tag in `text`,
/// `end` just past the `>`.
fn find_close_tag(text: &str, name: &str) -> Option<(usize, usize)> {
    let mut rest = text;
    let mut offset = 0;
    while let Some(tag) = next_tag(rest) {
        if tag.closing && tag.name == name {
            return Some((offset + tag.start, offset + tag.end));
        }
        offset += tag.end;
        rest = &rest[tag.end..];
    }
    None
}

/// Decode the five predefined XML entities and numeric
/// character references in `text`. Unknown entities are
/// left as written.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            out.push_str(after);
            return out;
        };
        let entity = &after[..semi];
        let decoded = match entity {
            "amp" => Some("&".to_owned()),
            "lt" => Some("<".to_owned()),
            "gt" => Some(">".to_owned()),
            "quot" => Some("\"".to_owned()),
            "apos" => Some("'".to_owned()),
            _ => entity.strip_prefix('#').and_then(|digits| {
                let value = if let Some(hex) = digits.strip_prefix('x') {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    digits.parse::<u32>().ok()
                };
                value.and_then(char::from_u32).map(|c| c.to_string())
            }),
        };
        match decoded {
            Some(value) => out.push_str(&value),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}

/// The `resources.pri` keys BCU asks for an `ms-resource:`
/// name, in BCU's order: the last segment under
/// `resources/`, then the path after the first segment,
/// then the name as written. Empty when `raw` is not an
/// `ms-resource:` reference.
pub fn ms_resource_candidates(raw: &str, short_name: &str) -> Vec<String> {
    let Some(rest) = raw
        .get(.."ms-resource:".len())
        .filter(|prefix| prefix.eq_ignore_ascii_case("ms-resource:"))
        .map(|_| &raw["ms-resource:".len()..])
    else {
        return Vec::new();
    };
    // The authority (package name) is the first component;
    // BCU's second key is the path after it, as written.
    let mut segments = rest.split('/').filter(|segment| !segment.is_empty());
    if segments.next().is_none() {
        return Vec::new();
    }
    let mut keys = Vec::new();
    if let Some(last) = rest.rsplit('/').next().filter(|s| !s.is_empty()) {
        keys.push(format!("ms-resource://{short_name}/resources/{last}"));
    }
    let rest_path = segments.collect::<Vec<_>>().join("/");
    if !rest_path.is_empty() {
        keys.push(format!("ms-resource://{short_name}/{rest_path}"));
    }
    keys.push(raw.to_owned());
    keys
}

/// The logo file BCU would show: the logo itself, then
/// its `scale-100` variant, then the `en-us` variant.
/// `None` when none of the files exist.
pub fn display_icon_path(install_dir: &Path, logo: &str) -> Option<PathBuf> {
    let candidate = install_dir.join(logo);
    if candidate.is_file() {
        return Some(candidate);
    }
    let scaled = candidate.with_extension("scale-100.png");
    if scaled.is_file() {
        return Some(scaled);
    }
    let localized = install_dir.join("en-us").join(logo);
    let localized = localized.with_extension("scale-100.png");
    if localized.is_file() {
        return Some(localized);
    }
    None
}
