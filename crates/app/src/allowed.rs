//! Features that change the PC stay off until they have been
//! tested. `--try <name>` switches one on for this start only;
//! nothing is remembered between starts.

/// A feature that changes the PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Uninstall,
    Leftovers,
}

impl Feature {
    /// The name the user writes after `--try`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Uninstall => "uninstall",
            Self::Leftovers => "leftovers",
        }
    }

    /// Every feature, for looking names up.
    pub const ALL: &[Self] = &[Self::Uninstall, Self::Leftovers];

    /// The feature with this name, or `None` for an unknown name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|feature| feature.name() == name)
    }
}

/// Features switched on without `--try`. A feature joins
/// this list only after it has been tested on a real PC.
pub const ON_BY_DEFAULT: &[Feature] = &[Feature::Uninstall];

/// Reads every `--try <name>` in `args`. An unknown name, a
/// missing name, or `--try` together with `--demo` is an error:
/// the app stops with the message instead of starting half on.
/// The same feature given twice is still one feature.
pub fn parse_try(args: &[String], demo: bool) -> Result<Vec<Feature>, String> {
    let mut tried = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] != "--try" {
            index += 1;
            continue;
        }
        if demo {
            return Err(
                "--try cannot be used with --demo. Start without --demo to try a feature."
                    .to_owned(),
            );
        }
        index += 1;
        let Some(name) = args.get(index) else {
            return Err("--try needs a feature name, such as --try uninstall.".to_owned());
        };
        let Some(feature) = Feature::from_name(name) else {
            return Err(format!(
                "\"{name}\" is not a feature. Use uninstall or leftovers."
            ));
        };
        if !tried.contains(&feature) {
            tried.push(feature);
        }
        index += 1;
    }
    Ok(tried)
}

/// Whether `feature` is on for this start: by default, or
/// switched on with `--try`.
pub fn is_on(feature: Feature, tried: &[Feature]) -> bool {
    ON_BY_DEFAULT.contains(&feature) || tried.contains(&feature)
}

/// The window title for this start. A feature switched on with
/// `--try` is marked, so a testing start never looks like the
/// normal app.
pub fn window_title(tried: &[Feature]) -> String {
    let names: Vec<&str> = Feature::ALL
        .iter()
        .filter(|feature| tried.contains(feature))
        .map(|feature| feature.name())
        .collect();
    if names.is_empty() {
        "UpkeepMe".to_owned()
    } else {
        format!("UpkeepMe (testing: {})", names.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn on_by_default_includes_uninstall() {
        assert_eq!(ON_BY_DEFAULT, &[Feature::Uninstall] as &[Feature]);
        assert!(ON_BY_DEFAULT.contains(&Feature::Uninstall));
    }

    #[test]
    fn feature_names_are_written_lowercase() {
        assert_eq!(Feature::Uninstall.name(), "uninstall");
        assert_eq!(Feature::Leftovers.name(), "leftovers");
        assert_eq!(Feature::from_name("uninstall"), Some(Feature::Uninstall));
        assert_eq!(Feature::from_name("leftovers"), Some(Feature::Leftovers));
        assert_eq!(Feature::from_name("Uninstall"), None);
        assert_eq!(Feature::from_name("Leftovers"), None);
        assert_eq!(Feature::from_name("clean"), None);
        assert_eq!(Feature::from_name(""), None);
    }

    #[test]
    fn leftovers_is_off_by_default() {
        assert!(!ON_BY_DEFAULT.contains(&Feature::Leftovers));
        assert!(!is_on(Feature::Leftovers, &[]));
        assert!(is_on(Feature::Leftovers, &[Feature::Leftovers]));
        assert_eq!(
            parse_try(&args(&["--try", "leftovers"]), false),
            Ok(vec![Feature::Leftovers])
        );
        assert_eq!(
            window_title(&[Feature::Leftovers]),
            "UpkeepMe (testing: leftovers)"
        );
        assert_eq!(
            window_title(&[Feature::Uninstall, Feature::Leftovers]),
            "UpkeepMe (testing: uninstall, leftovers)"
        );
    }

    #[test]
    fn try_switches_one_feature_on_for_this_start_only() {
        assert_eq!(parse_try(&args(&[]), false), Ok(vec![]));
        assert_eq!(
            parse_try(&args(&["--try", "uninstall"]), false),
            Ok(vec![Feature::Uninstall])
        );
        // Given twice, it is still one feature.
        assert_eq!(
            parse_try(&args(&["--try", "uninstall", "--try", "uninstall"]), false),
            Ok(vec![Feature::Uninstall])
        );
        // Other arguments are left alone.
        assert_eq!(
            parse_try(&args(&["upkeepme.exe", "--try", "uninstall"]), false),
            Ok(vec![Feature::Uninstall])
        );
    }

    #[test]
    fn try_with_demo_or_unknown_or_missing_stops_with_a_message() {
        assert!(
            parse_try(&args(&["--try", "uninstall"]), true)
                .unwrap_err()
                .contains("--demo")
        );
        assert!(
            parse_try(&args(&["--try", "clean"]), false)
                .unwrap_err()
                .contains("clean")
        );
        assert!(
            parse_try(&args(&["--try"]), false)
                .unwrap_err()
                .contains("--try")
        );
    }

    #[test]
    fn a_feature_is_on_only_from_the_default_or_try() {
        assert!(is_on(Feature::Uninstall, &[]));
        assert!(is_on(Feature::Uninstall, &[Feature::Uninstall]));
    }

    #[test]
    fn the_title_marks_a_tried_feature() {
        assert_eq!(window_title(&[]), "UpkeepMe");
        assert_eq!(
            window_title(&[Feature::Uninstall]),
            "UpkeepMe (testing: uninstall)"
        );
        assert!(window_title(&[Feature::Uninstall]).ends_with("(testing: uninstall)"));
    }
}
