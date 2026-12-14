//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra, named in kebab case; the element table holds its number.

use crate::domain::extras::types::Extra;
use crate::domain::language::constants::{
    COMMONJS_EXTENSION, DECLARATIONS_END, DECLARATIONS_MARK, EXTENSION, JSX_EXTENSION,
    MODULE_EXTENSION, SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION, SCRIPT_JSX_EXTENSION,
    SCRIPT_MODULE_EXTENSION,
};
use crate::domain::nodes::types::Node;
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Bytes, Count, Recognition, SourcePath};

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

/// A block that a file of another format carries: where its text starts in the file, the text and what it is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stretch<'a> {
    /// Where the text starts in the file, in bytes.
    pub start: Count,
    /// The text of the block.
    pub text: ByteSlice<'a>,
    /// What the block is written in.
    pub written: Written,
}

/// Source selected by the walk after resolving native and embedded claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptSource<'a> {
    /// A native file read in its entirety.
    Native(SourcePath<'a>),
    /// The script spans discovered by a reader for another format.
    Embedded {
        /// The complete file before extracting script blocks.
        bytes: ByteSlice<'a>,
        /// Script blocks at their original offsets.
        blocks: &'a [Stretch<'a>],
    },
}

impl From<ScriptSource<'_>> for Recognition {
    fn from(source: ScriptSource<'_>) -> Self {
        match source {
            ScriptSource::Embedded { blocks: [], .. } => Self::Declines,
            ScriptSource::Native(_) | ScriptSource::Embedded { .. } => Self::Reads,
        }
    }
}

/// What the text of a file is read as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scripting {
    /// The file as it is, in the dialect its name gives.
    Own(Dialect),
    /// The script the blocks of the file make, in the dialect the blocks together call for.
    Script(Bytes, Dialect),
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

impl From<ScriptSource<'_>> for Scripting {
    fn from(source: ScriptSource<'_>) -> Self {
        let (bytes, blocks) = match source {
            ScriptSource::Native(path) => return Scripting::Own(Dialect::from(path)),
            ScriptSource::Embedded { bytes, blocks } => (bytes, blocks),
        };
        let mut script: Vec<u8> = <&[u8]>::from(bytes)
            .iter()
            .map(|byte| {
                if matches!(byte, b'\n' | b'\r') {
                    *byte
                } else {
                    b' '
                }
            })
            .collect();
        for block in blocks {
            let start = usize::from(block.start);
            let slice = <&[u8]>::from(block.text);
            if let Some(place) = script.get_mut(start..start + slice.len()) {
                place.copy_from_slice(slice);
            }
        }
        let read_as = if blocks.iter().any(|block| block.written == Written::Tsx) {
            Dialect::Tsx
        } else if blocks
            .iter()
            .any(|block| block.written == Written::TypeScript)
        {
            Dialect::TypeScript
        } else {
            Dialect::JavaScript
        };
        Scripting::Script(Bytes::from(script), read_as)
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
