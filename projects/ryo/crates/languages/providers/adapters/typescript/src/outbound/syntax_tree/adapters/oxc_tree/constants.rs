//! Shared constants for the zero-shadow-tree Oxc syntax-tree adapter.

/// Maximum retained Oxc arena capacity across files on one worker (256 KiB).
pub(super) const ALLOCATOR_RETAIN_BYTES: usize = 256 * 1024;

/// Maximum retained UTF-8 scratch bytes across files on one worker.
pub(super) const TEXT_SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Maximum retained per-symbol access-count vector entries across files on one worker.
pub(super) const ACCESS_COUNTS_RETAIN_CAP: usize = 2_048_usize;

/// Maximum retained lexical token-scratch buffer elements across files on one worker.
pub(super) const TOKEN_SCRATCH_RETAIN_CAP: usize = 256_usize;

/// Maximum retained `ExpressionPure` cache entries across files on one worker.
pub(super) const PURE_CACHE_RETAIN_CAP: usize = 512_usize;

/// Maximum retained parsed-regex cache entries across files on one worker.
pub(super) const REGEX_CACHE_RETAIN_CAP: usize = 128_usize;

/// Maximum retained per-region CFG cache entries across files on one worker.
pub(super) const FLOW_REGIONS_RETAIN_CAP: usize = 64_usize;

/// Empty string constant.
pub(super) const EMPTY: &str = "";

/// Keyword key marking TypeScript `import("...", { with: ... })` options.
pub(super) const IMPORT_OPTIONS_KEY: &str = "with";

/// Behavioral identity digest encoding parser dialect/settings for warm-cache isolation.
pub(super) const PROVIDER_IDENTITY: &str = "typescript:oxc_tree:v2";

/// Initial explicit traversal stack capacity for iterative preorder walking.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Strict-mode directive literal `"use strict"`.
pub(super) const USE_STRICT_DIRECTIVE: &str = "use strict";

/// Default export suffix appended to ES module specifiers.
pub(super) const DEFAULT_EXPORT_SUFFIX: &str = ".default";

/// Exclusive counter name for scoping-only semantic builds.
pub(super) const COUNT_SCOPING_SEMANTIC_BUILDS: &str = "scoping_semantic_builds";
/// Exclusive counter name for scoping-only semantic scopes.
pub(super) const COUNT_SCOPING_SEMANTIC_SCOPES: &str = "scoping_semantic_scopes";
/// Exclusive counter name for scoping-only semantic symbols.
pub(super) const COUNT_SCOPING_SEMANTIC_SYMBOLS: &str = "scoping_semantic_symbols";
/// Exclusive counter name for scoping-only semantic references.
pub(super) const COUNT_SCOPING_SEMANTIC_REFERENCES: &str = "scoping_semantic_references";
/// Exclusive counter name for full semantic builds.
pub(super) const COUNT_FULL_SEMANTIC_BUILDS: &str = "full_semantic_builds";
/// Exclusive counter name for CFG builds.
pub(super) const COUNT_CFG_BUILDS: &str = "cfg_builds";

/// Synthetic meta-property byte lengths for `import.meta`.
pub(super) const IMPORT_META_LENS: [u32; 2] = [6_u32, 4_u32];

/// Synthetic meta-property byte lengths for `new.target`.
pub(super) const NEW_TARGET_LENS: [u32; 2] = [3_u32, 6_u32];

/// Base64url alphabet for inline 128-bit `ExpressionKey` digests.
pub(super) const BASE64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Boolean literal spelling `true`.
pub(super) const LITERAL_TRUE: &str = "true";
/// Boolean literal spelling `false`.
pub(super) const LITERAL_FALSE: &str = "false";
/// Null literal spelling `null`.
pub(super) const LITERAL_NULL: &str = "null";

/// Left parenthesis token text.
pub(super) const PAREN_OPEN: &str = "(";
/// Right parenthesis token text.
pub(super) const PAREN_CLOSE: &str = ")";

