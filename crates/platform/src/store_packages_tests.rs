//! Tests for the pure parts of the Store package
//! reader: `AppxManifest.xml` parsing, `ms-resource:`
//! candidate keys and logo lookup. The WinRT listing
//! itself is covered by the read-only `real_` test.

use crate::store_packages::{
    ManifestEvidence, choose_display_name, choose_publisher, current_user_sid, display_icon_path,
    ms_resource_candidates, parse_manifest, pri_text_from_buffer, process_user_sid, read_manifest,
};
use crate::test_support::TempTree;
use std::path::{Path, PathBuf};

#[test]
fn a_process_user_sid_reads_the_process_that_calls_it() {
    assert_eq!(
        process_user_sid(std::process::id()).expect("this process's user"),
        current_user_sid().expect("current user")
    );
    assert!(process_user_sid(u32::MAX).is_err(), "no such process");
}

#[test]
fn manifest_properties_read_namespaced_display_and_publisher() {
    let text = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/f12">
  <Properties>
    <DisplayName>ms-resource://Acme.App/resources/DisplayName</DisplayName>
    <PublisherDisplayName>Acme Corp</PublisherDisplayName>
    <Logo>Images\Logo.png</Logo>
  </Properties>
</Package>"#;
    let parsed = parse_manifest(text).expect("manifest must parse");
    assert_eq!(
        parsed.display_name.as_deref(),
        Some("ms-resource://Acme.App/resources/DisplayName")
    );
    assert_eq!(parsed.publisher_display_name.as_deref(), Some("Acme Corp"));
    assert_eq!(parsed.logo.as_deref(), Some(r"Images\Logo.png"));
    // No AllowExternalContent node is removable.
    assert_eq!(parsed.evidence, ManifestEvidence::Removable);
}

#[test]
fn allow_external_content_false_and_zero_are_removable_true_and_one_are_not() {
    let with = |value: &str| {
        parse_manifest(&format!(
            "<Package><Properties><AllowExternalContent>{value}</AllowExternalContent></Properties></Package>"
        ))
        .expect("manifest must parse")
        .evidence
    };
    assert_eq!(with("false"), ManifestEvidence::Removable);
    assert_eq!(with("False"), ManifestEvidence::Removable);
    assert_eq!(with("0"), ManifestEvidence::Removable);
    assert_eq!(with("true"), ManifestEvidence::ExternalContent);
    assert_eq!(with("1"), ManifestEvidence::ExternalContent);
}

#[test]
fn a_manifest_without_properties_is_not_parseable() {
    assert!(parse_manifest("<Package><Applications /></Package>").is_none());
    assert!(parse_manifest("not xml at all").is_none());
    assert!(parse_manifest("").is_none());
}

#[test]
fn manifest_text_decodes_xml_entities() {
    let parsed = parse_manifest(
        "<Package><Properties><DisplayName>Café &amp; Co</DisplayName></Properties></Package>",
    )
    .expect("manifest must parse");
    assert_eq!(parsed.display_name.as_deref(), Some("Café & Co"));
}

#[test]
fn read_manifest_reads_the_file_in_the_install_folder() {
    let tree = TempTree::new();
    let dir = tree.dir("Acme.App");
    tree.file(
        "Acme.App\\AppxManifest.xml",
        "<Package><Properties><DisplayName>Acme</DisplayName></Properties></Package>",
    );
    let parsed = read_manifest(Path::new(&dir)).expect("manifest file must read");
    assert_eq!(parsed.display_name.as_deref(), Some("Acme"));
    assert!(read_manifest(Path::new(&tree.dir("Empty"))).is_none());
}

#[test]
fn ms_resource_candidates_try_resources_then_the_rest_then_the_raw_key() {
    let candidates =
        ms_resource_candidates("ms-resource://Acme.App/strings/en-US/display", "Acme.App");
    assert_eq!(
        candidates,
        vec![
            "ms-resource://Acme.App/resources/display".to_owned(),
            "ms-resource://Acme.App/strings/en-US/display".to_owned(),
            "ms-resource://Acme.App/strings/en-US/display".to_owned(),
        ]
    );
    let plain = ms_resource_candidates("ms-resource://Acme.App/resources/DisplayName", "Acme.App");
    assert!(plain.contains(&"ms-resource://Acme.App/resources/DisplayName".to_owned()));
    assert!(ms_resource_candidates("Plain Name", "Acme.App").is_empty());
    assert!(ms_resource_candidates("ms-resource:", "Acme.App").is_empty());
}

