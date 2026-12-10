//! Canonical percent flag spellings in ascending ASCII mask order.

/// Canonical percent flag spellings indexed by 5-bit flag mask.
pub(crate) const FLAG_SPELLINGS: [&str; 32] = [
    "", " ", "#", " #", "+", " +", "#+", " #+", "-", " -", "#-", " #-", "+-", " +-", "#+-", " #+-",
    "0", " 0", "#0", " #0", "+0", " +0", "#+0", " #+0", "-0", " -0", "#-0", " #-0", "+-0", " +-0",
    "#+-0", " #+-0",
];

/// Why the format relations are only partly known.
pub(crate) const INCOMPLETE: &str =
    "format parsing needs complete decoded string inputs and source syntax";
