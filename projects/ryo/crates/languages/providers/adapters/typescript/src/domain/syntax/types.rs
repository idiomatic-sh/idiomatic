//! TypeScript syntax kinds, dialect resolution, and numeric literal digit normalization.

use super::constants::{
    COMMONJS_EXTENSION, DECLARATIONS_END, DECLARATIONS_MARK, EXTENSION, EXTENSIONS, JSX_EXTENSION,
    LEGACY_OCTAL_PREFIX, MODULE_EXTENSION, SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION,
    SCRIPT_JSX_EXTENSION, SCRIPT_MODULE_EXTENSION, SEPARATOR,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::author::concepts::decoded::constants::WRITTEN_DIGITS_BYTES;
use ryo_language::author::types::SourcePath;

/// Closed syntax-element kind enum (nodes, tokens, extras, and regex pattern nodes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A node.
    Node(Node),
    /// A token.
    Token(Token),
    /// A kind the standard lacks.
    Extra(Extra),
    /// An element of a parsed regular-expression pattern.
    Pattern(PatternNode),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra), Pattern(PatternNode) } unknown Kind::Extra(Extra::Error));

/// Grammar dialect selected from a file's extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    /// `.ts` file.
    TypeScript,
    /// `.tsx` file.
    Tsx,
    /// `.mts` file.
    Module,
    /// `.cts` file.
    CommonJs,
    /// `.d.ts` file.
    Declarations,
    /// `.d.mts` file.
    ModuleDeclarations,
    /// `.d.cts` file.
    CommonJsDeclarations,
    /// `.js` file.
    JavaScript,
    /// `.jsx` file.
    Jsx,
    /// `.mjs` file.
    JavaScriptModule,
    /// `.cjs` file.
    JavaScriptCommonJs,
}

/// Candidate path for grammar dialect selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScriptPath<'a>(pub(crate) SourcePath<'a>);

/// Outcome of resolving a file path's extension to a grammar [`Dialect`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DialectResolution {
    /// Path matched a recognized TypeScript/JavaScript extension.
    Matched(Dialect),
    /// Path extension is not a supported TypeScript/JavaScript file.
    Unknown,
}

impl From<ScriptPath<'_>> for DialectResolution {
    fn from(ScriptPath(path): ScriptPath<'_>) -> Self {
        if EXTENSIONS.iter().any(|ext| path.as_ref().ends_with(ext)) {
            Self::Matched(Dialect::from(path))
        } else {
            Self::Unknown
        }
    }
}

impl From<SourcePath<'_>> for Dialect {
    fn from(path: SourcePath<'_>) -> Self {
        let raw = path.as_ref();
        let name = raw.rsplit(SEPARATOR).next().unwrap_or(raw);
        if name.ends_with(SCRIPT_MODULE_EXTENSION) {
            return Dialect::JavaScriptModule;
        }
        if name.ends_with(SCRIPT_COMMONJS_EXTENSION) {
            return Dialect::JavaScriptCommonJs;
        }
        if name.ends_with(SCRIPT_JSX_EXTENSION) {
            return Dialect::Jsx;
        }
        if name.ends_with(SCRIPT_EXTENSION) {
            return Dialect::JavaScript;
        }
        if name.ends_with(JSX_EXTENSION) {
            return Dialect::Tsx;
        }
        let marked_before = |extension| {
            name.strip_suffix(extension).is_some_and(|base| {
                base.len() > DECLARATIONS_END.len() && base.ends_with(DECLARATIONS_END)
            })
        };
        if name.ends_with(MODULE_EXTENSION) {
            return if marked_before(MODULE_EXTENSION) {
                Dialect::ModuleDeclarations
            } else {
                Dialect::Module
            };
        }
        if name.ends_with(COMMONJS_EXTENSION) {
            return if marked_before(COMMONJS_EXTENSION) {
                Dialect::CommonJsDeclarations
            } else {
                Dialect::CommonJs
            };
        }
        if name.ends_with(EXTENSION) && name.rfind(DECLARATIONS_MARK).is_some_and(|at| at != 0) {
            Dialect::Declarations
        } else {
            Dialect::TypeScript
        }
    }
}

