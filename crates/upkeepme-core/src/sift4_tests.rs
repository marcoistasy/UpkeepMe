//! Tests for the Sift4 `SimplestDistance` port in
//! [`crate::sift4`], from `ref/bcu/source/KlocTools/Tools/Sift4.cs`
//! (BCU, Apache-2.0).

use crate::sift4::simplest_distance;

#[test]
fn identical_strings_have_distance_zero() {
    assert_eq!(simplest_distance("Acme", "Acme"), 0);
    assert_eq!(simplest_distance("", ""), 0);
    assert_eq!(simplest_distance("Über App", "Über App"), 0);
}

#[test]
fn an_empty_side_is_the_other_side_length() {
    assert_eq!(simplest_distance("", "abc"), 3);
    assert_eq!(simplest_distance("abc", ""), 3);
}

#[test]
fn a_single_substitution_or_insertion_counts_once() {
    assert_eq!(simplest_distance("abc", "abd"), 1);
    assert_eq!(simplest_distance("hello", "hallo"), 1);
    assert_eq!(simplest_distance("ab", "ba"), 1);
}

#[test]
fn missing_characters_count_to_the_longer_length() {
    assert_eq!(simplest_distance("aaaa", "aa"), 2);
    assert_eq!(simplest_distance("Acme Editor", "Acme Editor 2.0"), 4);
}

#[test]
fn well_different_names_are_far_apart() {
    assert!(simplest_distance("Acme Tools", "Acme Photos") >= 4);
    assert!(simplest_distance("FanControl", "Toolbox") >= 4);
}
