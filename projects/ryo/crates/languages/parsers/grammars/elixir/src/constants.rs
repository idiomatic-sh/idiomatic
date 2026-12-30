//! Lexical, capacity, diagnostic, and operator-spelling constants for the standalone Elixir parser.

/// UTF-8 byte order mark skipped at the start of an Elixir source file.
pub const ELIXIR_BOM: char = '\u{feff}';

/// Token flag bit: preceded by horizontal whitespace or comment on the same line.
pub const TOK_FLAG_PRECEDED_BY_SPACE: u8 = 1_u8 << 0_u8;
/// Token flag bit: preceded by at least one newline (`\n`).
pub const TOK_FLAG_PRECEDED_BY_NEWLINE: u8 = 1_u8 << 1_u8;
/// Token flag bit: immediately followed by whitespace, comment, or EOF.
pub const TOK_FLAG_FOLLOWED_BY_SPACE: u8 = 1_u8 << 2_u8;
/// Token flag bit: closing quote immediately followed by `:` + whitespace (quoted keyword).
pub const TOK_FLAG_KEYWORD_SUFFIX: u8 = 1_u8 << 3_u8;
/// Token flag bit: delimiter is a triple-quoted heredoc (`"""` or `'''`).
pub const TOK_FLAG_HEREDOC: u8 = 1_u8 << 4_u8;
/// Token flag bit: single-quoted delimiter (`'` or `'''`) vs double-quoted (`"` or `"""`).
pub const TOK_FLAG_SINGLE_QUOTE: u8 = 1_u8 << 5_u8;

/// Estimated source bytes per Elixir AST node for upfront draft arena reservation.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 8_usize;
/// Estimated source bytes per Elixir lexical token for upfront token buffer reservation.
pub(crate) const BYTES_PER_TOKEN_ESTIMATE: usize = 4_usize;
/// Minimum initial draft arena capacity for non-empty Elixir files.
pub(crate) const MIN_NODE_CAP: usize = 64_usize;
/// Minimum initial lexical token buffer capacity for non-empty Elixir files.
pub(crate) const MIN_TOKEN_CAP: usize = 32_usize;

/// Retained flat preorder node and operator-tag buffer capacity cap in [`crate::ElixirParserStorage`].
pub const NODES_RETAIN_CAP: usize = 2_048_usize;
/// Retained pre-lexed token and delimiter-pair buffer capacity cap in [`crate::ElixirParserStorage`].
pub const TOKENS_RETAIN_CAP: usize = 2_048_usize;
/// Retained draft node buffer capacity cap in [`crate::ElixirParserStorage`].
pub const DRAFT_RETAIN_CAP: usize = 512_usize;
/// Retained `#` comment span buffer capacity cap in [`crate::ElixirParserStorage`].
pub const COMMENTS_RETAIN_CAP: usize = 256_usize;
/// Retained explicit stack buffer capacity cap in [`crate::ElixirParserStorage`].
pub const FRAMES_RETAIN_CAP: usize = 256_usize;

/// Maximum total retained element capacity reported by `ElixirParserStorage::retained_capacity` after reset.
pub const MAX_RETAINED_CAPACITY: usize = NODES_RETAIN_CAP * 2_usize
    + TOKENS_RETAIN_CAP * 2_usize
    + DRAFT_RETAIN_CAP
    + COMMENTS_RETAIN_CAP
    + FRAMES_RETAIN_CAP * 6_usize;

