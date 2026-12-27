//! Unified lexicographically sortable numeric order encoding across Python integers, floats, and booleans.

use super::super::super::constants::NEG_BIGINT_PREFIX;
use super::super::super::types::FactMiss;
use core::fmt::Write as _;
use ruff_python_ast::{AnyNodeRef, Number, UnaryOp};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Base `10^9` used for stack-allocated big-integer decimal expansion of large binary64 floats.
const DECIMAL_LIMB_BASE: u64 = 1_000_000_000_u64;

/// Maximum base-`10^9` limbs needed to represent `f64::MAX` (`~1.8e308`, at most 309 decimal digits).
const MAX_FLOAT_DECIMAL_LIMBS: usize = 36_usize;

/// Effective arithmetic sign accumulated from leading unary `+`/`-` operators.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NumericSign {
    /// Positive (zero or an even number of leading unary `-` operators).
    Positive,
    /// Negative (an odd number of leading unary `-` operators).
    Negative,
}

impl NumericSign {
    /// Flip the sign for one unary negation (`-`).
    const fn negate(self) -> Self {
        match self {
            Self::Positive => Self::Negative,
            Self::Negative => Self::Positive,
        }
    }
}

/// Convert one 4-bit nibble (`0..=15`) into its lowercase ASCII hexadecimal character.
fn hex_nibble(nibble: u8) -> char {
    let digit = nibble & 0x0f;
    if digit < 10 {
        char::from(b'0' + digit)
    } else {
        char::from(b'a' + (digit - 10))
    }
}

/// Append big-endian lowercase hexadecimal digits of `bytes` into `out`.
fn push_hex_bytes<const N: usize>(out: &mut String, bytes: [u8; N]) {
    for byte in bytes {
        out.push(hex_nibble(byte >> 4));
        out.push(hex_nibble(byte & 0x0f));
    }
}

/// Format a `u128` magnitude and sign into a lexicographically sortable integer order key string.
fn format_u128_order(magnitude: u128, sign: NumericSign) -> String {
    let (tag, bits) = if sign == NumericSign::Negative && magnitude > 0 {
        ('0', !magnitude)
    } else {
        ('1', magnitude)
    };
    let mut out = String::with_capacity(34_usize);
    out.push('i');
    out.push(tag);
    push_hex_bytes(&mut out, bits.to_be_bytes());
    out
}

/// Encode an unsigned arbitrary-precision decimal digit string (`>= 2^64`) with `sign`
/// into the unified total-order integer domain (`"i/"` for negative, `"i2"` for positive).
fn encode_bigint_decimal_order(digits: &str, sign: NumericSign) -> Result<String, FactMiss> {
    let len = match u32::try_from(digits.len()) {
        Ok(count) => count,
        Err(err) => {
            debug_assert!(
                !err.to_string().is_empty(),
                "integer conversion error must carry a diagnostic"
            );
            return Err(FactMiss::Overflow);
        }
    };
    if sign == NumericSign::Negative {
        let inv_len = !len;
        let mut comp = String::with_capacity(digits.len() + 10_usize);
        comp.push_str(NEG_BIGINT_PREFIX);
        if write!(comp, "{inv_len:08x}").is_err() {
            return Err(FactMiss::Overflow);
        }
        for byte in digits.bytes() {
            comp.push(char::from(b'9'.saturating_sub(byte.saturating_sub(b'0'))));
        }
        Ok(comp)
    } else {
        let mut pos = String::with_capacity(digits.len() + 10_usize);
        pos.push_str("i2");
        if write!(pos, "{len:08x}").is_err() {
            return Err(FactMiss::Overflow);
        }
        pos.push_str(digits);
        Ok(pos)
    }
}

