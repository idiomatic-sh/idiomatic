//! Unified lexicographically sortable numeric order encoding across Python integers, floats, and booleans.

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, NEG_BIGINT_PREFIX, NEG_INF_KEY, OCT_LOWER,
    OCT_UPPER, POS_BIGINT_PREFIX, POS_INF_KEY,
};
use super::super::types::FactMiss;
use super::facts_bigint::{self, BigIntError, FloatVal, LiteralDigits};
use core::fmt::Write as _;
use ruff_python_ast::{AnyNodeRef, Number, UnaryOp};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::{IntOrderInput, OrderSign, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxFactBytes;

/// Base `10^9` used for stack-allocated big-integer decimal expansion of large binary64 floats.
const DECIMAL_LIMB_BASE: u64 = 1_000_000_000_u64;

/// Maximum base-`10^9` limbs needed to represent `f64::MAX` (`~1.8e308`, at most 309 decimal digits).
const MAX_FLOAT_DECIMAL_LIMBS: usize = 36_usize;

/// Owned lexicographically sortable numeric order key string.
#[derive(Clone, Debug)]
#[repr(transparent)]
struct OrderKeyText(String);

/// Initial byte capacity for [`OrderKeyBuf`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct OrderBufCap(usize);

/// Unsigned integer magnitude encoded into `i0`/`i1` fixed-width hex order keys.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct IntMagnitude(u128);

/// Order-preserving 64-bit fractional bit payload for non-integral finite floats.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct FracOrderBits(u64);

/// Borrowed unsigned base-10 digit slice (`>= 2^64`) for big-integer order encoding.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct DecimalDigitSlice<'a>(&'a str);

/// Owned base-10 digit string produced by [`DecimalLimbs`].
#[derive(Clone, Debug)]
#[repr(transparent)]
struct FloatDecimalDigits(String);

/// Single base-`10^9` unsigned decimal limb inside [`DecimalLimbs`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct DecLimb(u32);

/// Count of active base-`10^9` limbs inside [`DecimalLimbs`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct DecLimbCount(usize);

/// 53-bit IEEE-754 significand seed for [`DecimalLimbs`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct FloatSig53(u64);

/// Bounded power-of-two shift step (`1..=30`) for [`DecimalLimbs::mul_pow2`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Pow2Step(u32);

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

/// Reusable builder for lexicographically sortable numeric order strings.
struct OrderKeyBuf {
    /// Encoded order key text.
    out: OrderKeyText,
}

impl OrderKeyBuf {
    /// Allocate an empty order-key buffer with initial byte capacity.
    fn with_capacity(capacity: OrderBufCap) -> Self {
        Self {
            out: OrderKeyText(String::with_capacity(capacity.0)),
        }
    }

    /// Append a signed `u128` magnitude (`i0`/`i1` + 32 big-endian lowercase hex digits).
    fn push_u128_order(&mut self, magnitude: IntMagnitude, sign: NumericSign) {
        let negative = if sign == NumericSign::Negative {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if let SyntaxValue::Text(key) = SyntaxValue::from(IntOrderInput {
            sign: if negative == Flag::Raised {
                OrderSign::Negative
            } else {
                OrderSign::NonNegative
            },
            magnitude: magnitude.0,
        }) {
            self.out.0.push_str(&key);
        }
    }

    /// Append a `'.'` separator followed by 16 big-endian lowercase hex digits for fractional bits.
    fn push_frac_hex(&mut self, ord_frac: FracOrderBits) {
        self.out.0.push('.');
        for byte in ord_frac.0.to_be_bytes() {
            let hi = (byte >> 4_u8) & 0x0f_u8;
            let lo = byte & 0x0f_u8;
            self.out.0.push(if hi < 10_u8 {
                char::from(b'0' + hi)
            } else {
                char::from(b'a' + (hi - 10_u8))
            });
            self.out.0.push(if lo < 10_u8 {
                char::from(b'0' + lo)
            } else {
                char::from(b'a' + (lo - 10_u8))
            });
        }
    }

    /// Consume the builder into its encoded order key string.
    fn into_key(self) -> OrderKeyText {
        self.out
    }
}

/// Format a `u128` magnitude and sign into a lexicographically sortable integer order key string.
fn format_u128_order(magnitude: IntMagnitude, sign: NumericSign) -> OrderKeyText {
    let mut buf = OrderKeyBuf::with_capacity(OrderBufCap(34_usize));
    buf.push_u128_order(magnitude, sign);
    buf.into_key()
}

/// Encode an unsigned arbitrary-precision decimal digit string (`>= 2^64`) with `sign`
/// into the unified total-order integer domain (`"i/"` for negative, `"i2"` for positive).
fn encode_bigint_decimal_order(
    digits: DecimalDigitSlice<'_>,
    sign: NumericSign,
) -> Result<OrderKeyText, FactMiss> {
    let len = match u32::try_from(digits.0.len()) {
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
        let mut comp = String::with_capacity(digits.0.len() + 10_usize);
        comp.push_str(NEG_BIGINT_PREFIX);
        if write!(comp, "{inv_len:08x}").is_err() {
            return Err(FactMiss::Overflow);
        }
        for byte in digits.0.bytes() {
            comp.push(char::from(b'9'.saturating_sub(byte.saturating_sub(b'0'))));
        }
        Ok(OrderKeyText(comp))
    } else {
        let mut pos = String::with_capacity(digits.0.len() + 10_usize);
        pos.push_str(POS_BIGINT_PREFIX);
        if write!(pos, "{len:08x}").is_err() {
            return Err(FactMiss::Overflow);
        }
        pos.push_str(digits.0);
        Ok(OrderKeyText(pos))
    }
}

/// Stack-allocated base-`10^9` unsigned big integer for expanding large binary64 floats.
struct DecimalLimbs {
    /// Little-endian base-`10^9` limbs.
    limbs: [DecLimb; MAX_FLOAT_DECIMAL_LIMBS],
    /// Count of active limbs.
    len: DecLimbCount,
}

impl DecimalLimbs {
    /// Initialize from a 53-bit IEEE-754 significand (`< 2^53 < 10^16 < (10^9)^2`).
    fn from_sig(sig: FloatSig53) -> Self {
        let mut limbs = [DecLimb(0_u32); MAX_FLOAT_DECIMAL_LIMBS];
        let lo = match u32::try_from(sig.0 % DECIMAL_LIMB_BASE) {
            Ok(val) => val,
            Err(_) => 0_u32,
        };
        let hi = match u32::try_from(sig.0 / DECIMAL_LIMB_BASE) {
            Ok(val) => val,
            Err(_) => 0_u32,
        };
        limbs[0] = DecLimb(lo);
        let len = if hi > 0_u32 {
            limbs[1] = DecLimb(hi);
            DecLimbCount(2_usize)
        } else {
            DecLimbCount(1_usize)
        };
        Self { limbs, len }
    }

    /// Multiply in place by `2^step` (`1 <= step <= 30`).
    ///
    /// Because `step <= 30`, the outgoing carry is strictly below `2^30 < 2 * 10^9`, so at most
    /// two new base-`10^9` limbs are appended per call.
    fn mul_pow2(&mut self, step: Pow2Step) {
        let mut carry = 0_u64;
        for slot in self.limbs.iter_mut().take(self.len.0) {
            let prod = (u64::from(slot.0) << step.0) + carry;
            slot.0 = match u32::try_from(prod % DECIMAL_LIMB_BASE) {
                Ok(val) => val,
                Err(_) => 0_u32,
            };
            carry = prod / DECIMAL_LIMB_BASE;
        }
        if carry > 0_u64 {
            if let Some(slot) = self.limbs.get_mut(self.len.0) {
                slot.0 = match u32::try_from(carry % DECIMAL_LIMB_BASE) {
                    Ok(val) => val,
                    Err(_) => 0_u32,
                };
                self.len = DecLimbCount(self.len.0 + 1_usize);
            }
            let top_carry = carry / DECIMAL_LIMB_BASE;
            if top_carry > 0_u64
                && let Some(slot) = self.limbs.get_mut(self.len.0)
            {
                slot.0 = match u32::try_from(top_carry) {
                    Ok(val) => val,
                    Err(_) => 0_u32,
                };
                self.len = DecLimbCount(self.len.0 + 1_usize);
            }
        }
    }

    /// Format the active base-`10^9` limbs into canonical decimal digits with no leading zeros.
    fn to_digits(&self) -> FloatDecimalDigits {
        let mut digits = String::with_capacity(self.len.0 * 9_usize);
        if let Some(active) = self.limbs.get(..self.len.0)
            && let Some((&top, rest)) = active.split_last()
        {
            if let Err(err) = write!(digits, "{}", top.0) {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
            for &limb in rest.iter().rev() {
                if let Err(err) = write!(digits, "{:09}", limb.0) {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        FloatDecimalDigits(digits)
    }
}

/// Encode a non-NaN IEEE-754 `f64` with `sign` into the same unified total-order domain as integers.
///
/// Exact-integer finite floats of ANY magnitude (including `|x| >= 2^64`) emit the exact same key
/// as the corresponding integer literal (`i0`/`i1` for `|x| < 2^64`, `i/`/`i2` for `|x| >= 2^64`);
/// fractional finite floats append `.` + exact order-preserving 16-hex-digit fractional bits after
/// their exact floor integer key; infinities occupy `"i."` (`-inf`) and `"i3"` (`+inf`).
fn encode_float_order(float_val: FloatVal, sign: NumericSign) -> Result<OrderKeyText, FactMiss> {
    let signed = if sign == NumericSign::Negative {
        -float_val.0
    } else {
        float_val.0
    };
    let bits = signed.to_bits();
    let is_neg = (bits >> 63_u32) != 0_u64;
    let exp_bits = (bits >> 52_u32) & 0x7ff_u64;
    let mantissa = bits & 0x000f_ffff_ffff_ffff_u64;
    if exp_bits == 0_u64 && mantissa == 0_u64 {
        let mut buf = OrderKeyBuf::with_capacity(OrderBufCap(34_usize));
        buf.push_u128_order(IntMagnitude(0_u128), NumericSign::Positive);
        return Ok(buf.into_key());
    }
    if exp_bits == 0x7ff_u64 {
        return Ok(OrderKeyText(if is_neg {
            String::from(NEG_INF_KEY)
        } else {
            String::from(POS_INF_KEY)
        }));
    }
    if exp_bits >= 1087_u64 {
        let sig = FloatSig53((1_u64 << 52_u32) | mantissa);
        let Ok(mut remaining) = u32::try_from(exp_bits.saturating_sub(1075_u64)) else {
            return Err(FactMiss::Overflow);
        };
        let mut decimal = DecimalLimbs::from_sig(sig);
        while remaining > 0_u32 {
            let step = remaining.min(30_u32);
            decimal.mul_pow2(Pow2Step(step));
            remaining -= step;
        }
        let digits = decimal.to_digits();
        let eff_sign = if is_neg {
            NumericSign::Negative
        } else {
            NumericSign::Positive
        };
        return encode_bigint_decimal_order(DecimalDigitSlice(&digits.0), eff_sign);
    }
    let (int_mag, frac_bits) = if exp_bits < 1023_u64 {
        (0_u64, bits & 0x7fff_ffff_ffff_ffff_u64)
    } else {
        let Ok(exp) = u32::try_from(exp_bits - 1023_u64) else {
            return Err(FactMiss::Overflow);
        };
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
        let mut buf = OrderKeyBuf::with_capacity(OrderBufCap(34_usize));
        buf.push_u128_order(IntMagnitude(u128::from(int_mag)), eff_sign);
        return Ok(buf.into_key());
    }
    let (floor_mag, floor_sign, ord_frac) = if is_neg {
        (
            IntMagnitude(u128::from(int_mag).saturating_add(1_u128)),
            NumericSign::Negative,
            FracOrderBits(!frac_bits),
        )
    } else {
        (
            IntMagnitude(u128::from(int_mag)),
            NumericSign::Positive,
            FracOrderBits(frac_bits),
        )
    };
    let mut buf = OrderKeyBuf::with_capacity(OrderBufCap(51_usize));
    buf.push_u128_order(floor_mag, floor_sign);
    buf.push_frac_hex(ord_frac);
    Ok(buf.into_key())
}

/// Resolve `SyntaxProperty::NumericOrder` directly into `SyntaxFactBytes`.
pub(in super::super) fn numeric_order_fact_bytes(node: AnyNodeRef<'_>) -> SyntaxFactBytes<'static> {
    match numeric_order_fact(node) {
        Ok(SyntaxValue::Text(key)) => SyntaxFactBytes::Text(key),
        Ok(
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_),
        )
        | Err(_) => SyntaxFactBytes::Absent,
    }
}

/// Lexicographically sortable `SyntaxValue` for `SyntaxProperty::NumericOrder`
/// (Python integer/float/boolean literals with optional leading unary `+`/`-` signs).
pub(super) fn numeric_order_fact(mut node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut sign = NumericSign::Positive;
    while let AnyNodeRef::ExprUnaryOp(unary) = node {
        match unary.op {
            UnaryOp::USub => sign = sign.negate(),
            UnaryOp::UAdd => {}
            UnaryOp::Invert | UnaryOp::Not => return Err(FactMiss::Inapplicable),
        }
        node = AnyNodeRef::from(unary.operand.as_ref());
    }
    if let AnyNodeRef::ExprBooleanLiteral(lit) = node {
        let key = format_u128_order(IntMagnitude(u128::from(u8::from(lit.value))), sign);
        return Ok(SyntaxValue::Text(key.0.into()));
    }
    let AnyNodeRef::ExprNumberLiteral(lit) = node else {
        return Err(FactMiss::Inapplicable);
    };
    let key = match &lit.value {
        Number::Int(int) => {
            if let Some(value) = int.as_u64() {
                format_u128_order(IntMagnitude(u128::from(value)), sign)
            } else {
                let raw = int.to_string();
                let digits = if raw.starts_with(HEX_LOWER)
                    || raw.starts_with(HEX_UPPER)
                    || raw.starts_with(OCT_LOWER)
                    || raw.starts_with(OCT_UPPER)
                    || raw.starts_with(BIN_LOWER)
                    || raw.starts_with(BIN_UPPER)
                {
                    facts_bigint::parse_python_literal(LiteralDigits(&raw))
                        .map_err(|err| match err {
                            BigIntError::InvalidLiteral | BigIntError::DomainError => {
                                FactMiss::Inapplicable
                            }
                            BigIntError::FloatOverflow | BigIntError::LimitExceeded => {
                                FactMiss::Overflow
                            }
                        })?
                        .to_unsigned_decimal()
                        .0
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
                encode_bigint_decimal_order(DecimalDigitSlice(&digits), sign)?
            }
        }
        Number::Float(float_val) => {
            if float_val.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            encode_float_order(FloatVal(*float_val), sign)?
        }
        Number::Complex { .. } => return Err(FactMiss::Inapplicable),
    };
    Ok(SyntaxValue::Text(key.0.into()))
}