/// Elixir keyword `do`.
pub(crate) const ELIXIR_KW_DO: &str = "do";
/// Elixir keyword `end`.
pub(crate) const ELIXIR_KW_END: &str = "end";
/// Elixir keyword `fn`.
pub(crate) const ELIXIR_KW_FN: &str = "fn";
/// Elixir keyword `after`.
pub(crate) const ELIXIR_KW_AFTER: &str = "after";
/// Elixir keyword `catch`.
pub(crate) const ELIXIR_KW_CATCH: &str = "catch";
/// Elixir keyword `else`.
pub(crate) const ELIXIR_KW_ELSE: &str = "else";
/// Elixir keyword `rescue`.
pub(crate) const ELIXIR_KW_RESCUE: &str = "rescue";
/// Elixir keyword `true`.
pub(crate) const ELIXIR_KW_TRUE: &str = "true";
/// Elixir keyword `false`.
pub(crate) const ELIXIR_KW_FALSE: &str = "false";
/// Elixir keyword `nil`.
pub(crate) const ELIXIR_KW_NIL: &str = "nil";
/// Elixir keyword `and`.
pub(crate) const ELIXIR_KW_AND: &str = "and";
/// Elixir keyword `or`.
pub(crate) const ELIXIR_KW_OR: &str = "or";
/// Elixir keyword `not`.
pub(crate) const ELIXIR_KW_NOT: &str = "not";
/// Elixir keyword `in`.
pub(crate) const ELIXIR_KW_IN: &str = "in";
/// Elixir keyword `when`.
pub(crate) const ELIXIR_KW_WHEN: &str = "when";
/// Elixir compound operator `not in`.
pub(crate) const ELIXIR_OP_NOT_IN: &str = "not in";

/// Empty operator spelling for `ElixirOperator::None`.
pub(crate) const ELIXIR_OP_NONE: &str = "";
/// Operator spelling `|>`.
pub(crate) const ELIXIR_OP_PIPE: &str = "|>";
/// Operator spelling `=`.
pub(crate) const ELIXIR_OP_MATCH: &str = "=";
/// Operator spelling `==`.
pub(crate) const ELIXIR_OP_EQ: &str = "==";
/// Operator spelling `!=`.
pub(crate) const ELIXIR_OP_NEQ: &str = "!=";
/// Operator spelling `===`.
pub(crate) const ELIXIR_OP_STRICT_EQ: &str = "===";
/// Operator spelling `!==`.
pub(crate) const ELIXIR_OP_STRICT_NEQ: &str = "!==";
/// Operator spelling `=~`.
pub(crate) const ELIXIR_OP_REGEX_MATCH: &str = "=~";
/// Operator spelling `<`.
pub(crate) const ELIXIR_OP_LT: &str = "<";
/// Operator spelling `>`.
pub(crate) const ELIXIR_OP_GT: &str = ">";
/// Operator spelling `<=`.
pub(crate) const ELIXIR_OP_LE: &str = "<=";
/// Operator spelling `>=`.
pub(crate) const ELIXIR_OP_GE: &str = ">=";
/// Operator spelling `&&`.
pub(crate) const ELIXIR_OP_AND: &str = "&&";
/// Operator spelling `||`.
pub(crate) const ELIXIR_OP_OR: &str = "||";
/// Operator spelling `&&&`.
pub(crate) const ELIXIR_OP_BIT_AND: &str = "&&&";
/// Operator spelling `|||`.
pub(crate) const ELIXIR_OP_BIT_OR: &str = "|||";
/// Operator spelling `^^^`.
pub(crate) const ELIXIR_OP_BIT_XOR: &str = "^^^";
/// Operator spelling `~~~`.
pub(crate) const ELIXIR_OP_BIT_NOT: &str = "~~~";
/// Operator spelling `!`.
pub(crate) const ELIXIR_OP_BANG: &str = "!";
/// Operator spelling `+`.
pub(crate) const ELIXIR_OP_PLUS: &str = "+";
/// Operator spelling `-`.
pub(crate) const ELIXIR_OP_MINUS: &str = "-";
/// Operator spelling `*`.
pub(crate) const ELIXIR_OP_STAR: &str = "*";
/// Operator spelling `/`.
pub(crate) const ELIXIR_OP_SLASH: &str = "/";
/// Operator spelling `**`.
pub(crate) const ELIXIR_OP_POWER: &str = "**";
/// Operator spelling `++`.
pub(crate) const ELIXIR_OP_PLUS_PLUS: &str = "++";
/// Operator spelling `--`.
pub(crate) const ELIXIR_OP_MINUS_MINUS: &str = "--";
/// Operator spelling `+++`.
pub(crate) const ELIXIR_OP_PLUS3: &str = "+++";
/// Operator spelling `---`.
pub(crate) const ELIXIR_OP_MINUS3: &str = "---";
/// Operator spelling `<>`.
pub(crate) const ELIXIR_OP_CONCAT: &str = "<>";
/// Operator spelling `..`.
pub(crate) const ELIXIR_OP_RANGE: &str = "..";
/// Operator spelling `//`.
pub(crate) const ELIXIR_OP_STEP: &str = "//";
/// Operator spelling `<-`.
pub(crate) const ELIXIR_OP_LEFT_ARROW: &str = "<-";
/// Operator spelling `->`.
pub(crate) const ELIXIR_OP_ARROW: &str = "->";
/// Operator spelling `=>`.
pub(crate) const ELIXIR_OP_FAT_ARROW: &str = "=>";
/// Operator spelling `\\`.
pub(crate) const ELIXIR_OP_DEFAULT: &str = "\\\\";
/// Operator spelling `::`.
pub(crate) const ELIXIR_OP_DOUBLE_COLON: &str = "::";
/// Operator spelling `|`.
pub(crate) const ELIXIR_OP_BAR: &str = "|";
/// Operator spelling `&`.
pub(crate) const ELIXIR_OP_AMP: &str = "&";
/// Operator spelling `@`.
pub(crate) const ELIXIR_OP_AT: &str = "@";
/// Operator spelling `^`.
pub(crate) const ELIXIR_OP_CARET: &str = "^";
/// Operator spelling `.`.
pub(crate) const ELIXIR_OP_DOT: &str = ".";
/// Operator spelling `<<<`.
pub(crate) const ELIXIR_OP_ARROW_L3: &str = "<<<";
/// Operator spelling `>>>`.
pub(crate) const ELIXIR_OP_ARROW_R3: &str = ">>>";
/// Operator spelling `<<~`.
pub(crate) const ELIXIR_OP_ARROW_L_TILDE: &str = "<<~";
/// Operator spelling `~>>`.
pub(crate) const ELIXIR_OP_ARROW_R_TILDE: &str = "~>>";
/// Operator spelling `<~`.
pub(crate) const ELIXIR_OP_LT_TILDE: &str = "<~";
/// Operator spelling `~>`.
pub(crate) const ELIXIR_OP_TILDE_GT: &str = "~>";
/// Operator spelling `<~>`.
pub(crate) const ELIXIR_OP_LT_TILDE_GT: &str = "<~>";
/// Operator spelling `<|>`.
pub(crate) const ELIXIR_OP_CHOICE: &str = "<|>";