/// ECMAScript/TypeScript reserved keywords recognized by the gap lexical scanner.
pub(super) const KW_BREAK: &str = "break";
/// `case` keyword.
pub(super) const KW_CASE: &str = "case";
/// `catch` keyword.
pub(super) const KW_CATCH: &str = "catch";
/// `class` keyword.
pub(super) const KW_CLASS: &str = "class";
/// `const` keyword.
pub(super) const KW_CONST: &str = "const";
/// `using` contextual declaration keyword.
pub(super) const KW_USING: &str = "using";
/// `continue` keyword.
pub(super) const KW_CONTINUE: &str = "continue";
/// `debugger` keyword.
pub(super) const KW_DEBUGGER: &str = "debugger";
/// `default` keyword.
pub(super) const KW_DEFAULT: &str = "default";
/// `delete` keyword.
pub(super) const KW_DELETE: &str = "delete";
/// `do` keyword.
pub(super) const KW_DO: &str = "do";
/// `else` keyword.
pub(super) const KW_ELSE: &str = "else";
/// `enum` keyword.
pub(super) const KW_ENUM: &str = "enum";
/// `export` keyword.
pub(super) const KW_EXPORT: &str = "export";
/// `extends` keyword.
pub(super) const KW_EXTENDS: &str = "extends";
/// `finally` keyword.
pub(super) const KW_FINALLY: &str = "finally";
/// `for` keyword.
pub(super) const KW_FOR: &str = "for";
/// `function` keyword.
pub(super) const KW_FUNCTION: &str = "function";
/// `if` keyword.
pub(super) const KW_IF: &str = "if";
/// `import` keyword.
pub(super) const KW_IMPORT: &str = "import";
/// `in` keyword.
pub(super) const KW_IN: &str = "in";
/// `instanceof` keyword.
pub(super) const KW_INSTANCEOF: &str = "instanceof";
/// `new` keyword.
pub(super) const KW_NEW: &str = "new";
/// `return` keyword.
pub(super) const KW_RETURN: &str = "return";
/// `super` keyword.
pub(super) const KW_SUPER: &str = "super";
/// `switch` keyword.
pub(super) const KW_SWITCH: &str = "switch";
/// `this` keyword.
pub(super) const KW_THIS: &str = "this";
/// `throw` keyword.
pub(super) const KW_THROW: &str = "throw";
/// `try` keyword.
pub(super) const KW_TRY: &str = "try";
/// `typeof` keyword.
pub(super) const KW_TYPEOF: &str = "typeof";
/// `var` keyword.
pub(super) const KW_VAR: &str = "var";
/// `void` keyword.
pub(super) const KW_VOID: &str = "void";
/// `while` keyword.
pub(super) const KW_WHILE: &str = "while";
/// `with` keyword.
pub(super) const KW_WITH: &str = "with";
/// `implements` keyword.
pub(super) const KW_IMPLEMENTS: &str = "implements";
/// `interface` keyword.
pub(super) const KW_INTERFACE: &str = "interface";
/// `let` keyword.
pub(super) const KW_LET: &str = "let";
/// `package` keyword.
pub(super) const KW_PACKAGE: &str = "package";
/// `private` keyword.
pub(super) const KW_PRIVATE: &str = "private";
/// `protected` keyword.
pub(super) const KW_PROTECTED: &str = "protected";
/// `public` keyword.
pub(super) const KW_PUBLIC: &str = "public";
/// `static` keyword.
pub(super) const KW_STATIC: &str = "static";
/// `yield` keyword.
pub(super) const KW_YIELD: &str = "yield";

