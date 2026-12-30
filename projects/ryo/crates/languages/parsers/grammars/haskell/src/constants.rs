//! Capacity caps, token flag masks, and lexical/keyword constants for the standalone Haskell parser.

/// UTF-8 BOM byte sequence (`\u{feff}`).
pub const HASKELL_BOM: [u8; 3] = [0xef_u8, 0xbb_u8, 0xbf_u8];

/// Token flag bit: token begins a new source line (first non-trivia token on its line).
pub const TOK_LINE_START: u8 = 1_u8 << 0_u32;

/// Token flag bit: zero whitespace or comments separated this token from the previous token.
pub const TOK_NO_SPACE_BEFORE: u8 = 1_u8 << 1_u32;

/// Token flag bit: string or character literal contains at least one backslash escape.
pub const TOK_HAS_ESCAPE: u8 = 1_u8 << 2_u32;

/// Retained flat preorder node capacity cap in worker-local [`crate::HaskellParserStorage`].
pub const NODES_RETAIN_CAP: usize = 2_048_usize;

/// Retained token buffer capacity cap in worker-local [`crate::HaskellParserStorage`].
pub const TOKENS_RETAIN_CAP: usize = 2_048_usize;

/// Retained comment/haddock/pragma/CPP span buffer capacity cap in worker storage.
pub const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained draft AST capacity cap in worker-local [`crate::HaskellParserStorage`].
pub const DRAFT_RETAIN_CAP: usize = 512_usize;

/// Retained parser continuation-frame and flattener-stack capacity cap in worker storage.
pub const FRAMES_RETAIN_CAP: usize = 256_usize;

/// Retained parser layout-stack capacity cap in worker storage.
pub const LAYOUT_RETAIN_CAP: usize = 64_usize;

/// Initial capacity reserved for the explicit iterative parser continuation stack.
pub(crate) const PARSE_STACK_INIT_CAP: usize = 64_usize;

/// Initial minimum flat node buffer capacity allocated for fresh storage.
pub(crate) const MIN_NODE_CAP: usize = 64_usize;

/// Maximum total element capacity retained across all buffers after `reset_storage()`.
pub const MAX_RETAINED_CAPACITY: usize = NODES_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + TOKENS_RETAIN_CAP
    + COMMENTS_RETAIN_CAP
    + TOKENS_RETAIN_CAP
    + DRAFT_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + LAYOUT_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + FRAMES_RETAIN_CAP;

/// Syntax diagnostic message for Haskell lexer and parser errors.
pub(crate) const HS_ERR_SYNTAX: &str = "invalid Haskell syntax";

/// Shebang byte prefix `#!`.
pub(crate) const HS_B_SHEBANG: &[u8] = b"#!";
/// Multiline string triple-quote byte delimiter `"""`.
pub(crate) const HS_B_TRIPLE_QUOTE: &[u8] = b"\"\"\"";
/// Line comment byte prefix `--`.
pub(crate) const HS_B_LINE_COMMENT: &[u8] = b"--";
/// Block comment open byte delimiter `{-`.
pub(crate) const HS_B_BLOCK_OPEN: &[u8] = b"{-";
/// Block comment close byte delimiter `-}`.
pub(crate) const HS_B_BLOCK_CLOSE: &[u8] = b"-}";
/// Typed TH quote open byte delimiter `[||`.
pub(crate) const HS_B_TH_TYPED_OPEN: &[u8] = b"[||";
/// Typed TH quote close byte delimiter `||]`.
pub(crate) const HS_B_TH_TYPED_CLOSE: &[u8] = b"||]";
/// Untyped TH quote open byte delimiter `[|`.
pub(crate) const HS_B_TH_OPEN: &[u8] = b"[|";
/// Untyped TH / quasiquote close byte delimiter `|]`.
pub(crate) const HS_B_QUOTE_CLOSE: &[u8] = b"|]";
/// Double pipe byte sequence `||` after `[`.
pub(crate) const HS_B_DOUBLE_PIPE: &[u8] = b"||";