/// Quoted delimiter `"` spelling.
pub(crate) const ELIXIR_DELIM_DQUOTE: &str = "\"";
/// Quoted delimiter `"""` spelling.
pub(crate) const ELIXIR_DELIM_DHEREDOC: &str = "\"\"\"";
/// Quoted delimiter `'` spelling.
pub(crate) const ELIXIR_DELIM_SQUOTE: &str = "'";
/// Quoted delimiter `'''` spelling.
pub(crate) const ELIXIR_DELIM_SHEREDOC: &str = "'''";
/// Delimiter `(`.
pub(crate) const ELIXIR_DELIM_LPAREN: &str = "(";
/// Delimiter `)`.
pub(crate) const ELIXIR_DELIM_RPAREN: &str = ")";
/// Delimiter `[`.
pub(crate) const ELIXIR_DELIM_LBRACKET: &str = "[";
/// Delimiter `]`.
pub(crate) const ELIXIR_DELIM_RBRACKET: &str = "]";
/// Delimiter `{`.
pub(crate) const ELIXIR_DELIM_LBRACE: &str = "{";
/// Delimiter `}`.
pub(crate) const ELIXIR_DELIM_RBRACE: &str = "}";

/// 3-byte operator pattern `===`.
pub(crate) const ELIXIR_B3_STRICT_EQ: &[u8; 3] = b"===";
/// 3-byte operator pattern `!==`.
pub(crate) const ELIXIR_B3_STRICT_NEQ: &[u8; 3] = b"!==";
/// 3-byte operator pattern `&&&`.
pub(crate) const ELIXIR_B3_BIT_AND: &[u8; 3] = b"&&&";
/// 3-byte operator pattern `|||`.
pub(crate) const ELIXIR_B3_BIT_OR: &[u8; 3] = b"|||";
/// 3-byte operator pattern `^^^`.
pub(crate) const ELIXIR_B3_BIT_XOR: &[u8; 3] = b"^^^";
/// 3-byte operator pattern `+++`.
pub(crate) const ELIXIR_B3_PLUS3: &[u8; 3] = b"+++";
/// 3-byte operator pattern `---`.
pub(crate) const ELIXIR_B3_MINUS3: &[u8; 3] = b"---";
/// 3-byte operator pattern `<<<`.
pub(crate) const ELIXIR_B3_ARROW_L3: &[u8; 3] = b"<<<";
/// 3-byte operator pattern `<<~`.
pub(crate) const ELIXIR_B3_ARROW_L_TILDE: &[u8; 3] = b"<<~";
/// 3-byte operator pattern `<~>`.
pub(crate) const ELIXIR_B3_LT_TILDE_GT: &[u8; 3] = b"<~>";
/// 3-byte operator pattern `<|>`.
pub(crate) const ELIXIR_B3_CHOICE: &[u8; 3] = b"<|>";
/// 3-byte operator pattern `>>>`.
pub(crate) const ELIXIR_B3_ARROW_R3: &[u8; 3] = b">>>";
/// 3-byte operator pattern `...`.
pub(crate) const ELIXIR_B3_ELLIPSIS: &[u8; 3] = b"...";

