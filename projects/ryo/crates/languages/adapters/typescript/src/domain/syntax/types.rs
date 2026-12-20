//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra, named in kebab case; the element table holds its number.

use super::constants::{DOC_OPEN, EMPTY_BLOCK};
use crate::domain::extras::types::Extra;
use crate::domain::language::constants::{
    COMMONJS_EXTENSION, DECLARATIONS_END, DECLARATIONS_MARK, EXTENSION, JSX_EXTENSION,
    MODULE_EXTENSION, SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION, SCRIPT_JSX_EXTENSION,
    SCRIPT_MODULE_EXTENSION,
};
use crate::domain::nodes::types::Node;
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;

/// What a node or a token of a typescript syntax tree is: a node or a token of the standard, an extra the standard lacks, or an element
/// of a regular-expression pattern the file carries. The element table holds its number: the nodes first, then the tokens, then the
/// extras, then the pattern elements, each in the order of its enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A node.
    Node(Node),
    /// A token.
    Token(Token),
    /// A kind the standard lacks.
    Extra(Extra),
    /// An element of a parsed regular-expression pattern, kept under the element that carries it.
    Pattern(PatternNode),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra), Pattern(PatternNode) } unknown Kind::Extra(Extra::Error));

/// Whether an element is a token, a leaf, or a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leaf {
    /// A token.
    Token,
    /// A node.
    Node,
}

/// How the text of a file is read, as its extension names it: TypeScript, TypeScript with JSX, TypeScript that is always a module or
/// always `CommonJS`, the declarations of each, and the JavaScript of each kind, which TypeScript reads as it reads its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    /// A `.ts` file, and any file no other dialect names: a module or a script as its imports and exports say.
    TypeScript,
    /// A `.tsx` file: TypeScript with JSX.
    Tsx,
    /// A `.mts` file: always a module.
    Module,
    /// A `.cts` file: always `CommonJS`.
    CommonJs,
    /// A `.d.ts` file: declarations alone.
    Declarations,
    /// A `.d.mts` file: the declarations of a module.
    ModuleDeclarations,
    /// A `.d.cts` file: the declarations of `CommonJS`.
    CommonJsDeclarations,
    /// A `.js` file: JavaScript, a module or a script as its imports and exports say.
    JavaScript,
    /// A `.jsx` file: JavaScript with JSX.
    Jsx,
    /// A `.mjs` file: JavaScript that is always a module.
    JavaScriptModule,
    /// A `.cjs` file: JavaScript that is always `CommonJS`.
    JavaScriptCommonJs,
}

/// What a block of a file of another format is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
    /// Plain script: JavaScript.
    Script,
    /// TypeScript.
    TypeScript,
    /// TypeScript with JSX.
    Tsx,
}

/// Worker-owned host bytes with the non-script portions masked in place.
#[derive(Clone, Debug, Default)]
pub(crate) struct MaskedScript(pub(crate) Vec<u8>);

/// A block that a file of another format carries: its byte range and what it is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stretch {
    /// Where the text starts in the file, in bytes.
    pub start: Count,
    /// Exclusive byte offset after the block.
    pub end: Count,
    /// What the block is written in.
    pub written: Written,
}

/// Source selected by the walk after resolving native and embedded claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptSource<'a> {
    /// A native file read in its entirety.
    Native(SourcePath<'a>),
    /// The script spans discovered by a reader for another format.
    Embedded(&'a [Stretch]),
}

impl From<ScriptSource<'_>> for Recognition {
    fn from(source: ScriptSource<'_>) -> Self {
        match source {
            ScriptSource::Embedded([]) => Self::Declines,
            ScriptSource::Native(_) | ScriptSource::Embedded(_) => Self::Reads,
        }
    }
}

/// A candidate path for grammar selection when the host supplied no dialect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScriptPath<'a>(pub(crate) SourcePath<'a>);

impl From<ScriptPath<'_>> for Option<Dialect> {
    fn from(ScriptPath(path): ScriptPath<'_>) -> Self {
        crate::domain::language::constants::EXTENSIONS
            .iter()
            .any(|ext| path.as_ref().ends_with(ext))
            .then(|| Dialect::from(path))
    }
}

impl From<SourcePath<'_>> for Dialect {
    fn from(path: SourcePath<'_>) -> Self {
        let raw = <&str>::from(path);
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

impl From<ScriptSource<'_>> for Dialect {
    fn from(source: ScriptSource<'_>) -> Self {
        match source {
            ScriptSource::Native(path) => Self::from(path),
            ScriptSource::Embedded(blocks) => {
                if blocks.iter().any(|block| block.written == Written::Tsx) {
                    Self::Tsx
                } else if blocks
                    .iter()
                    .any(|block| block.written == Written::TypeScript)
                {
                    Self::TypeScript
                } else {
                    Self::JavaScript
                }
            }
        }
    }
}

/// What an element of a parsed regular-expression pattern is, named as the regular-expression grammar of the language's library names
/// it, in kebab case. One closed list, each name once.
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

/// Source spelling examined for comment rows.
pub(crate) struct CommentText<'a>(pub NameText<'a>);

/// Source spelling examined for `compiler_feature` rows.
pub(crate) struct SyntaxFlag<'a>(pub NameText<'a>);
/// Whether a comment written as `raw` is documentation.
impl From<CommentText<'_>> for Flag {
    fn from(CommentText(raw): CommentText<'_>) -> Self {
        let raw = <&str>::from(raw);
        if raw.starts_with(DOC_OPEN) && raw != EMPTY_BLOCK {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Whether a file is TypeScript, from the text of its `Program`'s syntax flag.
impl From<SyntaxFlag<'_>> for Flag {
    fn from(SyntaxFlag(flag): SyntaxFlag<'_>) -> Self {
        if <&str>::from(flag) == super::constants::RAISED_FLAG {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Reusable buffer of non-overlapping embedded script byte ranges in file order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScriptStretches(pub Vec<Stretch>);
