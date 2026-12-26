//! Constants for the `tree-sitter-haskell` syntax-tree adapter.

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

/// Standard Haskell 2010 `Prelude` module name.
pub(super) const PRELUDE_MODULE: &str = "Prelude";

/// Core Haskell 2010 / GHC `Prelude` value and operator bindings implicitly in scope
/// unless hidden by `NoImplicitPrelude` or an explicit `import Prelude`.
pub(super) const PRELUDE_EXPORTS: &[&str] = &[
    "&&", "||", "not", "otherwise", "id", "const", ".", "flip", "$", "$!", "until", "asTypeOf",
    "error", "undefined", "seq", "fst", "snd", "curry", "uncurry", "maybe", "either", "==", "/=",
    "<", "<=", ">", ">=", "max", "min", "compare", "+", "-", "*", "negate", "abs", "signum",
    "fromInteger", "/", "recip", "fromRational", "quot", "rem", "div", "mod", "quotRem",
    "divMod", "toInteger", "even", "odd", "gcd", "lcm", "^", "^^", "**", "fromIntegral",
    "realToFrac", "succ", "pred", "toEnum", "fromEnum", "enumFrom", "enumFromThen", "enumFromTo",
    "enumFromThenTo", "minBound", "maxBound", "fmap", "<$", "<$>", "pure", "<*>", "*>", "<*",
    ">>=", ">>", "return", "fail", "=<<", "sequence", "sequence_", "mapM", "mapM_", "foldMap",
    "foldr", "foldl", "foldl'", "foldr1", "foldl1", "elem", "notElem", "maximum", "minimum",
    "sum", "product", "null", "length", "traverse", "sequenceA", "map", "++", "filter", "head",
    "last", "tail", "init", "reverse", "and", "or", "any", "all", "concat", "concatMap", "scanl",
    "scanl1", "scanr", "scanr1", "iterate", "repeat", "replicate", "cycle", "take", "drop",
    "splitAt", "takeWhile", "dropWhile", "span", "break", "lookup", "zip", "zip3", "zipWith",
    "zipWith3", "unzip", "unzip3", "lines", "words", "unlines", "unwords", "show", "shows",
    "showsPrec", "showList", "showString", "showChar", "showParen", "read", "reads", "readsPrec",
    "readList", "readParen", "lex", "putChar", "putStr", "putStrLn", "print", "getChar",
    "getLine", "getContents", "interact", "readFile", "writeFile", "appendFile", "readIO",
    "readLn", "ioError", "userError", "!!", "<>", "mempty", "mappend", "mconcat", "True",
    "False", "Nothing", "Just", "Left", "Right", "LT", "EQ", "GT",
];