/// 2-byte operator pattern `|>`.
pub(crate) const ELIXIR_B2_PIPE: &[u8; 2] = b"|>";
/// 2-byte operator pattern `==`.
pub(crate) const ELIXIR_B2_EQ: &[u8; 2] = b"==";
/// 2-byte operator pattern `!=`.
pub(crate) const ELIXIR_B2_NEQ: &[u8; 2] = b"!=";
/// 2-byte operator pattern `=~`.
pub(crate) const ELIXIR_B2_REGEX_MATCH: &[u8; 2] = b"=~";
/// 2-byte operator pattern `=>`.
pub(crate) const ELIXIR_B2_FAT_ARROW: &[u8; 2] = b"=>";
/// 2-byte operator pattern `<=`.
pub(crate) const ELIXIR_B2_LE: &[u8; 2] = b"<=";
/// 2-byte operator pattern `>=`.
pub(crate) const ELIXIR_B2_GE: &[u8; 2] = b">=";
/// 2-byte operator pattern `&&`.
pub(crate) const ELIXIR_B2_AND: &[u8; 2] = b"&&";
/// 2-byte operator pattern `||`.
pub(crate) const ELIXIR_B2_OR: &[u8; 2] = b"||";
/// 2-byte operator pattern `**`.
pub(crate) const ELIXIR_B2_POWER: &[u8; 2] = b"**";
/// 2-byte operator pattern `++`.
pub(crate) const ELIXIR_B2_PLUS_PLUS: &[u8; 2] = b"++";
/// 2-byte operator pattern `--`.
pub(crate) const ELIXIR_B2_MINUS_MINUS: &[u8; 2] = b"--";
/// 2-byte operator pattern `<>`.
pub(crate) const ELIXIR_B2_CONCAT: &[u8; 2] = b"<>";
/// 2-byte operator pattern `<-`.
pub(crate) const ELIXIR_B2_LEFT_ARROW: &[u8; 2] = b"<-";
/// 2-byte operator pattern `<~`.
pub(crate) const ELIXIR_B2_LT_TILDE: &[u8; 2] = b"<~";
/// 2-byte operator pattern `<<`.
pub(crate) const ELIXIR_B2_LBITSTRING: &[u8; 2] = b"<<";
/// 2-byte operator pattern `>>`.
pub(crate) const ELIXIR_B2_RBITSTRING: &[u8; 2] = b">>";
/// 2-byte operator pattern `->`.
pub(crate) const ELIXIR_B2_ARROW: &[u8; 2] = b"->";
/// 2-byte operator pattern `..`.
pub(crate) const ELIXIR_B2_RANGE: &[u8; 2] = b"..";
/// 2-byte operator pattern `//`.
pub(crate) const ELIXIR_B2_STEP: &[u8; 2] = b"//";
/// 2-byte operator pattern `\\`.
pub(crate) const ELIXIR_B2_DEFAULT: &[u8; 2] = b"\\\\";

