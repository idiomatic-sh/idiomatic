//! Lexical, capacity, retention, keyword, and diagnostic constants for the Go 1.24 parser.

/// UTF-8 byte order mark skipped at the start of a Go source file.
pub const GO_BOM: char = '\u{feff}';

/// Estimated source bytes per Go AST node for upfront arena reservation.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 8_usize;

/// Estimated source bytes per Go lexical token for upfront token reservation.
pub(crate) const BYTES_PER_TOKEN_ESTIMATE: usize = 5_usize;

/// Minimum initial node buffer reservation for small Go files.
pub(crate) const MIN_NODE_CAP: usize = 32_usize;

/// Minimum initial token buffer reservation for small Go files.
pub(crate) const MIN_TOKEN_CAP: usize = 32_usize;

/// Initial explicit parser continuation stack capacity.
pub(crate) const PARSE_STACK_INIT_CAP: usize = 64_usize;

/// Initial explicit parser value stack capacity.
pub(crate) const VALUE_STACK_INIT_CAP: usize = 32_usize;

/// Initial explicit flattener stack capacity.
pub(crate) const FLATTEN_STACK_INIT_CAP: usize = 64_usize;

/// Retained flat-node, parent-index, and operator-tag buffer capacity cap in [`crate::GoParserStorage`].
pub const NODES_RETAIN_CAP: usize = 4_096_usize;

/// Retained pre-lexed token and delimiter-pair buffer capacity cap in [`crate::GoParserStorage`].
pub const TOKENS_RETAIN_CAP: usize = 4_096_usize;

/// Retained draft AST buffer capacity cap in [`crate::GoParserStorage`].
pub const DRAFT_RETAIN_CAP: usize = 4_096_usize;

/// Retained explicit stack buffer capacity cap in [`crate::GoParserStorage`].
pub const FRAMES_RETAIN_CAP: usize = 256_usize;

/// Maximum total retained element capacity reported by `GoParserStorage::retained_capacity` after reset.
pub const MAX_RETAINED_CAPACITY: usize = NODES_RETAIN_CAP * 3_usize
    + TOKENS_RETAIN_CAP * 2_usize
    + DRAFT_RETAIN_CAP
    + FRAMES_RETAIN_CAP * 4_usize;

/// Bit flag on [`crate::GoLexToken::flags`] indicating an interpreted string contains backslash escapes.
pub(crate) const STR_FLAG_ESCAPED: u8 = 1_u8;

/// Go keyword bytes `go`.
pub(crate) const GO_B_GO: &[u8] = b"go";
/// Go keyword bytes `if`.
pub(crate) const GO_B_IF: &[u8] = b"if";
/// Go keyword bytes `for`.
pub(crate) const GO_B_FOR: &[u8] = b"for";
/// Go keyword bytes `map`.
pub(crate) const GO_B_MAP: &[u8] = b"map";
/// Go keyword bytes `var`.
pub(crate) const GO_B_VAR: &[u8] = b"var";
/// Go keyword bytes `case`.
pub(crate) const GO_B_CASE: &[u8] = b"case";
/// Go keyword bytes `chan`.
pub(crate) const GO_B_CHAN: &[u8] = b"chan";
/// Go keyword bytes `else`.
pub(crate) const GO_B_ELSE: &[u8] = b"else";
/// Go keyword bytes `func`.
pub(crate) const GO_B_FUNC: &[u8] = b"func";
/// Go keyword bytes `goto`.
pub(crate) const GO_B_GOTO: &[u8] = b"goto";
/// Go keyword bytes `type`.
pub(crate) const GO_B_TYPE: &[u8] = b"type";
/// Go keyword bytes `break`.
pub(crate) const GO_B_BREAK: &[u8] = b"break";
/// Go keyword bytes `const`.
pub(crate) const GO_B_CONST: &[u8] = b"const";
/// Go keyword bytes `defer`.
pub(crate) const GO_B_DEFER: &[u8] = b"defer";
/// Go keyword bytes `range`.
pub(crate) const GO_B_RANGE: &[u8] = b"range";
/// Go keyword bytes `import`.
pub(crate) const GO_B_IMPORT: &[u8] = b"import";
/// Go keyword bytes `return`.
pub(crate) const GO_B_RETURN: &[u8] = b"return";
/// Go keyword bytes `select`.
pub(crate) const GO_B_SELECT: &[u8] = b"select";
/// Go keyword bytes `struct`.
pub(crate) const GO_B_STRUCT: &[u8] = b"struct";
/// Go keyword bytes `switch`.
pub(crate) const GO_B_SWITCH: &[u8] = b"switch";
/// Go keyword bytes `default`.
pub(crate) const GO_B_DEFAULT: &[u8] = b"default";
/// Go keyword bytes `package`.
pub(crate) const GO_B_PACKAGE: &[u8] = b"package";
/// Go keyword bytes `continue`.
pub(crate) const GO_B_CONTINUE: &[u8] = b"continue";
/// Go keyword bytes `interface`.
pub(crate) const GO_B_INTERFACE: &[u8] = b"interface";
/// Go keyword bytes `fallthrough`.
pub(crate) const GO_B_FALLTHROUGH: &[u8] = b"fallthrough";

