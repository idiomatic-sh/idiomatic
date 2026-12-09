//! Published scalar binding points and the syntax used by the compiled text-glob matcher.
use crate::compare::types::Function;
use crate::run::types::OperatorsPoint;

/// Binding a camel function.
pub(super) const CAMEL: OperatorsPoint = OperatorsPoint::Bind(Function::Camel);
/// Binding a concat function.
pub(super) const CONCAT: OperatorsPoint = OperatorsPoint::Bind(Function::Concat);
/// Binding a ends with function.
pub(super) const ENDS_WITH: OperatorsPoint = OperatorsPoint::Bind(Function::EndsWith);
/// Binding a float text gte function.
pub(super) const FLOAT_TEXT_GTE: OperatorsPoint =
    OperatorsPoint::Bind(Function::FloatTextGreaterOrEqual);
/// Binding a glob any function.
pub(super) const GLOB_ANY: OperatorsPoint = OperatorsPoint::Bind(Function::GlobAny);
/// Binding a integer successor function.
pub(super) const INTEGER_SUCCESSOR: OperatorsPoint =
    OperatorsPoint::Bind(Function::IntegerSuccessor);
/// Binding a kebab function.
pub(super) const KEBAB: OperatorsPoint = OperatorsPoint::Bind(Function::Kebab);
/// Binding a lower function.
pub(super) const LOWER: OperatorsPoint = OperatorsPoint::Bind(Function::Lower);
/// Binding a matches function.
pub(super) const MATCHES: OperatorsPoint = OperatorsPoint::Bind(Function::Matches);
/// Binding a natural lt function.
pub(super) const NATURAL_LT: OperatorsPoint = OperatorsPoint::Bind(Function::NaturalLess);
/// Binding a numeric gte function.
pub(super) const NUMERIC_GTE: OperatorsPoint =
    OperatorsPoint::Bind(Function::NumericGreaterOrEqual);
/// Binding a pascal function.
pub(super) const PASCAL: OperatorsPoint = OperatorsPoint::Bind(Function::Pascal);
/// Binding a snake function.
pub(super) const SNAKE: OperatorsPoint = OperatorsPoint::Bind(Function::Snake);
/// Binding a starts with function.
pub(super) const STARTS_WITH: OperatorsPoint = OperatorsPoint::Bind(Function::StartsWith);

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