/// Pragma opening delimiter `{-#`.
pub(crate) const HS_PRAGMA_OPEN: &str = "{-#";
/// Pragma closing delimiter `#-}`.
pub(crate) const HS_PRAGMA_CLOSE: &str = "#-}";
/// Pragma header `LANGUAGE`.
pub(crate) const HS_PRAGMA_LANGUAGE: &str = "LANGUAGE";
/// Pragma header `OPTIONS_GHC`.
pub(crate) const HS_PRAGMA_OPTIONS_GHC: &str = "OPTIONS_GHC";
/// Pragma header `OPTIONS`.
pub(crate) const HS_PRAGMA_OPTIONS: &str = "OPTIONS";
/// Language extension `QuasiQuotes`.
pub(crate) const HS_EXT_QQ: &str = "QuasiQuotes";
/// Language extension `NoQuasiQuotes`.
pub(crate) const HS_EXT_NO_QQ: &str = "NoQuasiQuotes";
/// Language extension `TemplateHaskell`.
pub(crate) const HS_EXT_TH: &str = "TemplateHaskell";
/// Language extension `TemplateHaskellQuotes`.
pub(crate) const HS_EXT_TH_QUOTES: &str = "TemplateHaskellQuotes";
/// Language extension `NoTemplateHaskell`.
pub(crate) const HS_EXT_NO_TH: &str = "NoTemplateHaskell";
/// Language extension `NoTemplateHaskellQuotes`.
pub(crate) const HS_EXT_NO_TH_QUOTES: &str = "NoTemplateHaskellQuotes";
/// GHC flag `-XQuasiQuotes`.
pub(crate) const HS_FLAG_QQ: &str = "-XQuasiQuotes";
/// GHC flag `-XNoQuasiQuotes`.
pub(crate) const HS_FLAG_NO_QQ: &str = "-XNoQuasiQuotes";
/// GHC flag `-XTemplateHaskell`.
pub(crate) const HS_FLAG_TH: &str = "-XTemplateHaskell";
/// GHC flag `-XTemplateHaskellQuotes`.
pub(crate) const HS_FLAG_TH_QUOTES: &str = "-XTemplateHaskellQuotes";
/// GHC flag `-XNoTemplateHaskell`.
pub(crate) const HS_FLAG_NO_TH: &str = "-XNoTemplateHaskell";
/// GHC flag `-XNoTemplateHaskellQuotes`.
pub(crate) const HS_FLAG_NO_TH_QUOTES: &str = "-XNoTemplateHaskellQuotes";

/// Haskell reserved keyword `case`.
pub(crate) const HS_KW_CASE: &str = "case";
/// Haskell reserved keyword `class`.
pub(crate) const HS_KW_CLASS: &str = "class";
/// Haskell reserved keyword `data`.
pub(crate) const HS_KW_DATA: &str = "data";
/// Haskell reserved keyword `default`.
pub(crate) const HS_KW_DEFAULT: &str = "default";
/// Haskell reserved keyword `deriving`.
pub(crate) const HS_KW_DERIVING: &str = "deriving";
/// Haskell reserved keyword `do`.
pub(crate) const HS_KW_DO: &str = "do";
/// Haskell reserved keyword `else`.
pub(crate) const HS_KW_ELSE: &str = "else";
/// Haskell reserved keyword `foreign`.
pub(crate) const HS_KW_FOREIGN: &str = "foreign";
/// Haskell reserved keyword `if`.
pub(crate) const HS_KW_IF: &str = "if";
/// Haskell reserved keyword `import`.
pub(crate) const HS_KW_IMPORT: &str = "import";
/// Haskell reserved keyword `in`.
pub(crate) const HS_KW_IN: &str = "in";
/// Haskell reserved keyword `infix`.
pub(crate) const HS_KW_INFIX: &str = "infix";
/// Haskell reserved keyword `infixl`.
pub(crate) const HS_KW_INFIXL: &str = "infixl";
/// Haskell reserved keyword `infixr`.
pub(crate) const HS_KW_INFIXR: &str = "infixr";
/// Haskell reserved keyword `instance`.
pub(crate) const HS_KW_INSTANCE: &str = "instance";
/// Haskell reserved keyword `let`.
pub(crate) const HS_KW_LET: &str = "let";
/// Haskell reserved keyword `mdo`.
pub(crate) const HS_KW_MDO: &str = "mdo";
/// Haskell reserved keyword `module`.
pub(crate) const HS_KW_MODULE: &str = "module";
/// Haskell reserved keyword `newtype`.
pub(crate) const HS_KW_NEWTYPE: &str = "newtype";
/// Haskell reserved keyword `of`.
pub(crate) const HS_KW_OF: &str = "of";
/// Haskell reserved keyword `then`.
pub(crate) const HS_KW_THEN: &str = "then";
/// Haskell reserved keyword `type`.
pub(crate) const HS_KW_TYPE: &str = "type";
/// Haskell reserved keyword `where`.
pub(crate) const HS_KW_WHERE: &str = "where";
/// Haskell wildcard `_`.
pub(crate) const HS_KW_UNDERSCORE: &str = "_";