/// Multi-byte punctuator prefixes for the gap scanner.
pub(super) const PUNCT_SPREAD: &[u8] = b"...";
/// `??=` punctuator.
pub(super) const PUNCT_NULLISH_ASSIGN: &[u8] = b"??=";
/// `??` punctuator.
pub(super) const PUNCT_NULLISH: &[u8] = b"??";
/// `?.` punctuator.
pub(super) const PUNCT_OPTIONAL_CHAIN: &[u8] = b"?.";
/// `===` punctuator.
pub(super) const PUNCT_STRICT_EQ: &[u8] = b"===";
/// `==` punctuator.
pub(super) const PUNCT_EQ: &[u8] = b"==";
/// `=>` punctuator.
pub(super) const PUNCT_ARROW: &[u8] = b"=>";
/// `!==` punctuator.
pub(super) const PUNCT_STRICT_NE: &[u8] = b"!==";
/// `!=` punctuator.
pub(super) const PUNCT_NE: &[u8] = b"!=";
/// `<<=` punctuator.
pub(super) const PUNCT_SHL_ASSIGN: &[u8] = b"<<=";
/// `<=` punctuator.
pub(super) const PUNCT_LE: &[u8] = b"<=";
/// `<<` punctuator.
pub(super) const PUNCT_SHL: &[u8] = b"<<";
/// `>>>=` punctuator.
pub(super) const PUNCT_USHR_ASSIGN: &[u8] = b">>>=";
/// `>>>` punctuator.
pub(super) const PUNCT_USHR: &[u8] = b">>>";
/// `>>=` punctuator.
pub(super) const PUNCT_SHR_ASSIGN: &[u8] = b">>=";
/// `>=` punctuator.
pub(super) const PUNCT_GE: &[u8] = b">=";
/// `>>` punctuator.
pub(super) const PUNCT_SHR: &[u8] = b">>";
/// `++` punctuator.
pub(super) const PUNCT_INC: &[u8] = b"++";
/// `+=` punctuator.
pub(super) const PUNCT_ADD_ASSIGN: &[u8] = b"+=";
/// `--` punctuator.
pub(super) const PUNCT_DEC: &[u8] = b"--";
/// `-=` punctuator.
pub(super) const PUNCT_SUB_ASSIGN: &[u8] = b"-=";
/// `**=` punctuator.
pub(super) const PUNCT_POW_ASSIGN: &[u8] = b"**=";
/// `**` punctuator.
pub(super) const PUNCT_POW: &[u8] = b"**";
/// `*=` punctuator.
pub(super) const PUNCT_MUL_ASSIGN: &[u8] = b"*=";
/// `/=` punctuator.
pub(super) const PUNCT_DIV_ASSIGN: &[u8] = b"/=";
/// `%=` punctuator.
pub(super) const PUNCT_MOD_ASSIGN: &[u8] = b"%=";
/// `&&=` punctuator.
pub(super) const PUNCT_AND_ASSIGN: &[u8] = b"&&=";
/// `&&` punctuator.
pub(super) const PUNCT_AND: &[u8] = b"&&";
/// `&=` punctuator.
pub(super) const PUNCT_BIT_AND_ASSIGN: &[u8] = b"&=";
/// `||=` punctuator.
pub(super) const PUNCT_OR_ASSIGN: &[u8] = b"||=";
/// `||` punctuator.
pub(super) const PUNCT_OR: &[u8] = b"||";
/// `|=` punctuator.
pub(super) const PUNCT_BIT_OR_ASSIGN: &[u8] = b"|=";
/// `^=` punctuator.
pub(super) const PUNCT_BIT_XOR_ASSIGN: &[u8] = b"^=";

/// Global constructor name for dynamic regular-expression carriers.
pub(super) const REGEXP_CONSTRUCTOR: &str = "RegExp";

/// Empty regular-expression pattern literal for zero-arg `new RegExp()`.
pub(super) const EMPTY_PATTERN: &str = "\"\"";

