//! The types of the `key_facts` concept: what the keys of a file are built through.

use crate::domain::constant_numbers::types::NumericState;
use crate::domain::model::types::{KeyClass, KeyTable, KeyWord, TextBuffer};
use ryo_language::Dictionary;

/// Outcome of staging constant-key words for one AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyOutcome {
    /// Node is not a Python value-compared constant.
    NotConstant,
    /// Node is a non-numeric constant (string, bytes, `None`, `...`, or tuple).
    Constant,
    /// Node is a numeric constant with the recorded numeric state.
    Numeric(NumericState),
}

/// The keys of a file being built: the classes found so far, the file's words and a text buffer.
#[derive(Debug)]
pub(crate) struct KeyBuild<'b, I> {
    /// The classes by node id, and the key in hand.
    pub index: &'b mut KeyTable<KeyClass, KeyWord>,
    /// The words of the file: a literal's value is one.
    pub words: &'b mut Dictionary<I>,
    /// A text built for one literal.
    pub text: &'b mut TextBuffer,
}
