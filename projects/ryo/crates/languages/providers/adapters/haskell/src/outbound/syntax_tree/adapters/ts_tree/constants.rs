//! Constants for the pure-Rust flat-preorder Haskell syntax-tree adapter.

/// Provider identity digest for Haskell 98.
pub(super) const PROVIDER_IDENTITY_HASKELL98: &str = "haskell:flat_rust:edition=Haskell98";
/// Provider identity digest for Haskell 2010.
pub(super) const PROVIDER_IDENTITY_HASKELL2010: &str = "haskell:flat_rust:edition=Haskell2010";
/// Provider identity digest for GHC 2021.
pub(super) const PROVIDER_IDENTITY_GHC2021: &str = "haskell:flat_rust:edition=Ghc2021";
/// Provider identity digest for GHC 2024.
pub(super) const PROVIDER_IDENTITY_GHC2024: &str = "haskell:flat_rust:edition=Ghc2024";

/// Binding category label for functions.
pub(super) const CATEGORY_FUNCTION: &str = "function";
/// Binding category label for variables.
pub(super) const CATEGORY_VARIABLE: &str = "variable";
/// Binding category label for parameters.
pub(super) const CATEGORY_PARAMETER: &str = "parameter";
/// Binding category label for generators.
pub(super) const CATEGORY_GENERATOR: &str = "generator";

/// Debug struct label for `TsTreeStorage`.
pub(super) const DEBUG_STORAGE_STRUCT: &str = "TsTreeStorage";
/// Debug field label for retained parser capacity.
pub(super) const DEBUG_PARSER_RETAINED: &str = "parser_retained";
/// Debug field label for comments buffer capacity.
pub(super) const DEBUG_COMMENTS_CAP: &str = "comments_cap";
/// Debug field label for diagnostics buffer capacity.
pub(super) const DEBUG_DIAGNOSTICS_CAP: &str = "diagnostics_cap";

/// Opening delimiter of a Haskell pragma.
pub(super) const PRAGMA_OPEN: &str = "{-#";
/// Closing delimiter of a Haskell pragma.
pub(super) const PRAGMA_CLOSE: &str = "#-}";
/// Language extension disabling implicit `Prelude` imports.
pub(super) const NO_IMPLICIT_PRELUDE: &str = "NoImplicitPrelude";
/// Fixity keyword `infixl`.
pub(super) const KW_INFIXL: &str = "infixl";
/// Fixity keyword `infixr`.
pub(super) const KW_INFIXR: &str = "infixr";
/// Fixity keyword `infix`.
pub(super) const KW_INFIX: &str = "infix";
/// Line comment prefix `--`.
pub(super) const LINE_COMMENT_PREFIX: &str = "--";
/// Block comment opening delimiter `{-`.
pub(super) const BLOCK_COMMENT_OPEN: &str = "{-";
/// Block comment closing delimiter `-}`.
pub(super) const BLOCK_COMMENT_CLOSE: &str = "-}";
/// Compound node prefix in canonical `ExpressionKey` serialization.
pub(super) const NODE_KEY_PREFIX: &str = "N(";
/// Empty string constant.
pub(super) const EMPTY_TEXT: &str = "";

/// Prefix for hexadecimal integer literals (`0x`).
pub(super) const HEX_LOWER: &str = "0x";
/// Prefix for uppercase hexadecimal integer literals (`0X`).
pub(super) const HEX_UPPER: &str = "0X";
/// Prefix for octal integer literals (`0o`).
pub(super) const OCT_LOWER: &str = "0o";
/// Prefix for uppercase octal integer literals (`0O`).
pub(super) const OCT_UPPER: &str = "0O";
/// Prefix for binary integer literals (`0b`).
pub(super) const BIN_LOWER: &str = "0b";
/// Prefix for uppercase binary integer literals (`0B`).
pub(super) const BIN_UPPER: &str = "0B";

/// Retained raw comments buffer capacity cap in worker-local `TsTreeStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained syntax-error diagnostic buffer capacity cap in worker-local `TsTreeStorage`.
pub(super) const DIAGNOSTICS_RETAIN_CAP: usize = 64_usize;

/// Standard Haskell 2010 `Prelude` module name.
pub(super) const PRELUDE_MODULE: &str = "Prelude";

/// Core Haskell 2010 / GHC `Prelude` value and operator bindings implicitly in scope
/// unless hidden by `NoImplicitPrelude` or an explicit `import Prelude`.
pub(super) const PRELUDE_EXPORTS: &[&str] = &[
    "&&",
    "||",
    "not",
    "otherwise",
    "id",
    "const",
    ".",
    "flip",
    "$",
    "$!",
    "until",
    "asTypeOf",
    "error",
    "undefined",
    "seq",
    "fst",
    "snd",
    "curry",
    "uncurry",
    "maybe",
    "either",
    "==",
    "/=",
    "<",
    "<=",
    ">",
    ">=",
    "max",
    "min",
    "compare",
    "+",
    "-",
    "*",
    "negate",
    "abs",
    "signum",
    "fromInteger",
    "/",
    "recip",
    "fromRational",
    "quot",
    "rem",
    "div",
    "mod",
    "quotRem",
    "divMod",
    "toInteger",
    "even",
    "odd",
    "gcd",
    "lcm",
    "^",
    "^^",
    "**",
    "fromIntegral",
    "realToFrac",
    "succ",
    "pred",
    "toEnum",
    "fromEnum",
    "enumFrom",
    "enumFromThen",
    "enumFromTo",
    "enumFromThenTo",
    "minBound",
    "maxBound",
    "fmap",
    "<$",
    "<$>",
    "pure",
    "<*>",
    "*>",
    "<*",
    ">>=",
    ">>",
    "return",
    "fail",
    "=<<",
    "sequence",
    "sequence_",
    "mapM",
    "mapM_",
    "foldMap",
    "foldr",
    "foldl",
    "foldl'",
    "foldr1",
    "foldl1",
    "elem",
    "notElem",
    "maximum",
    "minimum",
    "sum",
    "product",
    "null",
    "length",
    "traverse",
    "sequenceA",
    "map",
    "++",
    "filter",
    "head",
    "last",
    "tail",
    "init",
    "reverse",
    "and",
    "or",
    "any",
    "all",
    "concat",
    "concatMap",
    "scanl",
    "scanl1",
    "scanr",
    "scanr1",
    "iterate",
    "repeat",
    "replicate",
    "cycle",
    "take",
    "drop",
    "splitAt",
    "takeWhile",
    "dropWhile",
    "span",
    "break",
    "lookup",
    "zip",
    "zip3",
    "zipWith",
    "zipWith3",
    "unzip",
    "unzip3",
    "lines",
    "words",
    "unlines",
    "unwords",
    "show",
    "shows",
    "showsPrec",
    "showList",
    "showString",
    "showChar",
    "showParen",
    "read",
    "reads",
    "readsPrec",
    "readList",
    "readParen",
    "lex",
    "putChar",
    "putStr",
    "putStrLn",
    "print",
    "getChar",
    "getLine",
    "getContents",
    "interact",
    "readFile",
    "writeFile",
    "appendFile",
    "readIO",
    "readLn",
    "ioError",
    "userError",
    "!!",
    "<>",
    "mempty",
    "mappend",
    "mconcat",
    "True",
    "False",
    "Nothing",
    "Just",
    "Left",
    "Right",
    "LT",
    "EQ",
    "GT",
];