/// Contextual keyword `as`.
pub(crate) const HS_CTX_AS: &str = "as";
/// Contextual keyword `anyclass`.
pub(crate) const HS_CTX_ANYCLASS: &str = "anyclass";
/// Contextual keyword `by`.
pub(crate) const HS_CTX_BY: &str = "by";
/// Contextual keyword `cases`.
pub(crate) const HS_CTX_CASES: &str = "cases";
/// Contextual keyword `export`.
pub(crate) const HS_CTX_EXPORT: &str = "export";
/// Contextual keyword `family`.
pub(crate) const HS_CTX_FAMILY: &str = "family";
/// Contextual keyword `forall`.
pub(crate) const HS_CTX_FORALL: &str = "forall";
/// Contextual keyword `group`.
pub(crate) const HS_CTX_GROUP: &str = "group";
/// Contextual keyword `hiding`.
pub(crate) const HS_CTX_HIDING: &str = "hiding";
/// Contextual keyword `interruptible`.
pub(crate) const HS_CTX_INTERRUPTIBLE: &str = "interruptible";
/// Contextual keyword `nominal`.
pub(crate) const HS_CTX_NOMINAL: &str = "nominal";
/// Contextual keyword `pattern`.
pub(crate) const HS_CTX_PATTERN: &str = "pattern";
/// Contextual keyword `phantom`.
pub(crate) const HS_CTX_PHANTOM: &str = "phantom";
/// Contextual keyword `qualified`.
pub(crate) const HS_CTX_QUALIFIED: &str = "qualified";
/// Contextual keyword `rec`.
pub(crate) const HS_CTX_REC: &str = "rec";
/// Contextual keyword `representational`.
pub(crate) const HS_CTX_REPRESENTATIONAL: &str = "representational";
/// Contextual keyword `role`.
pub(crate) const HS_CTX_ROLE: &str = "role";
/// Contextual keyword `safe`.
pub(crate) const HS_CTX_SAFE: &str = "safe";
/// Contextual keyword `stock`.
pub(crate) const HS_CTX_STOCK: &str = "stock";
/// Contextual keyword `unsafe`.
pub(crate) const HS_CTX_UNSAFE: &str = "unsafe";
/// Contextual keyword `using`.
pub(crate) const HS_CTX_USING: &str = "using";
/// Contextual keyword `via`.
pub(crate) const HS_CTX_VIA: &str = "via";

