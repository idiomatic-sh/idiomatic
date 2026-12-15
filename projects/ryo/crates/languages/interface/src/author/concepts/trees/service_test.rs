//! Unit tests for `LosslessTreesService` lossless gap filling and UTF-8 prefix slicing.
use super::interface::Trees as _;
use super::service::{LosslessTreesService, SourceTextService};
use crate::author::concepts::builders::interface::Builders as _;
use crate::author::concepts::builders::service::BuildersService;
use crate::author::concepts::decoded;
use crate::author::concepts::decoded::interface::DecodedServicePort as _;
use crate::author::concepts::decoded::types::DecodedText;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service::ElementReadsService;
use crate::author::concepts::element_reads::types::{Elements, TableBuilder};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use instrumentation::Off;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_table::table::types::{NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::sync::{Arc, Mutex};

/// Kind for explicit event tokens.
const EVENT: u16 = 1;
/// Kind for gap tokens emitted between events.
const GAP: u16 = 2;
/// Kind for the root node.
const ROOT: u16 = 3;
/// Kind for interior event nodes.
const NODE: u16 = 4;

/// Gap tokenizer writing one `GAP` token across `from..to`.
fn gap(builder: &mut TableBuilder<'_>, from: Offset, to: Offset) {
    BuildersService.token(builder, KindBits::from(GAP), from, to);
}

/// Runs `events` under a root node and formats every child element as `kind:start-end[=decoded]`.
fn written(text: &[u8], events: fn(&mut TableBuilder<'_>)) -> String {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let mut builder =
        BuildersService.table_builder(&mut elements, &mut symbols, ByteSlice::from(text));
    BuildersService.enter_node(&mut builder, KindBits::from(ROOT), Offset::from(0_u32));
    events(&mut builder);
    BuildersService.leave_node(
        &mut builder,
        Offset::from(u32::try_from(text.len()).unwrap_or(u32::MAX)),
    );
    ElementReadsService
        .positions(&elements)
        .skip(1_usize)
        .map(|at| {
            let decoded = match decoded::factory::new(Off).decoded_at(&elements, at) {
                DecodedText::Text(value) => format!("={}", <&str>::from(value)),
                DecodedText::Unrecorded | DecodedText::NotUtf8 => String::new(),
            };
            format!(
                "{}:{}-{}{decoded}",
                u16::from(ElementReadsService.kind_at(&elements, at)),
                u32::from(ElementReadsService.start_at(&elements, at)),
                u32::from(ElementReadsService.end_at(&elements, at)),
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn the_space_between_two_tokens_is_a_gap_token() {
    let actual = written(b"a  b", |builder| {
        let mut tree = LosslessTreesService.lossless(builder, Offset::from(0_u32));
        LosslessTreesService.lossless_token(
            &mut tree,
            KindBits::from(EVENT),
            Offset::from(0_u32),
            Offset::from(1_u32),
            &mut gap,
        );
        LosslessTreesService.lossless_token(
            &mut tree,
            KindBits::from(EVENT),
            Offset::from(3_u32),
            Offset::from(4_u32),
            &mut gap,
        );
        LosslessTreesService.fill_to(&mut tree, Offset::from(4_u32), &mut gap);
    });
    assert_eq!(actual, "1:0-1 2:1-3 1:3-4", "gap fills uncovered bytes");
}

#[test]
fn a_token_that_starts_before_the_last_ends_starts_where_it_ends() {
    let actual = written(b"abc", |builder| {
        let mut tree = LosslessTreesService.lossless(builder, Offset::from(0_u32));
        LosslessTreesService.lossless_token(
            &mut tree,
            KindBits::from(EVENT),
            Offset::from(0_u32),
            Offset::from(2_u32),
            &mut gap,
        );
        LosslessTreesService.lossless_token(
            &mut tree,
            KindBits::from(EVENT),
            Offset::from(1_u32),
            Offset::from(3_u32),
            &mut gap,
        );
    });
    assert_eq!(actual, "1:0-2 1:2-3", "overlapping token clamps start");
}

#[test]
fn a_node_opens_after_the_gap_before_it_and_holds_the_gap_before_its_end() {
    let actual = written(b" [x] ", |builder| {
        let mut tree = LosslessTreesService.lossless(builder, Offset::from(0_u32));
        LosslessTreesService.lossless_enter(
            &mut tree,
            KindBits::from(NODE),
            Offset::from(1_u32),
            &mut gap,
        );
        LosslessTreesService.lossless_token(
            &mut tree,
            KindBits::from(EVENT),
            Offset::from(2_u32),
            Offset::from(3_u32),
            &mut gap,
        );
        LosslessTreesService.lossless_leave(&mut tree, Offset::from(4_u32), &mut gap);
        LosslessTreesService.fill_to(&mut tree, Offset::from(5_u32), &mut gap);
    });
    assert_eq!(
        actual, "2:0-1 4:1-4 2:1-2 1:2-3 2:3-4 2:4-5",
        "leading, interior, and trailing gaps attach to expected parents"
    );
}

#[test]
fn a_decoded_token_keeps_its_text_and_the_text_after_the_last_event_is_a_gap() {
    let actual = written(b"ab", |builder| {
        let mut tree = LosslessTreesService.lossless(builder, Offset::from(0_u32));
        LosslessTreesService.lossless_decoded_token(
            &mut tree,
            KindBits::from(EVENT),
            Offset::from(0_u32),
            Offset::from(1_u32),
            NameText::from("A"),
            &mut gap,
        );
        LosslessTreesService.fill_to(&mut tree, Offset::from(2_u32), &mut gap);
    });
    assert_eq!(
        actual, "1:0-1=A 2:1-2",
        "decoded text and trailing gap match"
    );
}

#[test]
fn a_tree_whose_tokens_start_past_a_mark_has_no_gap_before_them() {
    let actual = written(b"#ab", |builder| {
        let mut tree = LosslessTreesService.lossless(builder, Offset::from(1_u32));
        LosslessTreesService.lossless_token(
            &mut tree,
            KindBits::from(EVENT),
            Offset::from(1_u32),
            Offset::from(3_u32),
            &mut gap,
        );
    });
    assert_eq!(actual, "1:1-3", "initial offset skips leading gap");
}

#[test]
fn text_that_is_utf8_is_read_whole() {
    let readable = LosslessTreesService.readable_text(ByteSlice::from("a\u{e9}b".as_bytes()));
    assert_eq!(
        <&str>::from(readable.0),
        "a\u{e9}b",
        "valid UTF-8 is returned intact"
    );
}

#[test]
fn text_is_read_up_to_its_first_byte_that_is_not_utf8() {
    for source in [
        b"".as_slice(),
        b"\xffabc".as_slice(),
        b"\xe2\x82".as_slice(),
    ] {
        assert_eq!(
            <&str>::from(
                LosslessTreesService
                    .readable_text(ByteSlice::from(source))
                    .0
            ),
            ""
        );
    }
    let readable = LosslessTreesService.readable_text(ByteSlice::from(&b"ab\xffcd"[..]));
    assert_eq!(
        <&str>::from(readable.0),
        "ab",
        "invalid UTF-8 stops at the valid prefix"
    );
}

#[derive(Clone, Default)]
struct SourceProbe(Arc<Mutex<Vec<u64>>>);
impl Instruments for SourceProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.source.prefix")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.source.prefix")
        );
        let [count] = counts else {
            panic!("expected one input length")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"bytes"));
        self.0
            .lock()
            .expect("source probe")
            .push(u64::from(count.value));
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

#[test]
fn source_reader_counts_empty_and_invalid_buffers_and_borrows_the_valid_prefix() {
    let probe = SourceProbe::default();
    let borrowed = SourceTextService::new(&probe);
    let owned = SourceTextService::owned(probe.clone());
    for reader in [borrowed, owned] {
        for (bytes, expected) in [
            (&b""[..], ""),
            ("aπ".as_bytes(), "aπ"),
            (&b"ab\xffcd"[..], "ab"),
            (&b"\xc2"[..], ""),
            (&b"\xffa"[..], ""),
        ] {
            let value = <&str>::from(reader.readable_text(ByteSlice::from(bytes)).0);
            assert_eq!(value, expected);
            if !value.is_empty() {
                assert_eq!(value.as_ptr(), bytes.as_ptr());
            }
        }
    }
    assert_eq!(
        *probe.0.lock().expect("source probe"),
        [0, 3, 5, 1, 2, 0, 3, 5, 1, 2]
    );
}
