//! Normalize existing parser-owned payloads; never parse Python source spelling again.

use super::interface::NumericLiterals;
use crate::domain::model::types::TextBuffer;
use ryo_language::{Flag, NameText};

/// Validate a parser-normalized integer payload, without imposing a machine-width bound.
fn canonical_integer(value: NameText<'_>) -> Flag {
    let raw = <&str>::from(value);
    let digits = raw.strip_prefix('-').unwrap_or(raw);
    if !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// The `numeric_literals` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NumericLiteralsService;

impl NumericLiterals for NumericLiteralsService {
    fn integer_text(&self, integer: &ruff_python_ast::Int, out: &mut TextBuffer) -> Option<()> {
        use std::fmt::Write as _;
        let out = &mut out.0;
        out.clear();
        match write!(out, "{integer}") {
            Ok(()) => {}
            Err(_) => return None,
        }
        if integer.as_u64().is_some() {
            return Some(());
        }
        out.retain(|ch| ch != '_');
        let radix = match out.as_bytes().get(..2) {
            Some([b'0', b'x' | b'X']) => 16,
            Some([b'0', b'o' | b'O']) => 8,
            Some([b'0', b'b' | b'B']) => 2,
            _ => {
                return (canonical_integer(NameText::from(out.as_str())) == Flag::Raised)
                    .then_some(());
            }
        };
        let rest = out.as_bytes().get(2..)?;
        let value = num_bigint::BigUint::parse_bytes(rest, radix)?;
        out.clear();
        match write!(out, "{value}") {
            Ok(()) => Some(()),
            Err(_) => None,
        }
    }
}
