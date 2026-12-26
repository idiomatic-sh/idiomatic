//! Lexical, file-extension, and operator vocabulary constants for TypeScript.

/// POSIX path separator used to extract basenames for dialect detection.
pub(crate) const SEPARATOR: char = '/';

/// All recognized TypeScript and JavaScript file extensions.
pub(crate) const EXTENSIONS: &[&str] = &[
    EXTENSION,
    JSX_EXTENSION,
    MODULE_EXTENSION,
    COMMONJS_EXTENSION,
    SCRIPT_EXTENSION,
    SCRIPT_JSX_EXTENSION,
    SCRIPT_MODULE_EXTENSION,
    SCRIPT_COMMONJS_EXTENSION,
];

/// TypeScript with JSX.
pub(crate) const JSX_EXTENSION: &str = ".tsx";
/// ES module TypeScript.
pub(crate) const MODULE_EXTENSION: &str = ".mts";
/// `CommonJS` TypeScript.
pub(crate) const COMMONJS_EXTENSION: &str = ".cts";
/// Plain TypeScript.
pub(crate) const EXTENSION: &str = ".ts";
/// Plain JavaScript.
pub(crate) const SCRIPT_EXTENSION: &str = ".js";
/// JavaScript with JSX.
pub(crate) const SCRIPT_JSX_EXTENSION: &str = ".jsx";
/// ES module JavaScript.
pub(crate) const SCRIPT_MODULE_EXTENSION: &str = ".mjs";
/// `CommonJS` JavaScript.
pub(crate) const SCRIPT_COMMONJS_EXTENSION: &str = ".cjs";
/// Declaration file infix marker.
pub(crate) const DECLARATIONS_MARK: &str = ".d.";
/// Declaration stem suffix before `.mts` or `.cts`.
pub(crate) const DECLARATIONS_END: &str = ".d";

/// Prefix for legacy octal numeric literals (`017`) normalized to `0o`.
pub(crate) const LEGACY_OCTAL_PREFIX: [u8; 2] = *b"0o";

/// Operators exposed on CFG expression sites and first-class RyoQL `n.op` predicates.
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
    "=",
    "+=",
    "-=",
    "*=",
    "/=",
    "%=",
    "**=",
    "<<=",
    ">>=",
    ">>>=",
    "&=",
    "^=",
    "|=",
    "&&=",
    "||=",
    "??=",
    "!",
    "~",
    "typeof",
    "void",
    "delete",
    "++",
    "--",
];
