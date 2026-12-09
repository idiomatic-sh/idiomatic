//! Public `ScreenedFile`, `ScreenedRule`, and `FileLend` types for the per-file screening pass.

use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::screen::types::Verdict;
use core::fmt;
use ryo_language::{FactSource, NumberedFile, Symbols};

/// Screening verdict assigned to one enabled binding of a visited file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenedRule {
    /// Canonical binding place in `ScanInputs.bindings`.
    pub binding: BindingPlace,
    /// Two-pass screening verdict.
    pub verdict: Verdict,
}

/// Ordered screening verdicts produced for every enabled binding of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenedFile {
    /// Verdicts in enabled-binding order.
    rules: Vec<ScreenedRule>,
}

impl ScreenedFile {
    /// Wraps the ordered verdicts returned by a [`super::interface::ScreeningPass`].
    #[must_use = "Return ScreenedFile from ScreeningPass::pass."]
    pub fn new(rules: Vec<ScreenedRule>) -> Self {
        Self { rules }
    }

    /// Borrows the ordered per-binding verdicts for the scan driver.
    #[must_use = "Inspect screened verdicts to skip, certify, or evaluate each binding."]
    pub(crate) fn rules(&self) -> &[ScreenedRule] {
        &self.rules
    }
}

/// Language lend passed into [`super::interface::ScreeningPass::pass`].
pub enum FileLend<'l, 'a, F>
where
    F: FactSource + ?Sized,
{
    /// Language's numbered file and symbol arena borrowed inside `TypedReader::visit`.
    Lent {
        /// Lent numbered file (tree, words, dictionaries, notes, concrete `FactSource`).
        file: &'l mut NumberedFile<'a, F>,
        /// Lent per-file symbol arena.
        symbols: &'l mut Symbols,
    },
    /// No language lend (unclaimed file, failed read, or notes-only path).
    NotLent,
}

impl<F> fmt::Debug for FileLend<'_, '_, F>
where
    F: FactSource + ?Sized,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lent { file, .. } => f
                .debug_struct(stringify!(Lent))
                .field(stringify!(file), file)
                .finish_non_exhaustive(),
            Self::NotLent => f.write_str(stringify!(NotLent)),
        }
    }
}
