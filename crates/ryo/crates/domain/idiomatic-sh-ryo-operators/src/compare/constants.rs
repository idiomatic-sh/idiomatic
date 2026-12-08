//! Published scalar binding points and the syntax used by the compiled text-glob matcher.
use instrumentation::{PointName, point_literal};

/// Binding a camel function.
pub(super) const CAMEL: PointName = point_literal(b"operators.compare.bind.camel");
/// Binding a concat function.
pub(super) const CONCAT: PointName = point_literal(b"operators.compare.bind.concat");
/// Binding a ends with function.
pub(super) const ENDS_WITH: PointName = point_literal(b"operators.compare.bind.ends_with");
/// Binding a float text gte function.
pub(super) const FLOAT_TEXT_GTE: PointName =
    point_literal(b"operators.compare.bind.float_text_gte");
/// Binding a glob any function.
pub(super) const GLOB_ANY: PointName = point_literal(b"operators.compare.bind.glob_any");
/// Binding a integer successor function.
pub(super) const INTEGER_SUCCESSOR: PointName =
    point_literal(b"operators.compare.bind.integer_successor");
/// Binding a kebab function.
pub(super) const KEBAB: PointName = point_literal(b"operators.compare.bind.kebab");
/// Binding a lower function.
pub(super) const LOWER: PointName = point_literal(b"operators.compare.bind.lower");
/// Binding a matches function.
pub(super) const MATCHES: PointName = point_literal(b"operators.compare.bind.matches");
/// Binding a natural lt function.
pub(super) const NATURAL_LT: PointName = point_literal(b"operators.compare.bind.natural_lt");
/// Binding a numeric gte function.
pub(super) const NUMERIC_GTE: PointName = point_literal(b"operators.compare.bind.numeric_gte");
/// Binding a pascal function.
pub(super) const PASCAL: PointName = point_literal(b"operators.compare.bind.pascal");
/// Binding a snake function.
pub(super) const SNAKE: PointName = point_literal(b"operators.compare.bind.snake");
/// Binding a starts with function.
pub(super) const STARTS_WITH: PointName = point_literal(b"operators.compare.bind.starts_with");

/// Native spelling of a raised flag when compared as text.
pub(super) const TRUE: super::types::ScalarText<'static> = super::types::ScalarText("true");
/// Native spelling of a lowered flag when compared as text.
pub(super) const FALSE: super::types::ScalarText<'static> = super::types::ScalarText("false");

use crate::compare::concepts::glob_pattern::types::{GlobPiece, RegexFragment};
/// A whole path segment wildcard that must retain interpreter semantics.
pub(crate) const OPTIONAL_DIRECTORY: GlobPiece<'static> = GlobPiece("**/");
/// Whole-value matching with wildcards spanning line breaks.
pub(crate) const REGEX_START: RegexFragment = RegexFragment("(?s)^");
/// The compiled spelling of the glob's star.
pub(crate) const REGEX_STAR: RegexFragment = RegexFragment(".*");
/// Begin an alternative group without allocating a capture.
pub(crate) const REGEX_GROUP: RegexFragment = RegexFragment("(?:");