/// Parsed ECMAScript regular-expression pattern node kinds.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum PatternNode {
    /// The whole pattern.
    Pattern,
    /// Alternatives separated by `|`.
    Disjunction,
    /// One alternative: a sequence of terms.
    Alternative,
    /// `^`, `$`, `\b` or `\B`.
    BoundaryAssertion,
    /// `(?=…)`, `(?!…)`, `(?<=…)` or `(?<!…)`.
    LookAroundAssertion,
    /// A term with `*`, `+`, `?` or `{…}`.
    Quantifier,
    /// One character, written or escaped.
    Character,
    /// `.`.
    Dot,
    /// `\d`, `\D`, `\s`, `\S`, `\w` or `\W`.
    CharacterClassEscape,
    /// `\p{…}` or `\P{…}`.
    UnicodePropertyEscape,
    /// `[…]` or `[^…]`.
    CharacterClass,
    /// `a-z` inside a character class.
    CharacterClassRange,
    /// `\q{…}` inside a character class.
    ClassStringDisjunction,
    /// One string of a `\q{…}`.
    ClassString,
    /// `(…)` or `(?<name>…)`.
    CapturingGroup,
    /// `(?:…)`, with its modifiers.
    IgnoreGroup,
    /// `\1`.
    IndexedReference,
    /// `\k<name>`.
    NamedReference,
}

/// Fixed storage for the numeric literal decoder input.
pub(crate) struct DigitBuffer(pub(crate) [u8; WRITTEN_DIGITS_BYTES.0]);

/// Significant digits and normalized radix prefix for exact numeric decoding.
pub(crate) struct WrittenDigits {
    /// Initialized prefix length.
    pub(crate) length: Count,
    /// Whether the spelling exceeded decoder capacity.
    pub(crate) overflow: Flag,
    /// Fixed storage for decoder input.
    pub(crate) digits: DigitBuffer,
}

impl From<NameText<'_>> for WrittenDigits {
    fn from(raw: NameText<'_>) -> Self {
        let raw: &str = raw.into();
        let raw = raw.as_bytes();
        let (prefix, rest) = match raw {
            [
                b'0',
                prefix @ (b'x' | b'X' | b'o' | b'O' | b'b' | b'B'),
                rest @ ..,
            ] => (Some([b'0', prefix.to_ascii_lowercase()]), rest),
            [b'0', rest @ ..]
                if !rest.is_empty() && rest.iter().all(|byte| matches!(byte, b'0'..=b'7')) =>
            {
                (Some(LEGACY_OCTAL_PREFIX), rest)
            }
            decimal => (None, decimal),
        };
        let decimal = prefix.is_none();
        let mut digits = [0_u8; WRITTEN_DIGITS_BYTES.0];
        let mut length = 0;
        let significant = rest
            .iter()
            .take_while(|byte| !decimal || !matches!(byte, b'e' | b'E'))
            .filter(|byte| **byte != b'_')
            .skip_while(|byte| **byte == b'0');
        for byte in prefix.iter().flatten().chain(significant) {
            let Some(slot) = digits.get_mut(length) else {
                return Self {
                    length: length.into(),
                    overflow: Flag::Raised,
                    digits: DigitBuffer(digits),
                };
            };
            *slot = *byte;
            length += 1;
        }
        Self {
            length: length.into(),
            overflow: Flag::Lowered,
            digits: DigitBuffer(digits),
        }
    }
}

/// Outcome of borrowing normalized numeric digits for exact decimal decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodedDigits<'a> {
    /// Valid UTF-8 normalized digits fit within the fixed decoder buffer.
    Text(NameText<'a>),
    /// Digits overflowed the fixed buffer or were not valid UTF-8.
    Unavailable,
}

impl<'a> From<&'a WrittenDigits> for DecodedDigits<'a> {
    fn from(value: &'a WrittenDigits) -> Self {
        if value.overflow == Flag::Raised {
            return Self::Unavailable;
        }
        let Some(bytes) = value.digits.0.get(..usize::from(value.length)) else {
            return Self::Unavailable;
        };
        let Ok(raw) = std::str::from_utf8(bytes) else {
            return Self::Unavailable;
        };
        Self::Text(raw.into())
    }
}
