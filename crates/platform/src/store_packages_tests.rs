//! Tests for the pure parts of the Store package
//! reader: `AppxManifest.xml` parsing, `ms-resource:`
//! candidate keys and logo lookup. The WinRT listing
//! itself is covered by the read-only `real_` test.

use crate::store_packages::{
    ManifestEvidence, display_icon_path, ms_resource_candidates, parse_manifest, read_manifest,
};
use crate::test_support::TempTree;
use std::path::{Path, PathBuf};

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
