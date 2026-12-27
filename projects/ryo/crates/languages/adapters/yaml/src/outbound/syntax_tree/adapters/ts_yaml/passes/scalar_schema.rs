//! YAML 1.2 Core Schema plain-scalar classification, integer parsing, and escape span scanning.

use super::super::constants::{HEX_PREFIX, OCT_PREFIX};
use super::super::schemas;
use super::super::types::{
    BlockScalarInfo, FactMiss, FlatField, FlatKind, FlatYamlNode, NodeFlags, ScalarText, SourceText,
};
use super::facts;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, SiblingEdges};

/// Parse a YAML 1.2 integer scalar (decimal, `0x`, `0o`, optional sign).
pub(super) fn parse_yaml_int(raw: &str) -> Result<i64, FactMiss> {
    if let Some(hex) = raw.strip_prefix(HEX_PREFIX) {
        return i64::from_str_radix(hex, 16_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    if let Some(oct) = raw.strip_prefix(OCT_PREFIX) {
        return i64::from_str_radix(oct, 8_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    raw.parse::<i64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Overflow
    })
}

/// Classify a single-line YAML 1.2 plain scalar slice per YAML 1.2 Core Schema (`schema.core.c`).
#[inline]
pub(super) fn classify_plain_scalar(bytes: &[u8]) -> FlatKind {
    match bytes {
        b"~" | b"null" | b"Null" | b"NULL" => return FlatKind::NullScalar,
        b"true" | b"True" | b"TRUE" | b"false" | b"False" | b"FALSE" => {
            return FlatKind::BooleanScalar;
        }
        b".inf" | b".Inf" | b".INF" | b"+.inf" | b"+.Inf" | b"+.INF" | b"-.inf" | b"-.Inf"
        | b"-.INF" | b".nan" | b".NaN" | b".NAN" => return FlatKind::FloatScalar,
        _ => {}
    }
    let Some(&first) = bytes.first() else {
        return FlatKind::StringScalar;
    };
    if first == b'0' && bytes.len() >= 3_usize {
        if bytes.get(1_usize) == Some(&b'x') {
            let Some(tail) = bytes.get(2_usize..) else {
                return FlatKind::StringScalar;
            };
            return if is_all_hex(tail) == Flag::Raised {
                FlatKind::IntegerScalar
            } else {
                FlatKind::StringScalar
            };
        }
        if bytes.get(1_usize) == Some(&b'o') {
            let Some(tail) = bytes.get(2_usize..) else {
                return FlatKind::StringScalar;
            };
            return if is_all_octal(tail) == Flag::Raised {
                FlatKind::IntegerScalar
            } else {
                FlatKind::StringScalar
            };
        }
    }
    if matches!(first, b'+' | b'-' | b'.' | b'0'..=b'9') {
        return classify_numeric(bytes);
    }
    FlatKind::StringScalar
}

/// Check that `slice` is non-empty and consists solely of ASCII hexadecimal digits.
#[inline]
fn is_all_hex(slice: &[u8]) -> Flag {
    if !slice.is_empty() && slice.iter().all(u8::is_ascii_hexdigit) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check that `slice` is non-empty and consists solely of ASCII octal digits (`0`..=`7`).
#[inline]
fn is_all_octal(slice: &[u8]) -> Flag {
    if !slice.is_empty() && slice.iter().all(|&byte| matches!(byte, b'0'..=b'7')) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// State of the YAML 1.2 Core Schema numeric DFA matching `schema.core.c`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NumState {
    /// Saw optional sign `+`/`-`.
    Sign,
    /// Saw `.` without leading integer digits.
    LeadingDot,
    /// Saw one or more integer digits.
    IntDigits,
    /// Saw `.` after integer digits or digits after `.`.
    FracDigits,
    /// Saw `e` or `E`.
    ExpStart,
    /// Saw exponent sign `+`/`-`.
    ExpSign,
    /// Saw one or more exponent digits.
    ExpDigits,
}

/// Classify a potential decimal integer or floating-point plain scalar matching `schema.core.c`.
fn classify_numeric(bytes: &[u8]) -> FlatKind {
    let mut iter = bytes.iter().copied();
    let Some(first) = iter.next() else {
        return FlatKind::StringScalar;
    };
    let mut state = match first {
        b'+' | b'-' => NumState::Sign,
        b'.' => NumState::LeadingDot,
        b'0'..=b'9' => NumState::IntDigits,
        _ => return FlatKind::StringScalar,
    };
    for byte in iter {
        state = match (state, byte) {
            (NumState::Sign, b'.') => NumState::LeadingDot,
            (NumState::Sign | NumState::IntDigits, b'0'..=b'9') => NumState::IntDigits,
            (NumState::LeadingDot | NumState::FracDigits, b'0'..=b'9')
            | (NumState::IntDigits, b'.') => NumState::FracDigits,
            (NumState::IntDigits | NumState::FracDigits, b'e' | b'E') => NumState::ExpStart,
            (NumState::ExpStart, b'+' | b'-') => NumState::ExpSign,
            (NumState::ExpStart | NumState::ExpSign | NumState::ExpDigits, b'0'..=b'9') => {
                NumState::ExpDigits
            }
            _ => return FlatKind::StringScalar,
        };
    }
    match state {
        NumState::IntDigits => FlatKind::IntegerScalar,
        NumState::FracDigits | NumState::ExpDigits => FlatKind::FloatScalar,
        NumState::Sign | NumState::LeadingDot | NumState::ExpStart | NumState::ExpSign => {
            FlatKind::StringScalar
        }
    }
}

/// Compute sibling boundary edges for child `index` within a sequence of `len` direct siblings.
#[inline]
pub(super) const fn sibling_edges_at(index: usize, len: usize) -> SiblingEdges {
    let has_prev = index > 0_usize;
    let has_next = index.saturating_add(1_usize) < len;
    match (has_prev, has_next) {
        (false, false) => SiblingEdges::Neither,
        (false, true) => SiblingEdges::NoPrev,
        (true, false) => SiblingEdges::NoNext,
        (true, true) => SiblingEdges::Both,
    }
}

/// Cohesive emitter appending `EscapeSequence` child nodes and patching their sibling edges.
struct EscapeEmitter<'a> {
    /// Target flat preorder node buffer.
    nodes: &'a mut Vec<FlatYamlNode>,
}

impl EscapeEmitter<'_> {
    /// Patch sibling edges across newly appended `EscapeSequence` children starting at `first_idx`.
    fn patch_edges(&mut self, first_idx: usize) {
        if let Some(slice) = self.nodes.get_mut(first_idx..) {
            match slice {
                [] => {}
                [sole] => sole.edges = SiblingEdges::Neither,
                [first, rest @ .., last] => {
                    first.edges = SiblingEdges::NoPrev;
                    for mid in rest {
                        mid.edges = SiblingEdges::Both;
                    }
                    last.edges = SiblingEdges::NoNext;
                }
            }
        }
    }
}

/// Append `FlatKind::EscapeSequence` children for all `''` pairs inside a single-quoted scalar.
pub(super) fn push_single_quote_escapes(
    source: &str,
    scalar_start: u32,
    scalar_end: u32,
    nodes: &mut Vec<FlatYamlNode>,
) -> NodeFlags {
    let body_start = schemas::u32_to_usize(scalar_start).saturating_add(1_usize);
    let body_end = schemas::u32_to_usize(scalar_end).saturating_sub(1_usize);
    let Some(body) = source.as_bytes().get(body_start..body_end) else {
        return NodeFlags::Plain;
    };
    if !body.contains(&b'\'') {
        return NodeFlags::Plain;
    }
    let first_child = nodes.len();
    let mut rel = 0_usize;
    while rel.saturating_add(1_usize) < body.len() {
        if body.get(rel) == Some(&b'\'') && body.get(rel.saturating_add(1_usize)) == Some(&b'\'') {
            let esc_start = schemas::usize_to_u32(body_start.saturating_add(rel));
            let esc_end = esc_start.saturating_add(2_u32);
            let idx = schemas::usize_to_u32(nodes.len());
            nodes.push(FlatYamlNode {
                start: esc_start,
                end: esc_end,
                subtree_end: idx.saturating_add(1_u32),
                kind: FlatKind::EscapeSequence,
                field: FlatField::None,
                edges: SiblingEdges::Both,
                flags: NodeFlags::Plain,
            });
            rel = rel.saturating_add(2_usize);
        } else {
            rel = rel.saturating_add(1_usize);
        }
    }
    if nodes.len() == first_child {
        return NodeFlags::Plain;
    }
    EscapeEmitter { nodes }.patch_edges(first_child);
    NodeFlags::Escaped
}

/// Compute the byte length of one YAML 1.2 double-quoted escape starting at `body[rel] == b'\\'`.
#[inline]
fn double_quote_escape_len(body: &[u8], rel: usize) -> usize {
    let Some(&kind) = body.get(rel.saturating_add(1_usize)) else {
        return 1_usize;
    };
    let max_rem = body.len().saturating_sub(rel);
    match kind {
        b'x' => 4_usize.min(max_rem),
        b'u' => 6_usize.min(max_rem),
        b'U' => 10_usize.min(max_rem),
        b'\r' => {
            if body.get(rel.saturating_add(2_usize)) == Some(&b'\n') {
                3_usize.min(max_rem)
            } else {
                2_usize.min(max_rem)
            }
        }
        _ => 2_usize.min(max_rem),
    }
}

/// Append `FlatKind::EscapeSequence` children for all `\` escapes inside a double-quoted scalar.
pub(super) fn push_double_quote_escapes(
    source: &str,
    scalar_start: u32,
    scalar_end: u32,
    nodes: &mut Vec<FlatYamlNode>,
) -> NodeFlags {
    let body_start = schemas::u32_to_usize(scalar_start).saturating_add(1_usize);
    let body_end = schemas::u32_to_usize(scalar_end).saturating_sub(1_usize);
    let Some(body) = source.as_bytes().get(body_start..body_end) else {
        return NodeFlags::Plain;
    };
    if !body.contains(&b'\\') {
        return NodeFlags::Plain;
    }
    let first_child = nodes.len();
    let mut rel = 0_usize;
    while let Some(&byte) = body.get(rel) {
        if byte == b'\\' {
            let esc_len = double_quote_escape_len(body, rel);
            let esc_start = schemas::usize_to_u32(body_start.saturating_add(rel));
            let esc_end = esc_start.saturating_add(schemas::usize_to_u32(esc_len));
            let idx = schemas::usize_to_u32(nodes.len());
            nodes.push(FlatYamlNode {
                start: esc_start,
                end: esc_end,
                subtree_end: idx.saturating_add(1_u32),
                kind: FlatKind::EscapeSequence,
                field: FlatField::None,
                edges: SiblingEdges::Both,
                flags: NodeFlags::Plain,
            });
            rel = rel.saturating_add(esc_len);
        } else {
            rel = rel.saturating_add(1_usize);
        }
    }
    if nodes.len() == first_child {
        return NodeFlags::Plain;
    }
    EscapeEmitter { nodes }.patch_edges(first_child);
    NodeFlags::Escaped
}

/// Locate the byte span `(start, end)` of `needle` inside `source[search_start..search_end]`.
#[inline]
pub(super) fn find_subslice_span(
    source: &str,
    search_start: u32,
    search_end: u32,
    needle: &str,
) -> (u32, u32) {
    let lo = schemas::u32_to_usize(search_start);
    let hi = schemas::u32_to_usize(search_end);
    if let Some(haystack) = source.get(lo..hi)
        && let Some(rel) = haystack.find(needle)
    {
        let start = search_start.saturating_add(schemas::usize_to_u32(rel));
        let end = start.saturating_add(schemas::usize_to_u32(needle.len()));
        return (start, end);
    }
    (search_start, search_start)
}

/// Check whether `source[offset..]` contains only ASCII line breaks or spaces up to EOF.
#[inline]
pub(super) fn tail_is_eof_whitespace(source: &str, offset: u32) -> Flag {
    let start = schemas::u32_to_usize(offset);
    let Some(tail) = source.as_bytes().get(start..) else {
        return Flag::Lowered;
    };
    if !tail.is_empty()
        && tail
            .iter()
            .all(|&byte| matches!(byte, b'\n' | b'\r' | b' '))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Populate and sort `(decoded_key, start_byte, pair_idx)` for all direct pairs of `map_idx`.
pub(super) fn collect_sorted_mapping_entries<'a>(
    nodes: &'a [FlatYamlNode],
    block_scalars: &'a [BlockScalarInfo],
    map_idx: u32,
    subtree_end: u32,
    source: SourceText<'a>,
    out: &mut Vec<(ScalarText<'a>, u32, u32)>,
) {
    let mut child = map_idx.saturating_add(1_u32);
    while child < subtree_end {
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if matches!(
            child_flat.kind,
            FlatKind::BlockMappingPair | FlatKind::FlowPair
        ) {
            let key_text = match schemas::pair_field_child(nodes, child, FlatField::Key) {
                FieldChild::Single(key_node) => {
                    match facts::decode_scalar(nodes, block_scalars, key_node.0, source) {
                        Ok(val) => val,
                        Err(FactMiss::Inapplicable | FactMiss::Overflow) => {
                            ScalarText::Borrowed("")
                        }
                    }
                }
                FieldChild::Absent | FieldChild::Multiple => ScalarText::Borrowed(""),
            };
            out.push((key_text, child_flat.start, child));
        }
        child = child_flat.subtree_end;
    }
    out.sort_unstable_by(|lhs, rhs| {
        lhs.0
            .as_str()
            .cmp(rhs.0.as_str())
            .then_with(|| lhs.1.cmp(&rhs.1))
    });
}
