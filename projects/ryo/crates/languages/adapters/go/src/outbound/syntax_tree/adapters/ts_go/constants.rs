//! Lexical, grammar, and binding constants for the `tree-sitter-go` syntax-tree adapter.

/// UTF-8 byte order mark skipped at the start of a Go source file.
pub(super) const BOM: char = '\u{feff}';

/// Initial preorder traversal stack capacity.
pub(super) const WALK_STACK_INIT_CAP: usize = 32;

/// Hexadecimal integer literal lowercase prefix.
pub(super) const HEX_LOWER: &str = "0x";

/// Hexadecimal integer literal uppercase prefix.
pub(super) const HEX_UPPER: &str = "0X";

/// Octal integer literal lowercase prefix.
pub(super) const OCT_LOWER: &str = "0o";

/// Octal integer literal uppercase prefix.
pub(super) const OCT_UPPER: &str = "0O";

/// Binary integer literal lowercase prefix.
pub(super) const BIN_LOWER: &str = "0b";

/// Binary integer literal uppercase prefix.
pub(super) const BIN_UPPER: &str = "0B";

/// Tree-sitter Go named kind string for `comment`.
pub(super) const KIND_COMMENT: &str = "comment";

/// Tree-sitter Go field name `alias`.
pub(super) const FIELD_ALIAS: &str = "alias";
/// Tree-sitter Go field name `body`.
pub(super) const FIELD_BODY: &str = "body";
/// Tree-sitter Go field name `communication`.
pub(super) const FIELD_COMMUNICATION: &str = "communication";
/// Tree-sitter Go field name `field`.
pub(super) const FIELD_FIELD: &str = "field";
/// Tree-sitter Go field name `initializer`.
pub(super) const FIELD_INITIALIZER: &str = "initializer";
/// Tree-sitter Go field name `key`.
pub(super) const FIELD_KEY: &str = "key";
/// Tree-sitter Go field name `left`.
pub(super) const FIELD_LEFT: &str = "left";
/// Tree-sitter Go field name `name`.
pub(super) const FIELD_NAME: &str = "name";
/// Tree-sitter Go field name `operand`.
pub(super) const FIELD_OPERAND: &str = "operand";
/// Tree-sitter Go field name `operator`.
pub(super) const FIELD_OPERATOR: &str = "operator";
/// Tree-sitter Go field name `package`.
pub(super) const FIELD_PACKAGE: &str = "package";
/// Tree-sitter Go field name `parameters`.
pub(super) const FIELD_PARAMETERS: &str = "parameters";
/// Tree-sitter Go field name `path`.
pub(super) const FIELD_PATH: &str = "path";
/// Tree-sitter Go field name `receiver`.
pub(super) const FIELD_RECEIVER: &str = "receiver";
/// Tree-sitter Go field name `result`.
pub(super) const FIELD_RESULT: &str = "result";
/// Tree-sitter Go field name `right`.
pub(super) const FIELD_RIGHT: &str = "right";
/// Tree-sitter Go field name `type`.
pub(super) const FIELD_TYPE: &str = "type";
/// Tree-sitter Go field name `type_parameters`.
pub(super) const FIELD_TYPE_PARAMETERS: &str = "type_parameters";
/// Tree-sitter Go field name `value`.
pub(super) const FIELD_VALUE: &str = "value";

/// Go operator spelling `:=`.
pub(super) const OP_DEFINE: &str = ":=";
/// Go operator spelling `=`.
pub(super) const OP_ASSIGN: &str = "=";
/// Go operator spelling `+`.
pub(super) const OP_PLUS: &str = "+";
/// Go operator spelling `-`.
pub(super) const OP_MINUS: &str = "-";
/// Go operator spelling `<-`.
pub(super) const OP_ARROW: &str = "<-";

/// Go binding kind name `import`.
pub(super) const BINDING_KIND_IMPORT: &str = "import";
/// Go binding kind name `const`.
pub(super) const BINDING_KIND_CONST: &str = "const";
/// Go binding kind name `var`.
pub(super) const BINDING_KIND_VAR: &str = "var";
/// Go binding kind name `type`.
pub(super) const BINDING_KIND_TYPE: &str = "type";
/// Go binding kind name `function`.
pub(super) const BINDING_KIND_FUNCTION: &str = "function";
/// Go binding kind name `parameter`.
pub(super) const BINDING_KIND_PARAMETER: &str = "parameter";
/// Go binding kind name `receiver`.
pub(super) const BINDING_KIND_RECEIVER: &str = "receiver";
/// Go binding kind name `result`.
pub(super) const BINDING_KIND_RESULT: &str = "result";

/// Go blank identifier spelling.
pub(super) const BLANK_IDENT: &str = "_";

/// Primary declaration item key for `SyntaxProperty::BindingDeclaration`.
pub(super) const PRIMARY_DECL: &str = "primary";

/// Additional declaration item key for `SyntaxProperty::BindingDeclaration`.
pub(super) const ADDITIONAL_DECL: &str = "additional";

/// Source byte threshold above which the C-side `tree_sitter::Parser` is dropped on reset to bound RSS.
pub(super) const PARSER_DROP_THRESHOLD_BYTES: usize = 256_usize * 1024_usize;

/// Retained symbol capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_SYMBOLS_RETAIN_CAP: usize = 512_usize;

/// Retained occurrence map capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_OCCURRENCES_RETAIN_CAP: usize = 2_048_usize;

/// Retained scope-node map capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_SCOPES_RETAIN_CAP: usize = 256_usize;

/// Retained additional-declaration buffer capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_EXTRA_DECLS_RETAIN_CAP: usize = 16_usize;

/// Retained scope and undo-mark stack capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_STACK_RETAIN_CAP: usize = 64_usize;

/// Retained raw comments buffer capacity cap in worker-local `TsGoStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;