#[test]
fn pri_text_stops_at_the_first_nul() {
    let mut buffer: Vec<u16> = "Acme App".encode_utf16().collect();
    buffer.push(0);
    buffer.extend("leftover".encode_utf16());
    assert_eq!(pri_text_from_buffer(&buffer), Some("Acme App".to_owned()));
    assert_eq!(pri_text_from_buffer(&[0, 0]), None);
    assert_eq!(
        pri_text_from_buffer(&"  Beta  ".encode_utf16().collect::<Vec<_>>()),
        Some("Beta".to_owned())
    );
}

#[test]
fn an_unresolved_ms_resource_name_falls_back_to_the_package_display_name() {
    let ms = Some("ms-resource://Acme.App/resources/DisplayName");
    assert_eq!(
        choose_display_name(ms, Some("Acme from Package"), None),
        Some("Acme from Package".to_owned())
    );
    assert_eq!(
        choose_display_name(ms, None, Some("Acme from pri")),
        Some("Acme from pri".to_owned()),
        "a resolved name wins"
    );
    assert_eq!(
        choose_display_name(Some("Acme Plain"), Some("Acme from Package"), None),
        Some("Acme Plain".to_owned()),
        "a plain manifest name wins"
    );
    assert_eq!(
        choose_display_name(ms, Some("ms-resource://Acme.App/other"), None),
        ms.map(str::to_owned),
        "two ms-resource values leave the first for the package-name fallback"
    );
}

#[test]
fn a_publisher_is_never_ms_resource_text() {
    let ms = Some("ms-resource://Acme.App/resources/Publisher");
    assert_eq!(
        choose_publisher(ms, Some("Acme Corp"), None),
        Some("Acme Corp".to_owned())
    );
    assert_eq!(
        choose_publisher(ms, Some("ms-resource://Acme.App/other"), None),
        None
    );
    assert_eq!(
        choose_publisher(Some("Acme Plain"), Some("Acme Corp"), None),
        Some("Acme Plain".to_owned())
    );
}

#[test]
fn display_icon_prefers_the_logo_then_the_scale_100_variant() {
    let tree = TempTree::new();
    let dir = PathBuf::from(tree.dir("Acme.App"));
    assert_eq!(display_icon_path(&dir, r"Images\Logo.png"), None);
    tree.file("Acme.App\\Images\\Logo.png", "png");
    assert_eq!(
        display_icon_path(&dir, r"Images\Logo.png"),
        Some(dir.join(r"Images\Logo.png"))
    );
    let other = PathBuf::from(tree.dir("Beta.App"));
    tree.file("Beta.App\\Images\\Logo.scale-100.png", "png");
    assert_eq!(
        display_icon_path(&other, r"Images\Logo.png"),
        Some(other.join(r"Images\Logo.scale-100.png"))
    );
    // Only larger sizes, by name and by folder.
    let large = PathBuf::from(tree.dir("Large.App"));
    tree.file("Large.App\\Images\\Logo.scale-400.png", "png");
    assert_eq!(
        display_icon_path(&large, r"Images\Logo.png"),
        Some(large.join(r"Images\Logo.scale-400.png"))
    );
    tree.file("Large.App\\Images\\scale-200\\Logo.png", "png");
    assert_eq!(
        display_icon_path(&large, r"Images\Logo.png"),
        Some(large.join(r"Images\scale-200\Logo.png"))
    );
}

#[test]
fn real_store_packages_list_returns_full_names_and_counts_only() {
    // Read-only: prints counts, never package names.
    let start = std::time::Instant::now();
    let packages = crate::store_packages::list_store_packages()
        .expect("PackageManager must list the current user's packages");
    println!(
        "real Store listing took {:?}: {} packages, {} with an install location, {} removable, {} external content, {} cannot tell",
        start.elapsed(),
        packages.len(),
        packages
            .iter()
            .filter(|p| p.install_location.is_some())
            .count(),
        packages
            .iter()
            .filter(|p| p.manifest == ManifestEvidence::Removable)
            .count(),
        packages
            .iter()
            .filter(|p| p.manifest == ManifestEvidence::ExternalContent)
            .count(),
        packages
            .iter()
            .filter(|p| p.manifest == ManifestEvidence::CannotTell)
            .count(),
    );
    assert!(
        packages.iter().all(|p| !p.package_name.is_empty()),
        "every listed package has a full name"
    );
}
