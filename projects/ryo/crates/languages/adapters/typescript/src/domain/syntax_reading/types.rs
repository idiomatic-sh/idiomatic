//! Plain data types for `syntax_reading`: the per-file word sink holding a mutable dictionary and scratch buffer.

use crate::domain::model::types::WordBuffer;
use ryo_language::Dictionary;
use ryo_language::NameText;

/// The words of a file the fillers write cells into, and the reusable buffer for names built from parts.
#[derive(Debug)]
pub(crate) struct WordSink<'w> {
    /// The file's dictionary layer.
    pub words: &'w mut Dictionary,
    /// Scratch buffer for assembling composite names without reallocating.
    pub built: &'w mut WordBuffer,
}

/// Decoded token text recorded by the syntax reader, or absent when no decoded spelling exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeScriptDecodedText<'a> {
    /// Decoded token text.
    Decoded(NameText<'a>),
    /// No separate decoded text was recorded for this token.
    Absent,
}

impl<'a> From<Option<NameText<'a>>> for TypeScriptDecodedText<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        match value {
            Some(text) => Self::Decoded(text),
            None => Self::Absent,
        }
    }
}

impl<'a> From<TypeScriptDecodedText<'a>> for Option<NameText<'a>> {
    fn from(value: TypeScriptDecodedText<'a>) -> Self {
        match value {
            TypeScriptDecodedText::Decoded(text) => Some(text),
            TypeScriptDecodedText::Absent => None,
        }
    }
}

/// Scalar property text recorded by the parser for a syntax element, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementProperty<'a> {
    /// Property scalar text recorded on the element.
    Recorded(NameText<'a>),
    /// Property is not recorded on the element.
    Unrecorded,
}

impl<'a> From<Option<NameText<'a>>> for ElementProperty<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        match value {
            Some(text) => Self::Recorded(text),
            None => Self::Unrecorded,
        }
    }
}

impl<'a> From<ElementProperty<'a>> for Option<NameText<'a>> {
    fn from(value: ElementProperty<'a>) -> Self {
        match value {
            ElementProperty::Recorded(text) => Some(text),
            ElementProperty::Unrecorded => None,
        }
    }
}

/// UTF-8 spelling of an interned symbol in a `WordSink`, or invalid when bytes are not UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InternedText<'a> {
    /// Valid UTF-8 text of the interned symbol.
    Valid(NameText<'a>),
    /// Interned bytes are not valid UTF-8.
    InvalidUtf8,
}

impl<'a> From<Option<NameText<'a>>> for InternedText<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        match value {
            Some(text) => Self::Valid(text),
            None => Self::InvalidUtf8,
        }
    }
}

impl<'a> From<InternedText<'a>> for Option<NameText<'a>> {
    fn from(value: InternedText<'a>) -> Self {
        match value {
            InternedText::Valid(text) => Some(text),
            InternedText::InvalidUtf8 => None,
        }
    }
}