/// Diagnostic message: missing statement separator.
pub(crate) const ELIXIR_ERR_SEP: &str = "expected newline or `;` between Elixir expressions";
/// Diagnostic message: missing stab clause inside `fn`.
pub(crate) const ELIXIR_ERR_FN_STAB: &str = "expected `->` stab clause inside `fn`";
/// Diagnostic message: unterminated `do` block.
pub(crate) const ELIXIR_ERR_DO_BLOCK: &str = "unterminated `do` block";
/// Diagnostic message: unterminated clause block.
pub(crate) const ELIXIR_ERR_CLAUSE_BLOCK: &str = "unterminated clause block";
/// Diagnostic message: unterminated `fn` expression.
pub(crate) const ELIXIR_ERR_FN_EXPR: &str = "unterminated `fn` expression";
/// Diagnostic message: unterminated parenthesized block.
pub(crate) const ELIXIR_ERR_PAREN_BLOCK: &str = "unterminated parenthesized block";
/// Diagnostic message: unterminated interpolation block.
pub(crate) const ELIXIR_ERR_INTERP_BLOCK: &str = "unterminated interpolation block";
/// Diagnostic message: missing `->` in stab clause.
pub(crate) const ELIXIR_ERR_STAB_ARROW: &str = "expected `->` in stab clause";
/// Diagnostic message: expected Elixir expression.
pub(crate) const ELIXIR_ERR_EXPR: &str = "expected Elixir expression";
/// Diagnostic message: expected sigil name after `~`.
pub(crate) const ELIXIR_ERR_SIGIL_NAME: &str = "expected sigil name after `~`";
/// Diagnostic message: expected sigil opening delimiter.
pub(crate) const ELIXIR_ERR_SIGIL_OPEN: &str = "expected sigil opening delimiter";
/// Diagnostic message: expected `{` after struct module.
pub(crate) const ELIXIR_ERR_STRUCT_LBRACE: &str = "expected `{` after struct module";
/// Diagnostic message: expected `}` to close map.
pub(crate) const ELIXIR_ERR_MAP_RBRACE: &str = "expected `}` to close map";
/// Diagnostic message: unterminated quoted literal.
pub(crate) const ELIXIR_ERR_QUOTED_LIT: &str = "unterminated Elixir quoted literal";
/// Diagnostic message: unterminated heredoc literal.
pub(crate) const ELIXIR_ERR_HEREDOC_LIT: &str = "unterminated Elixir heredoc literal";
/// Diagnostic message: positional expression after keyword list.
pub(crate) const ELIXIR_ERR_POS_AFTER_KW: &str =
    "unexpected positional expression after keyword list";
