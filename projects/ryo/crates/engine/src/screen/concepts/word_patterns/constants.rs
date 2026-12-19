//! Constants for pattern gate construction.

/// Alternation separator joining escaped required literals in a glob gate.
pub(crate) const GATE_ALTERNATION: &str = "|";

/// Globstar path prefix that disables brace-free literal extraction.
pub(crate) const GLOBSTAR_PREFIX: &str = "**/";

/// Empty text slice used as the initial longest literal candidate.
pub(crate) const EMPTY_LITERAL: &str = "";

/// Characters that disable literal-gate extraction when present in a glob.
pub(crate) const UNSUPPORTED_GLOB_CHARS: [char; 3] = ['{', '}', '\\'];

/// Wildcard and character-class delimiters scanned during literal extraction.
pub(crate) const WILDCARD_DELIMITERS: [char; 4] = ['?', '*', '[', ']'];

/// Negation prefixes inside a glob character class.
pub(crate) const CLASS_NEGATIONS: [char; 2] = ['!', '^'];

/// Opening bracket of a glob character class.
pub(crate) const CLASS_OPEN: char = '[';

/// Closing bracket of a glob character class.
pub(crate) const CLASS_CLOSE: char = ']';

/// Maximum number of vocabulary entries materialized from a compiled kind/field pattern.
pub(crate) const MAX_VOCAB_PATTERN_MATCHES: usize = 64_usize;
