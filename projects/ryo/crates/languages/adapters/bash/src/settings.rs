//! Immutable settings for the Bash syntax-tree provider.

/// Configuration passed when constructing the Bash provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Settings {
    /// Target Bash language version.
    version: BashVersion,
}

impl Settings {
    /// Construct settings targeting `version`.
    #[must_use = "discarding the constructed settings drops the configured version"]
    pub const fn new(version: BashVersion) -> Self {
        Self { version }
    }

    /// Construct settings targeting the latest supported GNU Bash version (`BashVersion::Bash5`).
    #[must_use = "discarding the constructed settings drops the configured version"]
    pub const fn latest() -> Self {
        Self {
            version: BashVersion::Bash5,
        }
    }

    /// Configured Bash language version.
    #[must_use = "returns a value that should be used by the caller"]
    pub const fn version(self) -> BashVersion {
        self.version
    }
}

/// Target GNU Bash language version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BashVersion {
    /// GNU Bash 3.2.
    Bash3,
    /// GNU Bash 4.4.
    Bash4,
    /// GNU Bash 5.2 (latest supported by the linked grammar).
    Bash5,
}
