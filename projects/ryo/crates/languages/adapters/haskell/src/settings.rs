//! Immutable settings for the Haskell syntax-tree provider.

/// Configuration passed when constructing the Haskell provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

    /// Construct settings targeting the latest supported Haskell edition (`HaskellEdition::Ghc2024`).
    #[must_use = "discarding the constructed settings drops the configured edition"]
    pub const fn latest() -> Self {
        Self {
            edition: HaskellEdition::Ghc2024,
        }
    }

    /// Configured Haskell language edition.
    #[must_use = "returns a value that should be used by the caller"]
    pub const fn edition(self) -> HaskellEdition {
        self.edition
    }
}

/// Haskell language standard edition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HaskellEdition {
    /// Haskell 98.
    Haskell98,
    /// Haskell 2010.
    Haskell2010,
    /// GHC 2021.
    Ghc2021,
    /// GHC 2024 (latest supported by the linked grammar).
    Ghc2024,
}
