//! Width of a rendered candidate in its source context.
use crate::operator_catalog::errors::OperatorFault;
use std::num::NonZeroUsize;
use std::str::Chars;
use unicode_width::UnicodeWidthChar as _;

/// Width in terminal display columns.
#[derive(Clone, Copy)]
pub(crate) struct LineWidth(pub usize);

/// Result of checking a rendered line against its configured width.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LineFit {
    /// Every rendered line fits the configured width.
    Within,
    /// A line crosses the width limit.
    Exceeds,
}

/// A rendered replacement and the source prefix preceding its first line.
pub(crate) struct RenderedLine<'a> {
    /// Rendered characters. Line breaks reset the current column.
    pub(crate) text: Chars<'a>,
    /// Original source characters since the last line break.
    pub(crate) prefix: Chars<'a>,
    /// Greatest permitted display width.
    pub(crate) maximum: LineWidth,
    /// Distance between successive tab stops.
    pub(crate) tab: LineWidth,
}

impl TryFrom<RenderedLine<'_>> for LineFit {
    type Error = OperatorFault;
    fn try_from(line: RenderedLine<'_>) -> Result<Self, Self::Error> {
        let RenderedLine {
            text,
            prefix,
            maximum,
            tab,
        } = line;
        let tab = NonZeroUsize::new(tab.0).ok_or(OperatorFault::WrongOperation)?;
        let mut column = 0_usize;
        for (characters, rendered) in [(prefix, false), (text, true)] {
            for character in characters {
                if rendered && matches!(character, '\r' | '\n') {
                    column = 0;
                } else if character == '\t' {
                    column = column.saturating_add(tab.get() - column % tab);
                } else {
                    column = column.saturating_add(character.width().unwrap_or(0));
                }
                if column > maximum.0 {
                    return Ok(LineFit::Exceeds);
                }
            }
        }
        Ok(LineFit::Within)
    }
}
