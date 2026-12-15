//! The names of this concept.
use ryo_language::NameText;
/// The text `next-token`.
pub(crate) const NEXT_TOKEN: &str = "next-token";
/// The text `matching-delimiter`.
pub(crate) const MATCHING_DELIMITER: &str = "matching-delimiter";
/// The text `enclosing-delimiter`.
pub(crate) const ENCLOSING_DELIMITER: &str = "enclosing-delimiter";
/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[NameText<'static>] = &[
    NameText(NEXT_TOKEN),
    NameText(MATCHING_DELIMITER),
    NameText(ENCLOSING_DELIMITER),
];