/// Empty text slice fallback.
pub(crate) const GO_EMPTY_STR: &str = "";
/// Blank identifier `_`.
pub(crate) const GO_IDENT_BLANK: &str = "_";
/// Predeclared identifier `nil`.
pub(crate) const GO_IDENT_NIL: &str = "nil";
/// Predeclared identifier `true`.
pub(crate) const GO_IDENT_TRUE: &str = "true";
/// Predeclared identifier `false`.
pub(crate) const GO_IDENT_FALSE: &str = "false";
/// Predeclared identifier `iota`.
pub(crate) const GO_IDENT_IOTA: &str = "iota";
/// Builtin type-argument callee `make`.
pub(crate) const GO_BUILTIN_MAKE: &str = "make";
/// Builtin type-argument callee `new`.
pub(crate) const GO_BUILTIN_NEW: &str = "new";

/// Diagnostic: unterminated block comment.
pub(crate) const GO_ERR_BLOCK_COMMENT: &str = "unterminated Go block comment";
/// Diagnostic: invalid identifier start.
pub(crate) const GO_ERR_IDENT_START: &str = "invalid Go identifier start";
/// Diagnostic: invalid UTF-8 identifier start.
pub(crate) const GO_ERR_UTF8_IDENT_START: &str = "invalid UTF-8 Go identifier start";
/// Diagnostic: invalid non-letter Unicode identifier start.
pub(crate) const GO_ERR_UNICODE_IDENT_START: &str =
    "invalid non-letter Unicode Go identifier start";
/// Diagnostic: invalid operator token.
pub(crate) const GO_ERR_INVALID_OP: &str = "invalid Go operator token";
/// Diagnostic: unexpected character in Go source.
pub(crate) const GO_ERR_UNEXPECTED_CHAR: &str = "unexpected character in Go source";
/// Diagnostic: consecutive underscore in numeric literal.
pub(crate) const GO_ERR_CONSEC_UNDERSCORE: &str = "consecutive underscore in Go numeric literal";
/// Diagnostic: trailing underscore in numeric literal.
pub(crate) const GO_ERR_TRAILING_UNDERSCORE: &str = "trailing underscore in Go numeric literal";
/// Diagnostic: consecutive underscore in radix literal.
pub(crate) const GO_ERR_RADIX_CONSEC_UNDERSCORE: &str =
    "consecutive underscore in Go radix literal";
