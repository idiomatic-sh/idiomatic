//! The names of the `syntax` concept: the reasons no relation models a kind of the trees, which `sample` gives.

/// A string occurring within an explicit annotation field.
pub(crate) const ANNOTATION_SEED: &str = "annotation";

/// An incomplete frontend cannot establish the complete identifier set.
pub(crate) const IDENTIFIERS_INCOMPLETE: &str = "identifiers require a complete syntax tree";

/// Literal category preserved from the parser's typed scalar payload.
pub(crate) const SCALAR_KIND: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((2_u16).to_le_bytes());
/// Parser-owned scalar payload used by structural equality.
pub(crate) const SCALAR_VALUE: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((3_u16).to_le_bytes());
/// The imaginary component of a complex scalar, as IEEE bits.
pub(crate) const SCALAR_IMAGINARY: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((4_u16).to_le_bytes());
/// Meaningful debug text retained by a formatted/template interpolation.
pub(crate) const INTERPOLATION_DEBUG: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((5_u16).to_le_bytes());
/// Explicit interpolation conversion, distinct from no conversion.
pub(crate) const INTERPOLATION_CONVERSION: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((6_u16).to_le_bytes());
/// Typed numeric payload categories; these are AST identity, not runtime equality.
/// Parser-derived integer payload category.
pub(crate) const INTEGER_SCALAR: &str = "integer";
/// Parser-derived float payload category.
pub(crate) const FLOAT_SCALAR: &str = "float";
/// Parser-derived complex payload category.
pub(crate) const COMPLEX_SCALAR: &str = "complex";
/// Parser-derived bytes payload category.
pub(crate) const BYTES_SCALAR: &str = "bytes";

/// A parsed boolean is distinct from an integer of equal runtime value.
pub(crate) const BOOLEAN_SCALAR: &str = "boolean";
/// The unique None literal category.
pub(crate) const NONE_SCALAR: &str = "none";
/// The unique ellipsis literal category.
pub(crate) const ELLIPSIS_SCALAR: &str = "ellipsis";

/// Compiler future-annotations activation from a validated module prefix.
pub(crate) const MODULE_FUTURE_ANNOTATIONS: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((8_u16).to_le_bytes());

/// A valid module-prefix future directive enabled postponed annotations.
pub(crate) const MODULE_FUTURE_ANNOTATIONS_ENABLED: &str = "enabled";
/// No valid module compiler directive enables postponed annotations.
pub(crate) const MODULE_FUTURE_ANNOTATIONS_DISABLED: &str = "disabled";

/// When the module's annotations are evaluated: never where they stand under the future import or in a stub (a stub is never
/// run), else where they stand.
pub(crate) const MODULE_ANNOTATION_TIMING: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((9_u16).to_le_bytes());
/// The module's annotations are postponed.
pub(crate) const MODULE_ANNOTATIONS_DEFERRED: &str = "deferred";
/// The module's annotations are evaluated where they stand.
pub(crate) const MODULE_ANNOTATIONS_IMMEDIATE: &str = "immediate";

/// What a declaration `x: T` without a value does to `x` in the module: binds it in a stub (the typing specification reads it as
/// the declaration of `x`), gives it no value in a module that runs.
pub(crate) const MODULE_ANNOTATED_DECLARATIONS: ryo_language::PropertyId =
    ryo_language::property_id_from_le_bytes((10_u16).to_le_bytes());
/// A declaration without a value binds the name it declares.
pub(crate) const MODULE_DECLARATIONS_DECLARED: &str = "declared";
/// A declaration without a value gives the name no value.
pub(crate) const MODULE_DECLARATIONS_UNBOUND: &str = "unbound";

/// The provenance and label of a name the language itself provides.
pub(crate) const BUILTIN: &str = "builtin";

/// The label of a name or member that is not there.
pub(crate) const ABSENT: &str = "absent";

/// The separator of a dotted module path.
pub(crate) const DOT: &str = ".";

/// An expression no relation reads by itself.
#[cfg(test)]
pub(crate) const EXPRESSION: &str = "an expression no relation reads by itself: the relations read the names, calls and strings inside it";

/// A node the standard lacks, which the relations read through the construct it is in.
#[cfg(test)]
pub(crate) const EXTRA: &str =
    "a node the standard lacks, which the relations read through the construct it is in";

/// The text of a name, a keyword, a number or a string.
#[cfg(test)]
pub(crate) const LITERAL_TOKEN: &str = "the text of a name, a keyword, a number or a string: the relations read the node it is in, and `string_literal` its decoded text";

/// Never given.
#[cfg(test)]
pub(crate) const NEVER_GIVEN: &str =
    "never given: the lexer gives each operator and delimiter its exact type";

/// Never given.
#[cfg(test)]
pub(crate) const NO_TYPE_COMMENTS: &str = "never given: the library reads no type comments";

/// Never given for a file.
#[cfg(test)]
pub(crate) const NOT_A_FILE: &str = "never given for a file: the standard's form for an expression, an interactive line or a function type parsed alone";

/// Never in a module file.
#[cfg(test)]
pub(crate) const NOT_IN_A_MODULE: &str =
    "never in a module file: the library gives it for an IPython notebook";

/// Never given.
#[cfg(test)]
pub(crate) const NOT_SPLIT: &str = "never given: the language does not split what a keyword token says; the unsplit kind with its `async` or `except*` token holds it";

/// Never a node of the tree.
#[cfg(test)]
pub(crate) const OPERATOR: &str = "never a node of the tree: the operator's token holds it, and a context is where the expression stands";

/// A part the relations read through the construct it is in.
#[cfg(test)]
pub(crate) const PART: &str = "a part the relations read through the construct it is in";

/// A pattern that binds no name of its own.
#[cfg(test)]
pub(crate) const PATTERN: &str =
    "a pattern that binds no name of its own: `defines` reads the captures inside it";

/// A piece of punctuation or an operator.
#[cfg(test)]
pub(crate) const PUNCTUATION: &str = "a piece of punctuation or an operator: syntax between the things the relations read, which read the construct it belongs to";

/// A statement no relation reads by itself.
#[cfg(test)]
pub(crate) const STATEMENT: &str = "a statement no relation reads by itself: the relations read the definitions, names, calls and strings inside it";

/// White space, a line break or an indentation.
#[cfg(test)]
pub(crate) const TRIVIA: &str =
    "white space, a line break or an indentation: `syntax_tree` holds it as it stands";

/// Text the lexer could not read as any token.
#[cfg(test)]
pub(crate) const UNREAD_TEXT: &str =
    "text the lexer could not read as any token: `syntax_error` reads what the library said of it";

/// What an import of every name of a module writes in place of a name.
pub(crate) const EVERYTHING: &str = "*";
