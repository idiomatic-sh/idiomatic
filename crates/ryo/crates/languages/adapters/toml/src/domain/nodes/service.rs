//! The `nodes` service: free functions named by verb over the node kinds, with no IO and no ports.

#[cfg(test)]
use super::constants::STANDARD;
#[cfg(test)]
use ryo_language::NameText;

/// The standard the node names come from, and its version.
#[cfg(test)]
#[must_use = "returns the standard identifier for TOML node kinds"]
pub(crate) fn standard() -> NameText<'static> {
    NameText::from(STANDARD)
}
