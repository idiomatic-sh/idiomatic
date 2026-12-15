//! Pattern components and compiled state shared by the two glob evaluators.
use regex::bytes::RegexSet;
use std::ops::Range;
use std::sync::Arc;
/// A pattern read as three pieces one after the other: what precedes an alternative, the alternative, what follows it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Alternated<'a> {
    /// What precedes the alternative.
    pub before: GlobPiece<'a>,
    /// The alternative.
    pub alternative: GlobPiece<'a>,
    /// What follows it.
    pub after: GlobPiece<'a>,
}

/// One piece of a pattern.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GlobPiece<'a>(pub &'a str);

/// A place in a pattern or a text, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GlobIndex(pub usize);

/// Whether a class is negated: `[!a-z]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Negation {
    /// The class takes the characters it lists.
    Plain,
    /// The class takes the characters it does not list.
    Negated,
}

/// Where a class closes, and whether it is negated.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClassClose {
    /// Where its `]` is.
    pub close: GlobIndex,
    /// Whether it is negated.
    pub negation: Negation,
}

/// Where a class opens and closes, and whether it is negated.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClassBounds {
    /// Where its `[` is.
    pub open: GlobIndex,
    /// Where its `]` is.
    pub close: GlobIndex,
    /// Whether it is negated.
    pub negation: Negation,
}

/// The text a glob is matched against.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Subject<'a>(pub &'a str);

/// The text of a glob.
#[derive(Clone, Copy, Debug)]
pub struct GlobText<'a>(pub &'a str);

/// The authored glob and a literal that must occur in every matching subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedGlobText {
    /// The original glob when its pattern needs interpretation.
    pub(crate) pattern: AuthoredGlob,
    /// Byte range of the longest mandatory literal used to reject a subject early.
    pub(crate) required: Range<GlobIndex>,
}

/// A character of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Letter(pub char);

/// A byte of a pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Byte(pub u8);

/// Whether the ends of a pattern rule a text out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ruling {
    /// The text cannot match.
    RulesOut,
    /// The text may match.
    Leaves,
}

/// Whether a glob matches a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlobMatch {
    /// All of the text matches.
    Matches,
    /// The text does not match.
    Differs,
}

/// A set of patterns made ready for repeated text comparisons.
#[derive(Clone, Debug)]
pub struct TextGlobProgram {
    /// Alternatives representable by one regex set.
    pub(crate) compiled: RegexSet,
    /// Remaining patterns evaluated by the glob interpreter.
    pub(crate) interpreted: Arc<[OwnedGlobText]>,
}

/// A prepared interpreter pattern can run independently of other alternatives.
impl From<OwnedGlobText> for TextGlobProgram {
    fn from(pattern: OwnedGlobText) -> Self {
        Self {
            compiled: RegexSet::empty(),
            interpreted: Arc::from([pattern]),
        }
    }
}

/// Whether a character belongs to a class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClassMembership {
    /// The subject belongs to the class.
    In,
    /// The subject falls outside the class.
    Out,
}

/// Regex syntax emitted by the ASCII glob compiler.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RegexFragment(pub &'static str);

/// A complete anchored byte-regex submitted to the set builder.
#[derive(Debug)]
pub(crate) struct GlobRegex(pub String);

/// Exact source retained while an interpreted glob is prepared for reuse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AuthoredGlob(pub Box<str>);
