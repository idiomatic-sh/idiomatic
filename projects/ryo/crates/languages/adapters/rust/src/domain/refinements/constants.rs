//! Rust declaration spellings and parameter kinds.

use ryo_language::ParameterKind;

/// A method's receiver.
pub(crate) const RECEIVER: (ParameterKind, &str) = (ParameterKind::Receiver, "receiver");
/// An ordinary positional parameter.
pub(crate) const POSITIONAL: (ParameterKind, &str) = (ParameterKind::Positional, "positional");
/// C variadics have a Rust-specific spelling distinct from their shared kind.
pub(crate) const VARIADIC: (ParameterKind, &str) = (ParameterKind::VariadicPositional, "variadic");

/// Row spelling for `Declared::Function`.
pub(super) const FUNCTION: &str = "function";

/// Row spelling for `Declared::Struct`.
pub(super) const STRUCT: &str = "struct";

/// Row spelling for `Declared::Enum`.
pub(super) const ENUM: &str = "enum";

/// Row spelling for `Declared::Trait`.
pub(super) const TRAIT: &str = "trait";

/// Row spelling for `Declared::Variable`.
pub(super) const VARIABLE: &str = "variable";

/// Row spelling for `Declared::Const`.
pub(super) const CONST: &str = "const";

/// Row spelling for `Declared::Static`.
pub(super) const STATIC: &str = "static";

/// Row spelling for `Declared::Module`.
pub(super) const MODULE: &str = "module";

/// Row spelling for `Declared::TypeAlias`.
pub(super) const TYPE_ALIAS: &str = "type-alias";

/// Row spelling for `Declared::Union`.
pub(super) const UNION: &str = "union";

/// Row spelling for `Declared::MacroRules`.
pub(super) const MACRO_RULES: &str = "macro-rules";

/// Row spelling for `Declared::Macro`.
pub(super) const MACRO: &str = "macro";

/// Row spelling for `Declared::Method`.
pub(super) const METHOD: &str = "method";

/// Row spelling for `Declared::AssociatedFunction`.
pub(super) const ASSOCIATED_FUNCTION: &str = "associated-function";

/// Row spelling for `Declared::Variant`.
pub(super) const VARIANT: &str = "variant";

/// Row spelling for `Declared::Field`.
pub(super) const FIELD: &str = "field";

/// Row spelling for `Declared::TupleField`.
pub(super) const TUPLE_FIELD: &str = "tuple-field";

/// Row spelling for `Declared::TypeParameter`.
pub(super) const TYPE_PARAMETER: &str = "type-parameter";

/// Row spelling for `Declared::LifetimeParameter`.
pub(super) const LIFETIME_PARAMETER: &str = "lifetime-parameter";

/// Row spelling for `Declared::ConstParameter`.
pub(super) const CONST_PARAMETER: &str = "const-parameter";

/// Row spelling for `Declared::Use`.
pub(super) const USE: &str = "use";

/// Row spelling for `Declared::ExternCrate`.
pub(super) const EXTERN_CRATE: &str = "extern-crate";

/// Row spelling for `Declared::Implementation`.
pub(super) const IMPLEMENTATION: &str = "impl";

/// Row spelling for `Declared::Label`.
pub(super) const LABEL: &str = "label";
