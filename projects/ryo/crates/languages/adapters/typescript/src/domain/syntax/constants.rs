//! The scope of specialized readers beside the structural syntax relation.

use ryo_language::{PropertyId, SyntaxProperty};

/// What opens a documentation comment, as `JSDoc` and TypeScript read it.
pub(crate) const DOC_OPEN: &str = "/**";
/// The empty block comment, which opens as a documentation comment does and documents nothing.
pub(crate) const EMPTY_BLOCK: &str = "/**/";
/// The name a `CommonJS` import is called by.
pub(crate) const REQUIRE: &str = "require";
/// The name of a function's `this` parameter, which types the receiver and is no argument.
pub(crate) const RECEIVER: &str = "this";

/// The configuration identity of a parse that takes no configuration.
pub(crate) const NO_CONFIGURATION: &str = "";

/// Semantic value on a syntax node whose lexical spelling stays source-backed.
pub(crate) const COOKED_VALUE: PropertyId = PropertyId(3_u16);
/// The numeric kind the parser gives a numeric literal: [`FLOAT_NUMBER`] for a Number, [`INTEGER_NUMBER`] for a `BigInt`.
pub(crate) const NUMERIC_KIND: PropertyId = PropertyId(1_u16);
/// The value the parser decoded for a numeric literal: a Number's one binary64 spelling, a `BigInt`'s base-10 digits.
pub(crate) const NUMERIC_VALUE: PropertyId = PropertyId(2_u16);
/// The numeric kind of a Number literal, a binary64 value.
pub(crate) const FLOAT_NUMBER: &str = "float";
/// The numeric kind of a `BigInt` literal, an integer of any size.
pub(crate) const INTEGER_NUMBER: &str = "integer";
/// The property a file's `Program` holds: [`RAISED_FLAG`] when read as TypeScript, [`LOWERED_FLAG`] for JavaScript.
pub(crate) const TYPESCRIPT_SYNTAX_FLAG: PropertyId = PropertyId(12_u16);
/// The text of a raised flag property.
pub(crate) const RAISED_FLAG: &str = "1";
/// The text of a lowered flag property.
pub(crate) const LOWERED_FLAG: &str = "0";

/// An expression whose children could not all be read has no class a query could compare.
pub(crate) const SHAPES_INCOMPLETE: &str = "expression shapes require a complete syntax tree";
/// The prefix a legacy octal literal (`017`) is written with, as the shared reader takes it.
pub(crate) const LEGACY_OCTAL_PREFIX: [u8; 2] = *b"0o";

/// Default diagnostic phase spelling matching `ConnectionService::syntax_error_rows`.
pub(crate) const DIAGNOSTIC_PHASE_PARSE: &[u8] = b"parse";
/// Default diagnostic impact spelling matching `ConnectionService::syntax_error_rows`.
pub(crate) const DIAGNOSTIC_IMPACT_INCOMPLETE: &[u8] = b"incomplete";
/// Default diagnostic code spelling matching `ConnectionService::syntax_error_rows`.
pub(crate) const DIAGNOSTIC_CODE_UNSPECIFIED: &[u8] = b"unspecified";

/// Grammar kinds without a specialized semantic row remain visible through `syntax_tree`.
#[cfg(test)]
pub(crate) const UNREAD_GRAMMAR: &str = "This grammar child has no standalone semantic reader dispatch; readers reach it through its owner, and syntax_tree preserves its structure";

/// Operators exposed on CFG expression sites.
pub(crate) const FLOW_OPERATORS: &[&str] = &[
    "||",
    "&&",
    "??",
    "==",
    "!=",
    "===",
    "!==",
    "<",
    "<=",
    ">",
    ">=",
    "<<",
    ">>",
    ">>>",
    "+",
    "-",
    "*",
    "/",
    "%",
    "**",
    "|",
    "^",
    "&",
    "in",
    "instanceof",
];

/// Properties read from the live program.
pub(crate) const CONTEXTUAL: &[SyntaxProperty] = &[
    SyntaxProperty::BindingId,
    SyntaxProperty::BindingKind,
    SyntaxProperty::BindingState,
    SyntaxProperty::BindingAccess,
    SyntaxProperty::BindingReads,
    SyntaxProperty::BindingWrites,
    SyntaxProperty::ScopeId,
    SyntaxProperty::FlowReachable,
    SyntaxProperty::FlowImplicitReturn,
    SyntaxProperty::PatternStatus,
    SyntaxProperty::PatternFlags,
    SyntaxProperty::PatternCharacter,
    SyntaxProperty::PatternClass,
    SyntaxProperty::BindingDepth,
    SyntaxProperty::BindingValueReads,
    SyntaxProperty::BindingDeclaration,
    SyntaxProperty::StringDecoded,
    SyntaxProperty::StringEscaped,
    SyntaxProperty::FlowPath,
    SyntaxProperty::PatternSequence,
    SyntaxProperty::PatternIssue,
    SyntaxProperty::PatternReference,
    SyntaxProperty::BindingTarget,
];

/// Unescaped identifier bytes that preserve their value during name resolution.
pub(crate) const IDENTIFIER_BYTES: &[u8] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_$";