/// Diagnostic: trailing underscore in radix literal.
pub(crate) const GO_ERR_RADIX_TRAILING_UNDERSCORE: &str = "trailing underscore in Go radix literal";
/// Diagnostic: incomplete escape sequence.
pub(crate) const GO_ERR_INCOMPLETE_ESCAPE: &str = "incomplete Go escape sequence";
/// Diagnostic: octal escape value exceeds 255.
pub(crate) const GO_ERR_OCTAL_OVERFLOW: &str = "Go octal escape value exceeds 255";
/// Diagnostic: invalid octal escape sequence.
pub(crate) const GO_ERR_INVALID_OCTAL_ESCAPE: &str = "invalid Go octal escape sequence";
/// Diagnostic: unknown escape sequence.
pub(crate) const GO_ERR_UNKNOWN_ESCAPE: &str = "unknown Go escape sequence";
/// Diagnostic: truncated hex escape sequence.
pub(crate) const GO_ERR_TRUNCATED_HEX_ESCAPE: &str = "truncated Go hex escape sequence";
/// Diagnostic: invalid hex digit in escape sequence.
pub(crate) const GO_ERR_INVALID_HEX_DIGIT: &str = "invalid hex digit in Go escape sequence";
/// Diagnostic: truncated Unicode escape sequence.
pub(crate) const GO_ERR_TRUNCATED_UNICODE_ESCAPE: &str = "truncated Go Unicode escape sequence";
/// Diagnostic: invalid hex digit in Unicode escape.
pub(crate) const GO_ERR_INVALID_UNICODE_HEX: &str = "invalid hex digit in Go Unicode escape";
/// Diagnostic: invalid Unicode scalar value in escape.
pub(crate) const GO_ERR_INVALID_UNICODE_SCALAR: &str = "invalid Unicode scalar value in Go escape";
/// Diagnostic: leading underscore in exponent.
pub(crate) const GO_ERR_EXP_LEADING_UNDERSCORE: &str = "leading underscore in Go exponent";
/// Diagnostic: consecutive underscore in exponent.
pub(crate) const GO_ERR_EXP_CONSEC_UNDERSCORE: &str = "consecutive underscore in Go exponent";
/// Diagnostic: trailing underscore in exponent.
pub(crate) const GO_ERR_EXP_TRAILING_UNDERSCORE: &str = "trailing underscore in Go exponent";
/// Diagnostic: missing digits in exponent.
pub(crate) const GO_ERR_EXP_MISSING_DIGITS: &str = "missing digits in Go exponent";
/// Diagnostic: unterminated string literal.
pub(crate) const GO_ERR_UNTERM_STRING: &str = "unterminated Go string literal";
/// Diagnostic: unterminated raw string literal.
pub(crate) const GO_ERR_UNTERM_RAW_STRING: &str = "unterminated Go raw string literal";
/// Diagnostic: unterminated rune literal.
pub(crate) const GO_ERR_UNTERM_RUNE: &str = "unterminated Go rune literal";
/// Diagnostic: empty or newline rune literal.
pub(crate) const GO_ERR_EMPTY_RUNE: &str = "empty or newline Go rune literal";
/// Diagnostic: unclosed rune literal.
pub(crate) const GO_ERR_UNCLOSED_RUNE: &str = "unclosed Go rune literal";
/// Diagnostic: binary literal requires at least one digit.
pub(crate) const GO_ERR_BIN_DIGIT: &str = "Go binary literal requires at least one digit";
/// Diagnostic: octal literal requires at least one digit.
pub(crate) const GO_ERR_OCT_DIGIT: &str = "Go octal literal requires at least one digit";
/// Diagnostic: underscore immediately after decimal point.
pub(crate) const GO_ERR_DOT_UNDERSCORE: &str = "underscore immediately after Go decimal point";
/// Diagnostic: invalid digit in octal literal.
pub(crate) const GO_ERR_INVALID_OCT_DIGIT: &str = "invalid digit in Go octal literal";
/// Diagnostic: underscore immediately after hexadecimal point.
pub(crate) const GO_ERR_HEX_DOT_UNDERSCORE: &str =
    "underscore immediately after Go hexadecimal point";
/// Diagnostic: hexadecimal literal requires at least one digit.
pub(crate) const GO_ERR_HEX_DIGIT: &str = "Go hexadecimal literal requires at least one digit";
/// Diagnostic: hexadecimal floating-point literal requires p exponent.
pub(crate) const GO_ERR_HEX_FLOAT_EXP: &str =
    "Go hexadecimal floating-point literal requires p exponent";
/// Diagnostic: unexpected identifier character after numeric literal.
pub(crate) const GO_ERR_NUM_IDENT_SUFFIX: &str =
    "unexpected identifier character after Go numeric literal";
/// Diagnostic: unexpected trailing tokens after top-level declarations.
pub(crate) const GO_ERR_TRAILING_TOKENS: &str =
    "unexpected trailing tokens after Go top-level declarations";
/// Diagnostic: expected declaration keyword.
pub(crate) const GO_ERR_DECL_KEYWORD: &str = "expected Go declaration keyword";
/// Diagnostic: expected semicolon after top-level declaration.
pub(crate) const GO_ERR_TOP_DECL_SEMI: &str = "expected semicolon after Go top-level declaration";
/// Diagnostic: expected semicolon in grouped declaration.
pub(crate) const GO_ERR_GROUPED_DECL_SEMI: &str = "expected semicolon in Go grouped declaration";
/// Diagnostic: unexpected declaration spec frame.
pub(crate) const GO_ERR_DECL_SPEC_FRAME: &str = "unexpected Go declaration spec frame";
/// Diagnostic: expected package clause.
pub(crate) const GO_ERR_PACKAGE_CLAUSE: &str = "expected Go package clause";
/// Diagnostic: expected top-level declaration.
pub(crate) const GO_ERR_TOP_DECL: &str = "expected Go top-level declaration";
/// Diagnostic: expected string literal import path.
pub(crate) const GO_ERR_IMPORT_PATH: &str = "expected string literal Go import path";
/// Diagnostic: unexpected expression frame.
pub(crate) const GO_ERR_EXPR_FRAME: &str = "unexpected Go expression frame";
/// Diagnostic: expected expression.
pub(crate) const GO_ERR_EXPR: &str = "expected Go expression";
/// Diagnostic: missing postfix operand.
pub(crate) const GO_ERR_POSTFIX_OPERAND: &str = "missing Go postfix operand";
/// Diagnostic: unexpected `.(type)` outside type switch guard.
pub(crate) const GO_ERR_TYPE_ASSERT_OUTSIDE_SWITCH: &str =
    "unexpected .(type) outside Go type switch guard";