/// Diagnostic message: expected `]` to close list.
pub(crate) const ELIXIR_ERR_LIST_RBRACKET: &str = "expected `]` to close list";
/// Diagnostic message: expected `}` to close tuple.
pub(crate) const ELIXIR_ERR_TUPLE_RBRACE: &str = "expected `}` to close tuple";
/// Diagnostic message: expected `>>` to close bitstring.
pub(crate) const ELIXIR_ERR_BITSTRING_CLOSE: &str = "expected `>>` to close bitstring";
/// Diagnostic message: expected `)` to close argument list.
pub(crate) const ELIXIR_ERR_ARGS_RPAREN: &str = "expected `)` to close argument list";
/// Diagnostic message: unterminated string interpolation.
pub(crate) const ELIXIR_ERR_INTERP: &str = "unterminated Elixir string interpolation";
/// Diagnostic message: unterminated character literal.
pub(crate) const ELIXIR_ERR_CHAR_LIT: &str = "unterminated Elixir character literal";
/// Diagnostic message: unexpected non-UTF-8 byte.
pub(crate) const ELIXIR_ERR_NON_UTF8: &str = "unexpected non-UTF-8 byte in Elixir source";
/// Diagnostic message: unexpected Unicode identifier start.
pub(crate) const ELIXIR_ERR_UNICODE_IDENT_START: &str =
    "unexpected Unicode identifier start in Elixir";
/// Diagnostic message: unexpected Unicode character.
pub(crate) const ELIXIR_ERR_UNICODE_CHAR: &str = "unexpected Unicode character in Elixir";
/// Diagnostic message: invalid underscore in numeric literal.
pub(crate) const ELIXIR_ERR_NUM_UNDERSCORE: &str = "invalid underscore in Elixir numeric literal";
/// Diagnostic message: invalid exponent in float literal.
pub(crate) const ELIXIR_ERR_FLOAT_EXP: &str = "invalid exponent in Elixir float literal";
/// Diagnostic message: invalid radix integer literal.
pub(crate) const ELIXIR_ERR_RADIX_INT: &str = "invalid Elixir radix integer literal";
/// Diagnostic message: invalid underscore in radix integer literal.
pub(crate) const ELIXIR_ERR_RADIX_UNDERSCORE: &str =
    "invalid underscore in Elixir radix integer literal";
/// Diagnostic message: invalid identifier slice.
pub(crate) const ELIXIR_ERR_IDENT_SLICE: &str = "invalid Elixir identifier slice";
/// Diagnostic message: unexpected `~` token.
pub(crate) const ELIXIR_ERR_TILDE: &str = "unexpected `~` token";
/// Diagnostic message: unexpected end of input.
pub(crate) const ELIXIR_ERR_EOF: &str = "unexpected end of Elixir input";
/// Diagnostic message: unexpected character.
pub(crate) const ELIXIR_ERR_CHAR: &str = "unexpected character in Elixir source";
/// Diagnostic message: unterminated escape sequence.
pub(crate) const ELIXIR_ERR_ESCAPE_EOF: &str = "unterminated Elixir escape sequence";
/// Diagnostic message: invalid hex escape sequence.
pub(crate) const ELIXIR_ERR_HEX_ESCAPE: &str = "invalid Elixir hex escape sequence";
/// Diagnostic message: invalid Unicode escape sequence.
pub(crate) const ELIXIR_ERR_UNICODE_ESCAPE: &str = "invalid Elixir Unicode escape sequence";
/// Diagnostic message: unterminated sigil.
pub(crate) const ELIXIR_ERR_SIGIL_EOF: &str = "unterminated Elixir sigil";
/// Diagnostic message: invalid sigil delimiter.
pub(crate) const ELIXIR_ERR_SIGIL_DELIM: &str = "invalid Elixir sigil delimiter";
/// Diagnostic message: unexpected trailing token.
pub(crate) const ELIXIR_ERR_TRAILING: &str = "unexpected trailing Elixir token";
/// Diagnostic message: expected `]` to close access subscript.
pub(crate) const ELIXIR_ERR_ACCESS_RBRACKET: &str = "expected `]` to close access subscript";
/// Diagnostic message: standalone range step operator.
pub(crate) const ELIXIR_ERR_RANGE_STEP: &str =
    "the range step operator `//` must immediately follow a range `..`";
/// Diagnostic message: expected member name or call after `.`.
pub(crate) const ELIXIR_ERR_DOT_MEMBER: &str = "expected member name or call after `.`";
