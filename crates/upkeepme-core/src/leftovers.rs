//! Leftovers: what an uninstalled app left behind, and how
//! likely each item belongs to that app.
//!
//! Behaviour port of `ConfidenceRecords`,
//! `ConfidenceCollection` and `ConfidenceLevel` in
//! `ref/bcu/source/UninstallTools/Junk/Confidence/` (BCU,
//! Apache-2.0). Every reason below keeps BCU's exact
//! number; the plain sentence is our wording for the
//! window, replacing BCU's `Localisation` strings. The
//! score is how likely a match is, not a permission to
//! remove anything: only `safety` decides that (see the
//! Phase 5 rules in `docs/phases/steps/PHASE5-STEPS.md`).
//!
//! A reason is stored once, in the order it was first
//! given: BCU's `ConfidenceCollection.AddRange` drops a
//! record already present, and `GetRawConfidence` sums
//! what is stored. The level follows
//! `ConfidenceCollection.GetConfidence`: no reasons at
//! all is `Unknown`, below 0 is `Bad`, 0 and 1
//! `Questionable`, 2 to 4 `Good`, 5 or more `VeryGood`.
//! The window calls `Bad` "Uncertain".

/// What kind of thing a leftover is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeftoverKind {
    /// A folder on disk.
    Folder,
    /// A file on disk.
    File,
    /// A registry key.
    RegistryKey,
    /// A registry value.
    RegistryValue,
}

/// The rating of a leftover, from its reasons' total.
/// `Bad` is shown to the user as "Uncertain" (see
/// [`ConfidenceLevel::label`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfidenceLevel {
    /// No reasons at all.
    Unknown,
    /// Below 0. The window calls this "Uncertain".
    Bad,
    /// 0 or 1.
    Questionable,
    /// 2 to 4.
    Good,
    /// 5 or more.
    VeryGood,
}

impl ConfidenceLevel {
    /// The wording for the window: `Bad` as "Uncertain",
    /// the rest as BCU's `Confidence_*` strings.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Bad => "Uncertain",
            Self::Questionable => "Questionable",
            Self::Good => "Good",
            Self::VeryGood => "Very good",
        }
    }
}

/// One reason for a leftover's rating, ported from
/// `ConfidenceRecords` in
/// `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceRecords.cs`
/// (BCU, Apache-2.0). Each variant's number is BCU's
/// `Change`, exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfidenceReason {
    /// `CompanyNameDidNotMatch`, -2.
    CompanyNameDidNotMatch,
    /// `CompanyNameMatch`, 4.
    CompanyNameMatch,
    /// `AllSubdirsMatched`, 4.
    AllSubdirsMatched,
    /// `DirectoryStillUsed`, -7.
    DirectoryStillUsed,
    /// `ExplicitConnection`, 4.
    ExplicitConnection,
    /// `ItemNameEqualsCompanyName`, -2.
    ItemNameEqualsCompanyName,
    /// `ProductNameDodgyMatch`, -2.
    ProductNameDodgyMatch,
    /// `ProductNamePerfectMatch`, 2.
    ProductNamePerfectMatch,
    /// `QuestionableDirectoryName`, -3.
    QuestionableDirectoryName,
    /// `IsUninstallerRegistryKey`, 20.
    IsUninstallerRegistryKey,
    /// `IsStoreApp`, -10.
    IsStoreApp,
    /// `IsEmptyFolder`, 4.
    IsEmptyFolder,
    /// `ExecutablesArePresent`, -4.
    ExecutablesArePresent,
    /// `FilesArePresent`, 0.
    FilesArePresent,
    /// `ManyFilesArePresent`, -2.
    ManyFilesArePresent,
    /// `ProgramNameIsStillUsed`, -4.
    ProgramNameIsStillUsed,
    /// `FolderHasNoSubdirectories`, 2.
    FolderHasNoSubdirectories,
    /// `PublisherIsStillUsed`, -4.
    PublisherIsStillUsed,
    /// `UsedBySimilarNamedApp`, -2.
    UsedBySimilarNamedApp,
    /// `DirectlyInsideKnownFolder`, -1.
    DirectlyInsideKnownFolder,
}

