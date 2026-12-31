//! The real Windows Features source: `platform`'s WMI
//! query behind the [`WindowsFeatureSource`] trait. A
//! failed or timed-out query is one problem for the
//! whole scan (BCU throws in the same case); the
//! query runs on a worker thread in `platform` with
//! the 40-second limit, so it never holds up the
//! other lists.

use crate::{ScanProblem, WindowsFeature, WindowsFeatureSource};

/// Windows Features, read through WMI.
pub struct PlatformFeatureSource;

impl WindowsFeatureSource for PlatformFeatureSource {
    fn listing(&self) -> Result<Vec<WindowsFeature>, ScanProblem> {
        platform::list_windows_features()
            .map(|records| {
                records
                    .into_iter()
                    .map(|record| WindowsFeature {
                        feature_name: record.feature_name,
                        display_name: record.display_name,
                        installed: record.enabled,
                        version: None,
                    })
                    .collect()
            })
            .map_err(|err| {
                ScanProblem::new(
                    "features",
                    err.target.clone(),
                    format!("{}: {}", err.operation, err.target),
                )
            })
    }
}
