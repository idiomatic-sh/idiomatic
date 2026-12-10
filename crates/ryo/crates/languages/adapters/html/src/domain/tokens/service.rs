//! The `tokens` service: free functions named by verb over the token kinds, with no IO and no ports.

#[cfg(test)]
use super::constants::STANDARD;
#[cfg(test)]
use ryo_language::NameText;

/// The standard the token names come from, and its version.
#[cfg(test)]
#[must_use = "returns the WHATWG HTML tokenizer standard version identifier"]
pub(crate) fn standard() -> NameText<'static> {
    NameText::from(STANDARD)
}