impl ConfidenceReason {
    /// BCU's `ConfidenceRecord.Change`: how much this
    /// reason moves the total.
    pub fn change(&self) -> i32 {
        match self {
            Self::CompanyNameDidNotMatch => -2,
            Self::CompanyNameMatch => 4,
            Self::AllSubdirsMatched => 4,
            Self::DirectoryStillUsed => -7,
            Self::ExplicitConnection => 4,
            Self::ItemNameEqualsCompanyName => -2,
            Self::ProductNameDodgyMatch => -2,
            Self::ProductNamePerfectMatch => 2,
            Self::QuestionableDirectoryName => -3,
            Self::IsUninstallerRegistryKey => 20,
            Self::IsStoreApp => -10,
            Self::IsEmptyFolder => 4,
            Self::ExecutablesArePresent => -4,
            Self::FilesArePresent => 0,
            Self::ManyFilesArePresent => -2,
            Self::ProgramNameIsStillUsed => -4,
            Self::FolderHasNoSubdirectories => 2,
            Self::PublisherIsStillUsed => -4,
            Self::UsedBySimilarNamedApp => -2,
            Self::DirectlyInsideKnownFolder => -1,
        }
    }

    /// A plain sentence for the window, in place of
    /// BCU's `Localisation` string.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::CompanyNameDidNotMatch => "The company name does not match",
            Self::CompanyNameMatch => "The company name matches",
            Self::AllSubdirsMatched => "All subfolders match",
            Self::DirectoryStillUsed => "Still used by another app",
            Self::ExplicitConnection => "The uninstaller explicitly mentions this item",
            Self::ItemNameEqualsCompanyName => "Its name is a whole publisher category",
            Self::ProductNameDodgyMatch => "Its name only partly matches",
            Self::ProductNamePerfectMatch => "Its name matches exactly",
            Self::QuestionableDirectoryName => "Its folder name is questionable",
            Self::IsUninstallerRegistryKey => "It is an uninstall registry entry",
            Self::IsStoreApp => "Removing Store app data is risky",
            Self::IsEmptyFolder => "The folder is empty",
            Self::ExecutablesArePresent => "Executables are still in it",
            Self::FilesArePresent => "Files are still in it",
            Self::ManyFilesArePresent => "Many files are still in it",
            Self::ProgramNameIsStillUsed => "Its program name is still used",
            Self::FolderHasNoSubdirectories => "It has no subfolders",
            Self::PublisherIsStillUsed => "Its publisher is still used",
            Self::UsedBySimilarNamedApp => "It might belong to an app with a similar name",
            Self::DirectlyInsideKnownFolder => "It sits directly in a known folder",
        }
    }
}

/// The total of the reasons' numbers, as BCU's
/// `ConfidenceCollection.GetRawConfidence` sums them.
/// Reasons are counted as given; a caller that stores
/// them in a [`Leftover`] has them de-duplicated first.
pub fn raw_confidence(reasons: &[ConfidenceReason]) -> i32 {
    reasons.iter().map(ConfidenceReason::change).sum()
}

/// The level for a set of reasons, as BCU's
/// `ConfidenceCollection.GetConfidence` decides it: no
/// reasons is `Unknown`, below 0 is `Bad`, 0 and 1
/// `Questionable`, 2 to 4 `Good`, 5 or more `VeryGood`.
pub fn confidence_level(reasons: &[ConfidenceReason]) -> ConfidenceLevel {
    if reasons.is_empty() {
        return ConfidenceLevel::Unknown;
    }
    let total = raw_confidence(reasons);
    if total < 0 {
        ConfidenceLevel::Bad
    } else if total < 2 {
        ConfidenceLevel::Questionable
    } else if total < 5 {
        ConfidenceLevel::Good
    } else {
        ConfidenceLevel::VeryGood
    }
}

/// One thing an uninstalled app left behind, with the
/// reasons it was rated for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    /// What kind of thing it is.
    pub kind: LeftoverKind,
    /// Where it is: a file system path, or a registry
    /// path for registry items.
    pub location: String,
    /// The ID of the app it may belong to (see
    /// `App::id` in `crate::app`).
    pub app_id: String,
    /// The reasons, each once, in the order first given.
    pub reasons: Vec<ConfidenceReason>,
}

impl Leftover {
    /// A leftover with its reasons de-duplicated, keeping
    /// the first occurrence of each reason.
    pub fn new(
        kind: LeftoverKind,
        location: impl Into<String>,
        app_id: impl Into<String>,
        reasons: impl IntoIterator<Item = ConfidenceReason>,
    ) -> Self {
        let mut leftover = Self {
            kind,
            location: location.into(),
            app_id: app_id.into(),
            reasons: Vec::new(),
        };
        for reason in reasons {
            leftover.add_reason(reason);
        }
        leftover
    }

    /// Add a reason, unless it is already there: the same
    /// reason counts once.
    pub fn add_reason(&mut self, reason: ConfidenceReason) {
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }

    /// The total of this leftover's reasons, as BCU's
    /// `GetRawConfidence` sums them.
    pub fn raw_score(&self) -> i32 {
        raw_confidence(&self.reasons)
    }

    /// This leftover's rating from its reasons.
    pub fn confidence(&self) -> ConfidenceLevel {
        confidence_level(&self.reasons)
    }
}
