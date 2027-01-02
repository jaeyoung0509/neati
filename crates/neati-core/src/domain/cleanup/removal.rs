//! Why an authorized unit did not go.

/// Why a unit is still there, or partly there. The words say what happened;
/// the kind says what it means for the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalError {
    /// It was left alone: it is no longer what was approved, or the last check
    /// before the first unlink said no.
    Kept(String),
    /// It could not be removed. All of it is still there.
    Failed(String),
    /// Removing stopped midway. Some of it is gone.
    Stopped(String),
}

impl RemovalError {
    /// The same answer, said in other words.
    pub fn reworded(self, words: impl FnOnce(String) -> String) -> Self {
        match self {
            Self::Kept(reason) => Self::Kept(words(reason)),
            Self::Failed(reason) => Self::Failed(words(reason)),
            Self::Stopped(reason) => Self::Stopped(words(reason)),
        }
    }
}

impl std::fmt::Display for RemovalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Kept(reason) | Self::Failed(reason) | Self::Stopped(reason)) = self;
        formatter.write_str(reason)
    }
}
