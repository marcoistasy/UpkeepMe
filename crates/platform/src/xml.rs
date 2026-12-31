//! A small XML reader shared by the Store manifest
//! and Chocolatey `.nuspec` parsers: tags by local
//! name (namespaces do not matter), entity decoding,
//! and child-element text. No XML dependency is taken
//! for two files with a handful of fields.

pub(crate) struct Tag {
    /// Local name, without any namespace prefix.
    pub(crate) name: String,
    pub(crate) closing: bool,
    pub(crate) self_closing: bool,
    /// Byte offset of the `<`, from the start of the
    /// text `next_tag` was given.
    pub(crate) start: usize,
    /// Byte offset just past the `>`, from the start of
    /// the text `next_tag` was given.
    pub(crate) end: usize,
}

/// The text between the first `<section>` and its
/// matching close tag, skipping XML comments.
/// `None` when there is no such element.
pub(crate) fn section_inner<'a>(text: &'a str, section: &str) -> Option<&'a str> {
    let mut rest = text;
    while let Some(tag) = next_tag(rest) {
        if tag.name == section && !tag.closing && !tag.self_closing {
            let after = &rest[tag.end..];
            let close = find_close_tag(after, section)?;
            return Some(&after[..close.0]);
        }
        rest = &rest[tag.end..];
    }
    None
}

/// The text of the first child element called `name`
/// inside `inner`, entity-decoded and trimmed. `None`
/// when the child is absent or empty.
pub(crate) fn child_text(inner: &str, name: &str) -> Option<String> {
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

/// The next `<...>` tag in `text`, skipping comments
/// and processing instructions. `end` is the byte
/// offset just past the `>` from the start of `text`.
/// `None` when there is none.
pub(crate) fn next_tag(text: &str) -> Option<Tag> {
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
pub(crate) fn find_close_tag(text: &str, name: &str) -> Option<(usize, usize)> {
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
pub(crate) fn decode_entities(text: &str) -> String {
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