/// Global receiver name `globalThis`.
pub(super) const GLOBAL_THIS: &str = "globalThis";
/// Node global receiver name `global`.
pub(super) const GLOBAL: &str = "global";
/// Browser global receiver name `window`.
pub(super) const WINDOW: &str = "window";

/// Declaration item key for primary declaration in `BindingDeclaration`.
pub(super) const PRIMARY: &str = "primary";
/// Redeclaration item key for additional declarations in `BindingDeclaration`.
pub(super) const ADDITIONAL: &str = "additional";

/// Binding kind category label for namespace imports.
pub(super) const NAMESPACE: &str = "namespace";
/// Formal parameter binding kind.
pub(super) const PARAMETER: &str = "parameter";
/// Function binding kind.
pub(super) const FUNCTION: &str = "function";
/// TypeScript `import x =` binding kind.
pub(super) const IMPORT_EQUALS: &str = "import-equals";
/// ES module import binding kind.
pub(super) const IMPORT: &str = "import";
/// Class declaration binding kind.
pub(super) const CLASS: &str = "class";
/// Catch clause binding kind.
pub(super) const CATCH: &str = "catch";
/// TypeScript enum binding kind.
pub(super) const ENUM: &str = "enum";
/// TypeScript interface binding kind.
pub(super) const INTERFACE: &str = "interface";
/// TypeScript type alias binding kind.
pub(super) const TYPE: &str = "type";
/// Ordinary variable binding kind.
pub(super) const VARIABLE: &str = "variable";

/// ECMAScript global object value properties treated as built-ins when unbound.
pub(super) const BUILTINS: &[&str] = &[
    "AggregateError",
    "Array",
    "ArrayBuffer",
    "Atomics",
    "BigInt",
    "BigInt64Array",
    "BigUint64Array",
    "Boolean",
    "DataView",
    "Date",
    "Error",
    "EvalError",
    "FinalizationRegistry",
    "Float16Array",
    "Float32Array",
    "Float64Array",
    "Function",
    "Infinity",
    "Int16Array",
    "Int32Array",
    "Int8Array",
    "Intl",
    "Iterator",
    "JSON",
    "Map",
    "Math",
    "NaN",
    "Number",
    "Object",
    "Promise",
    "Proxy",
    "RangeError",
    "ReferenceError",
    "Reflect",
    "RegExp",
    "Set",
    "SharedArrayBuffer",
    "String",
    "Symbol",
    "SyntaxError",
    "TypeError",
    "URIError",
    "Uint16Array",
    "Uint32Array",
    "Uint8Array",
    "Uint8ClampedArray",
    "WeakMap",
    "WeakRef",
    "WeakSet",
    "decodeURI",
    "decodeURIComponent",
    "encodeURI",
    "encodeURIComponent",
    "escape",
    "eval",
    "globalThis",
    "isFinite",
    "isNaN",
    "parseFloat",
    "parseInt",
    "undefined",
    "unescape",
];

/// Binding target item key for string literal aliases.
pub(super) const STRING_TARGET: &str = "string";
/// Binding target item key for template literal aliases.
pub(super) const TEMPLATE_TARGET: &str = "template";
/// Prefix used for `new Ctor` binding targets.
pub(super) const NEW_PREFIX: &str = "new ";

/// Escape prefix marker for hexadecimal regex escapes.
pub(super) const HEX_ESCAPE: &str = "\\x";
/// Escape prefix marker for Unicode regex escapes.
pub(super) const UNICODE_ESCAPE: &str = "\\u";
/// Slash delimiter for regular-expression literals.
pub(super) const REGEX_DELIMITER: char = '/';
/// Backslash marker for escaped strings.
pub(super) const ESCAPE_MARKER: char = '\\';