/// Diagnostic: unexpected callable frame.
pub(crate) const GO_ERR_CALLABLE_FRAME: &str = "unexpected Go callable frame";
/// Diagnostic: expected function literal body.
pub(crate) const GO_ERR_FUNC_LIT_BODY: &str = "expected Go function literal body";
/// Diagnostic: unexpected non-literal postfix frame.
pub(crate) const GO_ERR_NON_LIT_FRAME: &str = "unexpected non-literal Go postfix frame";
/// Diagnostic: expected comma or closing brace in literal value.
pub(crate) const GO_ERR_LIT_VAL_CLOSE: &str = "expected comma or closing brace in Go literal value";
/// Diagnostic: expected comma or closing brace after keyed literal element.
pub(crate) const GO_ERR_KEYED_LIT_CLOSE: &str =
    "expected comma or closing brace after keyed Go literal element";
/// Diagnostic: expected comma or closing parenthesis in parameter list.
pub(crate) const GO_ERR_PARAM_CLOSE: &str =
    "expected comma or closing parenthesis in Go parameter list";
/// Diagnostic: expected comma or closing bracket in type parameter list.
pub(crate) const GO_ERR_TPARAM_CLOSE: &str =
    "expected comma or closing bracket in Go type parameter list";
/// Diagnostic: expected comma or closing bracket in type argument list.
pub(crate) const GO_ERR_TARG_CLOSE: &str =
    "expected comma or closing bracket in Go type argument list";
/// Diagnostic: unexpected parameter frame.
pub(crate) const GO_ERR_PARAM_FRAME: &str = "unexpected Go parameter frame";
/// Diagnostic: empty type parameter list.
pub(crate) const GO_ERR_EMPTY_TPARAMS: &str = "empty Go type parameter list";
/// Diagnostic: empty type argument list.
pub(crate) const GO_ERR_EMPTY_TARGS: &str = "empty Go type argument list";
/// Diagnostic: expected type before generic composite literal.
pub(crate) const GO_ERR_GENERIC_COMPLIT_TYPE: &str =
    "expected type before generic Go composite literal";
/// Diagnostic: expected comma or closing parenthesis in argument list.
pub(crate) const GO_ERR_ARG_CLOSE: &str =
    "expected comma or closing parenthesis in Go argument list";
/// Diagnostic: expected comma or closing bracket in type instantiation expression.
pub(crate) const GO_ERR_TYPE_INST_CLOSE: &str =
    "expected comma or closing bracket in Go type instantiation expression";
/// Diagnostic: missing middle index in 3-index slice expression.
pub(crate) const GO_ERR_SLICE_MID_INDEX: &str =
    "missing middle index in Go 3-index slice expression";
/// Diagnostic: unexpected token.
pub(crate) const GO_ERR_UNEXPECTED_TOK: &str = "unexpected Go token";
/// Diagnostic: missing expression or syntax node.
pub(crate) const GO_ERR_MISSING_NODE: &str = "missing Go expression or syntax node";
/// Diagnostic: expected expression statement.
pub(crate) const GO_ERR_EXPR_STMT: &str = "expected Go expression statement";
/// Diagnostic: expected expression in condition or switch header.
pub(crate) const GO_ERR_COND_EXPR: &str = "expected expression in Go condition or switch header";
/// Diagnostic: expected semicolon between statements.
pub(crate) const GO_ERR_STMT_SEMI: &str = "expected semicolon between Go statements";
/// Diagnostic: expected assignment operator after expression list.
pub(crate) const GO_ERR_ASSIGN_OP: &str = "expected assignment operator after Go expression list";
/// Diagnostic: expected if or block after else.
pub(crate) const GO_ERR_ELSE_TARGET: &str = "expected if or block after Go else";
/// Diagnostic: unexpected statement frame.
pub(crate) const GO_ERR_STMT_FRAME: &str = "unexpected Go statement frame";
/// Diagnostic: unexpected switch frame.
pub(crate) const GO_ERR_SWITCH_FRAME: &str = "unexpected Go switch frame";
/// Diagnostic: unexpected switch case frame.
pub(crate) const GO_ERR_SWITCH_CASE_FRAME: &str = "unexpected Go switch case frame";
/// Diagnostic: expected receive assignment in select case.
pub(crate) const GO_ERR_SELECT_RECV: &str = "expected receive assignment in Go select case";
/// Diagnostic: expected semicolon after struct field.
pub(crate) const GO_ERR_STRUCT_FIELD_SEMI: &str = "expected semicolon after Go struct field";
/// Diagnostic: expected semicolon after interface element.
pub(crate) const GO_ERR_IFACE_ELEM_SEMI: &str = "expected semicolon after Go interface element";
/// Diagnostic: unexpected type frame.
pub(crate) const GO_ERR_TYPE_FRAME: &str = "unexpected Go type frame";
/// Diagnostic: expected Go type.
pub(crate) const GO_ERR_TYPE: &str = "expected Go type";