/// CPP directive keyword `ifdef`.
pub(crate) const HS_CPP_IFDEF: &str = "ifdef";
/// CPP directive keyword `ifndef`.
pub(crate) const HS_CPP_IFNDEF: &str = "ifndef";
/// CPP directive keyword `elif`.
pub(crate) const HS_CPP_ELIF: &str = "elif";
/// CPP directive keyword `endif`.
pub(crate) const HS_CPP_ENDIF: &str = "endif";
/// CPP directive keyword `define`.
pub(crate) const HS_CPP_DEFINE: &str = "define";
/// CPP directive keyword `undef`.
pub(crate) const HS_CPP_UNDEF: &str = "undef";
/// CPP directive keyword `include`.
pub(crate) const HS_CPP_INCLUDE: &str = "include";
/// CPP directive keyword `line`.
pub(crate) const HS_CPP_LINE: &str = "line";
/// CPP directive keyword `error`.
pub(crate) const HS_CPP_ERROR: &str = "error";
/// CPP directive keyword `warning`.
pub(crate) const HS_CPP_WARNING: &str = "warning";
/// CPP directive keyword `pragma`.
pub(crate) const HS_CPP_PRAGMA: &str = "pragma";

/// Template Haskell expression quote tag `e`.
pub(crate) const HS_TH_TAG_E: &str = "e";
/// Template Haskell pattern quote tag `p`.
pub(crate) const HS_TH_TAG_P: &str = "p";
/// Template Haskell type quote tag `t`.
pub(crate) const HS_TH_TAG_T: &str = "t";
/// Template Haskell declaration quote tag `d`.
pub(crate) const HS_TH_TAG_D: &str = "d";

/// Reserved operator `=`.
pub(crate) const HS_SYM_EQ: &str = "=";
/// Reserved operator `->`.
pub(crate) const HS_SYM_ARROW: &str = "->";
/// Unicode reserved operator `→`.
pub(crate) const HS_SYM_ARROW_UNI: &str = "→";
/// Reserved operator `<-`.
pub(crate) const HS_SYM_LARROW: &str = "<-";
/// Unicode reserved operator `←`.
pub(crate) const HS_SYM_LARROW_UNI: &str = "←";
/// Reserved operator `=>`.
pub(crate) const HS_SYM_FAT_ARROW: &str = "=>";
/// Unicode reserved operator `⇒`.
pub(crate) const HS_SYM_FAT_ARROW_UNI: &str = "⇒";
/// Reserved operator `::`.
pub(crate) const HS_SYM_DCOLON: &str = "::";
/// Unicode reserved operator `∷`.
pub(crate) const HS_SYM_DCOLON_UNI: &str = "∷";
/// Reserved operator `|`.
pub(crate) const HS_SYM_PIPE: &str = "|";
/// Reserved operator `\`.
pub(crate) const HS_SYM_BSLASH: &str = "\\";
/// Unicode reserved operator `λ`.
pub(crate) const HS_SYM_LAMBDA_UNI: &str = "λ";
/// Reserved operator `@`.
pub(crate) const HS_SYM_AT: &str = "@";
/// Reserved operator `~`.
pub(crate) const HS_SYM_TILDE: &str = "~";
/// Reserved operator `!`.
pub(crate) const HS_SYM_BANG: &str = "!";
/// Reserved operator `.`.
pub(crate) const HS_SYM_DOT: &str = ".";
/// Reserved operator `..`.
pub(crate) const HS_SYM_DOTDOT: &str = "..";
/// Reserved operator `-`.
pub(crate) const HS_SYM_MINUS: &str = "-";
/// Reserved operator `$`.
pub(crate) const HS_SYM_DOLLAR: &str = "$";
/// Reserved operator `$$`.
pub(crate) const HS_SYM_DDOLLAR: &str = "$$";
/// Unicode quantifier `∀`.
pub(crate) const HS_SYM_FORALL_UNI: &str = "∀";
/// Unicode kind star `★`.
pub(crate) const HS_SYM_STAR_UNI: &str = "★";
/// Linear arrow multiplicity prefix `%`.
pub(crate) const HS_SYM_PERCENT: &str = "%";
/// Kind star `*`.
pub(crate) const HS_SYM_STAR: &str = "*";