/// Multiply a base-`10^9` unsigned big integer in place by `2^step` (`1 <= step <= 30`).
fn mul_limbs_pow2(limbs: &mut [u32; MAX_FLOAT_DECIMAL_LIMBS], limb_len: &mut usize, step: u32) {
    let mut carry = 0_u64;
    for slot in limbs.iter_mut().take(*limb_len) {
        let prod = (u64::from(*slot) << step) + carry;
        *slot = u32::try_from(prod % DECIMAL_LIMB_BASE).unwrap_or(0_u32);
        carry = prod / DECIMAL_LIMB_BASE;
    }
    while carry > 0_u64 {
        if let Some(slot) = limbs.get_mut(*limb_len) {
            *slot = u32::try_from(carry % DECIMAL_LIMB_BASE).unwrap_or(0_u32);
            *limb_len += 1_usize;
        }
        carry /= DECIMAL_LIMB_BASE;
    }
}

/// Expand a finite binary64 float with `2^64 <= |x| < inf` (`1087 <= exp_bits <= 2046`)
/// into its exact unsigned decimal digit representation (`(2^52 + mantissa) * 2^(exp_bits - 1075)`).
fn format_large_float_decimal(mantissa: u64, exp_bits: u64) -> String {
    let sig = (1_u64 << 52_u32) | mantissa;
    let shift = u32::try_from(exp_bits.saturating_sub(1075_u64)).unwrap_or(0_u32);
    let mut limbs = [0_u32; MAX_FLOAT_DECIMAL_LIMBS];
    let lo = u32::try_from(sig % DECIMAL_LIMB_BASE).unwrap_or(0_u32);
    let hi = u32::try_from(sig / DECIMAL_LIMB_BASE).unwrap_or(0_u32);
    limbs[0] = lo;
    let mut limb_len = if hi > 0_u32 {
        limbs[1] = hi;
        2_usize
    } else {
        1_usize
    };
    let mut remaining = shift;
    while remaining > 0_u32 {
        let step = remaining.min(30_u32);
        mul_limbs_pow2(&mut limbs, &mut limb_len, step);
        remaining -= step;
    }
    let mut digits = String::with_capacity(limb_len * 9_usize);
    if let Some(&top) = limbs.get(limb_len.saturating_sub(1_usize))
        && let Err(err) = write!(digits, "{top}")
    {
        debug_assert!(!err.to_string().is_empty(), "String write never fails");
    }
    for &limb in limbs
        .get(..limb_len.saturating_sub(1_usize))
        .unwrap_or_default()
        .iter()
        .rev()
    {
        if let Err(err) = write!(digits, "{limb:09}") {
            debug_assert!(!err.to_string().is_empty(), "String write never fails");
        }
    }
    digits
}

/// Encode a non-NaN IEEE-754 `f64` with `sign` into the same unified total-order domain as integers.
///
/// Exact-integer finite floats of ANY magnitude (including `|x| >= 2^64`) emit the exact same key
/// as the corresponding integer literal (`i0`/`i1` for `|x| < 2^64`, `i/`/`i2` for `|x| >= 2^64`);
/// fractional finite floats append `.` + exact order-preserving 16-hex-digit fractional bits after
/// their exact floor integer key; infinities occupy `"i."` (`-inf`) and `"i3"` (`+inf`).
fn encode_float_order(float_val: f64, sign: NumericSign) -> Result<String, FactMiss> {
    let signed = if sign == NumericSign::Negative {
        -float_val
    } else {
        float_val
    };
    let bits = signed.to_bits();
    let is_neg = (bits >> 63_u32) != 0_u64;
    let exp_bits = (bits >> 52_u32) & 0x7ff_u64;
    let mantissa = bits & 0x000f_ffff_ffff_ffff_u64;
    if exp_bits == 0_u64 && mantissa == 0_u64 {
        return Ok(format_u128_order(0_u128, NumericSign::Positive));
    }
    if exp_bits == 0x7ff_u64 {
        return Ok(if is_neg {
            String::from("i.")
        } else {
            String::from("i3")
        });
    }
    if exp_bits >= 1087_u64 {
        let digits = format_large_float_decimal(mantissa, exp_bits);
        let eff_sign = if is_neg {
            NumericSign::Negative
        } else {
            NumericSign::Positive
        };
        return encode_bigint_decimal_order(&digits, eff_sign);
    }
    let (int_mag, frac_bits) = if exp_bits < 1023_u64 {
        (0_u64, bits & 0x7fff_ffff_ffff_ffff_u64)
    } else {
        let exp = u32::try_from(exp_bits - 1023_u64).unwrap_or(0_u32);
        let sig = (1_u64 << 52_u32) | mantissa;
        if exp >= 52_u32 {
            (sig << (exp - 52_u32), 0_u64)
        } else {
            let shift = 52_u32 - exp;
            let mag = sig >> shift;
            let rem = sig & ((1_u64 << shift) - 1_u64);
            if rem == 0_u64 {
                (mag, 0_u64)
            } else {
                let top = rem.ilog2();
                let frac_exp = 1023_u32 - (shift - top);
                let frac_mant = (rem << (52_u32 - top)) & 0x000f_ffff_ffff_ffff_u64;
                (mag, (u64::from(frac_exp) << 52_u32) | frac_mant)
            }
        }
    };
    if frac_bits == 0_u64 {
        let eff_sign = if is_neg {
            NumericSign::Negative
        } else {
            NumericSign::Positive
        };
        return Ok(format_u128_order(u128::from(int_mag), eff_sign));
    }
    let (floor_mag, floor_sign, ord_frac) = if is_neg {
        (
            u128::from(int_mag).saturating_add(1_u128),
            NumericSign::Negative,
            !frac_bits,
        )
    } else {
        (u128::from(int_mag), NumericSign::Positive, frac_bits)
    };
    let mut out = String::with_capacity(51_usize);
    out.push_str(&format_u128_order(floor_mag, floor_sign));
    out.push('.');
    push_hex_bytes(&mut out, ord_frac.to_be_bytes());
    Ok(out)
}

