//! A standard mini-language observation; custom `__format__` may interpret the same text differently.
use crate::domain::format_syntax::types::FormatCharacter;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use crate::domain::spec_facts::types::OwnedFields;
use crate::domain::standard_library::types::TargetVersion;
use std::fmt::{Display, Formatter, Result as FmtResult};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory as _};

/// Recognition of one complete decoded format specification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StandardSpecOutcome {
    /// Every static clause belongs to the target version's standard mini-language.
    Recognized,
    /// Nested replacement fields defer final interpretation until their values are substituted.
    Dynamic,
    /// The first candidate presentation type is absent from the target's standard grammar.
    InvalidType(PresentationCharacter),
    /// Another structural error prevents an invalid-type conclusion.
    OtherError,
}

/// The decoded specification being recognized, without changing its spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FormatSpecText<'a>(pub &'a str);
/// One observed Unicode presentation character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PresentationCharacter(pub char);
/// Whether nested fields require runtime substitution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NestedFields {
    /// No nested replacement fields are present.
    Absent,
    /// At least one nested replacement field is present.
    Present,
}
impl From<bool> for NestedFields {
    fn from(value: bool) -> Self {
        if value { Self::Present } else { Self::Absent }
    }
}
/// One component of the configured language target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TargetVersionPart(pub i64);
/// The complete configured target; tuple conversion keeps the caller's exact version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StandardFormatTarget {
    /// Python major version number.
    pub major: TargetVersionPart,
    /// Python minor version number.
    pub minor: TargetVersionPart,
}
impl From<TargetVersion> for StandardFormatTarget {
    fn from(target: TargetVersion) -> Self {
        Self {
            major: TargetVersionPart(target.major.0),
            minor: TargetVersionPart(target.minor.0),
        }
    }
}
/// The alignment grammar classification, before any formatting policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Alignment {
    /// Left alignment (`<`).
    Left,
    /// Right alignment (`>`).
    Right,
    /// Sign-aware padding (`=`).
    Equal,
    /// Center alignment (`^`).
    Center,
    /// Not an alignment specifier.
    Other,
}
impl From<char> for Alignment {
    fn from(value: char) -> Self {
        match value {
            '<' => Self::Left,
            '>' => Self::Right,
            '=' => Self::Equal,
            '^' => Self::Center,
            _ => Self::Other,
        }
    }
}
/// Unicode decimal digits are distinct from other numeric categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecimalDigit {
    /// A Unicode decimal digit (`Nd`).
    Decimal,
    /// Any other Unicode scalar value.
    Other,
}
impl From<char> for DecimalDigit {
    fn from(value: char) -> Self {
        if value.general_category() == GeneralCategory::DecimalNumber {
            Self::Decimal
        } else {
            Self::Other
        }
    }
}
impl Display for PresentationCharacter {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(&self.0, f)
    }
}

/// F-string output over the current file and its existing scratch space.
pub(crate) struct FStringInput<'b, 'f> {
    /// Borrow the current syntax.
    pub(crate) syntax: &'b SyntaxFile<'f>,
    /// Version of the format grammar.
    pub(crate) target: StandardFormatTarget,
    /// Interpolation order scratch space.
    pub(crate) owned: &'b mut OwnedFields,
    /// Per-file cache for fixed labels.
    pub(crate) memo: &'b mut FixedWords,
    /// Joined literal scratch space.
    pub(crate) text: &'b mut TextBuffer,
}

/// Operations selected for one worker.
pub(super) struct StandardFormatSpecInputs<G, F, Voc, Lit> {
    /// Selected spelling.
    pub(super) spelling: Voc,
    /// Selected nodes.
    pub(super) nodes: G,
    /// Selected literal decoding.
    pub(super) literals: Lit,
    /// Selected facts.
    pub(super) facts: F,
}

/// Optional conversion character specified on a replacement field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConversionChoice {
    /// Explicit conversion character (`!r`, `!s`, `!a`).
    Explicit(FormatCharacter),
    /// No explicit conversion character.
    Default,
}

impl From<Option<FormatCharacter>> for ConversionChoice {
    fn from(value: Option<FormatCharacter>) -> Self {
        match value {
            Some(character) => Self::Explicit(character),
            None => Self::Default,
        }
    }
}

impl From<ConversionChoice> for Option<FormatCharacter> {
    fn from(value: ConversionChoice) -> Self {
        match value {
            ConversionChoice::Explicit(character) => Some(character),
            ConversionChoice::Default => None,
        }
    }
}