/// Canonical expression-key markers.
pub(super) const KEY_WRAPPER: &str = "wrapper";
/// Numeric tag in `ExpressionKey`.
pub(super) const KEY_NUMBER: &str = ":number:";
/// `BigInt` tag in `ExpressionKey`.
pub(super) const KEY_BIGINT: &str = ":bigint";
/// String tag in `ExpressionKey`.
pub(super) const KEY_STRING: &str = ":string";
/// Optional member/call operator tag.
pub(super) const KEY_OPT_CHAIN: &str = "?.";
/// Optional computed member operator tag.
pub(super) const KEY_OPT_INDEX: &str = "?.[]";
/// Computed member operator tag.
pub(super) const KEY_INDEX: &str = "[]";
/// Optional private member operator tag.
pub(super) const KEY_OPT_PRIVATE: &str = "?.#";
/// Non-computed member operator tag.
pub(super) const KEY_DOT: &str = ".";
/// Object method property tag.
pub(super) const KEY_METHOD: &str = "method";
/// Object init property tag.
pub(super) const KEY_INIT: &str = "init";
/// Getter property/method tag.
pub(super) const KEY_GET: &str = "get";
/// Setter property/method tag.
pub(super) const KEY_SET: &str = "set";
/// Constructor method tag.
pub(super) const KEY_CONSTRUCTOR: &str = "constructor";
/// Expression-bodied arrow tag.
pub(super) const KEY_EXPRESSION: &str = "expression";
/// Block-bodied arrow tag.
pub(super) const KEY_BLOCK: &str = "block";
/// Delegating yield or generator tag.
pub(super) const KEY_STAR: &str = "*";
/// Async generator function tag.
pub(super) const KEY_ASYNC_STAR: &str = "async*";
/// Async function tag.
pub(super) const KEY_ASYNC: &str = "async";
/// `import.meta` key tag.
pub(super) const KEY_IMPORT_META: &str = "import.meta";
/// `new.target` key tag.
pub(super) const KEY_NEW_TARGET: &str = "new.target";
/// Identifier hash prefix for `ExpressionKey`.
pub(super) const KEY_IDENT_PREFIX: &[u8] = b"(identifier:";
/// `this` expression hash prefix for `ExpressionKey`.
pub(super) const KEY_THIS_PREFIX: &[u8] = b"(this-expression:";
/// Closing colon-paren tag for `ExpressionKey`.
pub(super) const KEY_CLOSE_COLON: &[u8] = b":)";
/// Member expression hash prefix for `ExpressionKey`.
pub(super) const KEY_MEMBER_PREFIX: &[u8] = b"(member-expression:";
/// Literal hash prefix for `ExpressionKey`.
pub(super) const KEY_LITERAL_PREFIX: &[u8] = b"(literal";
/// Array expression hash prefix for `ExpressionKey`.
pub(super) const KEY_ARRAY_EXPR_PREFIX: &[u8] = b"(array-expression:";
/// Array pattern hash prefix for `ExpressionKey`.
pub(super) const KEY_ARRAY_PAT_PREFIX: &[u8] = b"(array-pattern:";
/// Elision element tag for `ExpressionKey`.
pub(super) const KEY_ELISION: &[u8] = b"(elision)";

/// Extensions mapped to Oxc `SourceType`.
pub(super) const PLAIN_EXTENSION: &str = "ts";
/// TypeScript JSX extension.
pub(super) const JSX_EXTENSION: &str = "tsx";
/// TypeScript ES module extension.
pub(super) const MODULE_EXTENSION: &str = "mts";
/// TypeScript `CommonJS` extension.
pub(super) const COMMONJS_EXTENSION: &str = "cts";
/// JavaScript extension.
pub(super) const SCRIPT_EXTENSION: &str = "js";
/// JavaScript JSX extension.
pub(super) const SCRIPT_JSX_EXTENSION: &str = "jsx";
/// JavaScript ES module extension.
pub(super) const SCRIPT_MODULE_EXTENSION: &str = "mjs";
/// JavaScript `CommonJS` extension.
pub(super) const SCRIPT_COMMONJS_EXTENSION: &str = "cjs";