/// Encode a parsed Ruff `Number` with `sign` into a lexicographically sortable order key string.
fn encode_numeric_order(number: &Number, sign: NumericSign) -> Result<String, FactMiss> {
    match number {
        Number::Int(int) => {
            if let Some(value) = int.as_u64() {
                return Ok(format_u128_order(u128::from(value), sign));
            }
            let raw = int.to_string();
            let digits = if raw.starts_with("0x")
                || raw.starts_with("0X")
                || raw.starts_with("0o")
                || raw.starts_with("0O")
                || raw.starts_with("0b")
                || raw.starts_with("0B")
            {
                super::bigint::BigInt::parse_python_digits(&raw)?.to_unsigned_decimal()
            } else if raw.contains('_') {
                let cleaned: String = raw
                    .bytes()
                    .filter(|&byte| byte != b'_')
                    .map(char::from)
                    .collect();
                cleaned.trim_start_matches('0').to_owned()
            } else {
                raw
            };
            encode_bigint_decimal_order(&digits, sign)
        }
        Number::Float(float_val) => {
            if float_val.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            encode_float_order(*float_val, sign)
        }
        Number::Complex { .. } => Err(FactMiss::Inapplicable),
    }
}

/// Lexicographically sortable numeric order key text for Python integer/float/boolean literals
/// (with optional leading unary `+`/`-` signs).
pub(super) fn numeric_order_text(mut node: AnyNodeRef<'_>) -> Result<String, FactMiss> {
    let mut sign = NumericSign::Positive;
    loop {
        if let AnyNodeRef::ExprUnaryOp(unary) = node {
            match unary.op {
                UnaryOp::USub => sign = sign.negate(),
                UnaryOp::UAdd => {}
                UnaryOp::Invert | UnaryOp::Not => return Err(FactMiss::Inapplicable),
            }
            node = AnyNodeRef::from(unary.operand.as_ref());
        } else if let AnyNodeRef::ExprNumberLiteral(lit) = node {
            return encode_numeric_order(&lit.value, sign);
        } else if let AnyNodeRef::ExprBooleanLiteral(lit) = node {
            return Ok(format_u128_order(u128::from(u8::from(lit.value)), sign));
        } else {
            return Err(FactMiss::Inapplicable);
        }
    }
}

/// Lexicographically sortable `SyntaxValue` for `SyntaxProperty::NumericOrder`.
pub(super) fn numeric_order_fact(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    Ok(SyntaxValue::Text(numeric_order_text(node)?.into()))
}
