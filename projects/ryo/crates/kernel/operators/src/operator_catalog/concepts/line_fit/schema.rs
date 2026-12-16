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

/// Check the rendered characters after the already-written source prefix.
impl<'a> TryFrom<(Chars<'a>, Chars<'a>, LineWidth, LineWidth)> for LineFit {
    type Error = OperatorFault;
    fn try_from(
        (text, prefix, maximum, tab): (Chars<'a>, Chars<'a>, LineWidth, LineWidth),
    ) -> Result<Self, Self::Error> {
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
