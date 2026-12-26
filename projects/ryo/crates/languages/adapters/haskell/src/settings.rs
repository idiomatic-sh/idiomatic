//! Immutable settings for the Haskell syntax-tree provider.

/// Configuration passed when constructing the Haskell provider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Settings {
    /// Target Haskell language edition.
    edition: HaskellEdition,
}

impl Settings {
    /// Construct settings targeting `edition`.
    #[must_use = "discarding the constructed settings drops the configured edition"]
    pub const fn new(edition: HaskellEdition) -> Self {
        Self { edition }
    }

    /// Configured Haskell language edition.
    #[must_use = "returns a value that should be used by the caller"]
    pub const fn edition(self) -> HaskellEdition {
        self.edition
    }
}

/// Haskell language standard edition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HaskellEdition {
    /// Haskell 98.
    Haskell98,
    /// Haskell 2010.
    Haskell2010,
    /// GHC 2021.
    Ghc2021,
    /// GHC 2024 (latest supported by the linked grammar).
    #[default]
    Ghc2024,
}
