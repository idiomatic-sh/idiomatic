//! Pure standard percent-format flag operations; no presentation policy.
use super::interface::FormatSyntax;
use super::types::{FlagRecognition, FlagSpelling, FormatCharacter, FormatFlags, FormatProperty};

/// The `format_syntax` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FormatSyntaxService;

impl FormatSyntax for FormatSyntaxService {
    fn insert_flag(&self, flags: &mut FormatFlags, character: FormatCharacter) -> FlagRecognition {
        match character.0 {
            ' ' => flags.space_sign = FormatProperty::Present,
            '#' => flags.alternate_form = FormatProperty::Present,
            '+' => flags.sign = FormatProperty::Present,
            '-' => flags.left_adjust = FormatProperty::Present,
            '0' => flags.zero_pad = FormatProperty::Present,
            _ => return FlagRecognition::Other,
        }
        FlagRecognition::Consumed
    }

    fn flag_text(&self, flags: FormatFlags) -> FlagSpelling {
        let index = usize::from(flags.space_sign)
            | (usize::from(flags.alternate_form) << 1_i32)
            | (usize::from(flags.sign) << 2_i32)
            | (usize::from(flags.left_adjust) << 3_i32)
            | (usize::from(flags.zero_pad) << 4_i32);
        FlagSpelling(
            super::constants::FLAG_SPELLINGS
                .get(index)
                .copied()
                .unwrap_or_default(),
        )
    }
}

impl std::ops::AddAssign<usize> for super::types::PositionalConsumption {
    fn add_assign(&mut self, rhs: usize) {
        self.0 += rhs;
    }
}
