//! Shared parameter kinds paired with their Rust spellings.

use super::collections::refinements::interface::RefinementsItem as _;
use super::collections::refinements::positional::item::PositionalItem;
use super::collections::refinements::receiver::item::ReceiverItem;
use super::collections::refinements::variadic::item::VariadicItem;
use ryo_language::ParameterKind;

/// A method's receiver.
pub(crate) const RECEIVER: (ParameterKind, &str) = (ParameterKind::Receiver, ReceiverItem::TEXT);
/// An ordinary positional parameter.
pub(crate) const POSITIONAL: (ParameterKind, &str) =
    (ParameterKind::Positional, PositionalItem::TEXT);
/// C variadics have a Rust-specific spelling distinct from their shared kind.
pub(crate) const VARIADIC: (ParameterKind, &str) =
    (ParameterKind::VariadicPositional, VariadicItem::TEXT);
