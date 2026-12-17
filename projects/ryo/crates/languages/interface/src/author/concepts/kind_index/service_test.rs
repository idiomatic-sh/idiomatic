//! Unit tests for the `kinds!` macro (4 cases) and `index_kinds`.
use super::interface::KindIndexServicePort;
use super::service;
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::types_test::author_fixture;
use ryo_table::table::types::NameText;

use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_table::table::types::{Count, Offset, Position};
use ryo_tree::tree_read::types::KindBits;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Fixture node kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum Node {
    /// Document root.
    Document = 0,
    /// Key-value pair.
    KeyValue = 1,
}

impl Node {
    /// Decodes a `u16` discriminant back into `Node`.
    const fn from_repr(raw: u16) -> Option<Self> {
        match raw {
            0_u16 => Some(Self::Document),
            1_u16 => Some(Self::KeyValue),
            _ => None,
        }
    }
}

impl From<Node> for &'static str {
    fn from(value: Node) -> Self {
        match value {
            Node::Document => "document",
            Node::KeyValue => "key-value",
        }
    }
}

/// Fixture token kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum Token {
    /// Assignment delimiter.
    Equals = 0,
    /// Word token.
    Word = 1,
    /// Whitespace token.
    Space = 2,
}

impl Token {
    /// Decodes a `u16` discriminant back into `Token`.
    const fn from_repr(raw: u16) -> Option<Self> {
        match raw {
            0_u16 => Some(Self::Equals),
            1_u16 => Some(Self::Word),
            2_u16 => Some(Self::Space),
            _ => None,
        }
    }
}

impl From<Token> for &'static str {
    fn from(value: Token) -> Self {
        match value {
            Token::Equals => "equals",
            Token::Word => "word",
            Token::Space => "space",
        }
    }
}

/// Fixture extra kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum Extra {
    /// Syntax error node.
    Error = 0,
}

impl Extra {
    /// Decodes a `u16` discriminant back into `Extra`.
    const fn from_repr(raw: u16) -> Option<Self> {
        match raw {
            0_u16 => Some(Self::Error),
            _ => None,
        }
    }
}

impl From<Extra> for &'static str {
    fn from(value: Extra) -> Self {
        match value {
            Extra::Error => "error",
        }
    }
}

/// Fixture kind enum with extras.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Node variant.
    Node(Node),
    /// Token variant.
    Token(Token),
    /// Extra variant.
    Extra(Extra),
}

/// Fixture kind enum with extras and a further vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nested {
    /// Node variant.
    Node(Node),
    /// Token variant.
    Token(Token),
    /// Extra variant.
    Extra(Extra),
    /// Further vocabulary variant.
    Further(Token),
}

/// Fixture kind enum without extras.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plain {
    /// Node variant.
    Node(Node),
    /// Token variant.
    Token(Token),
}

#[expect(
    clippy::as_conversions,
    clippy::inline_modules,
    reason = "each module scopes one expansion of kinds! and field-less repr(u16) enums cast to u16 in const fn"
)]
mod with_extras {
    use super::{Extra, Kind, Node, Token};

    crate::kinds!(pub(super) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));
}

#[expect(
    clippy::as_conversions,
    clippy::inline_modules,
    reason = "each module scopes one expansion of kinds! and field-less repr(u16) enums cast to u16 in const fn"
)]
mod without_extras {
    use super::{Node, Plain, Token};

    crate::kinds!(@codes pub(super) Plain { Node(Node), Token(Token) } unknown Plain::Token(Token::Space));
}

#[expect(
    clippy::as_conversions,
    clippy::inline_modules,
    reason = "each module scopes one expansion of kinds! and field-less repr(u16) enums cast to u16 in const fn"
)]
mod with_further {
    use super::{Extra, Nested, Node, Token};

    crate::kinds!(pub(super) Nested { Node(Node), Token(Token), Extra(Extra), Further(Token) } unknown Nested::Extra(Extra::Error));
}

#[test]
fn the_nodes_are_numbered_first_then_the_tokens_then_the_extras_and_each_reads_back() {
    const TOKEN: KindBits = with_extras::kind_bits(Kind::Token(Token::Word));
    assert_eq!(u16::from(TOKEN).to_le_bytes(), [3, 0]);
    assert_eq!(with_extras::kinds().count(), 6);
    let actual: Vec<String> = with_extras::kinds()
        .map(|kind| {
            let bits = with_extras::kind_bits(kind);
            assert_eq!(with_extras::kind_of(bits), kind, "kind round-trips");
            format!(
                "{}:{}",
                u16::from(bits),
                <&str>::from(with_extras::kind_name(kind))
            )
        })
        .collect();
    assert_eq!(
        actual.join(" "),
        "0:document 1:key-value 2:equals 3:word 4:space 5:error",
        "numbering with extras matches"
    );
}

#[test]
fn a_language_without_extras_numbers_its_nodes_then_its_tokens() {
    let actual: Vec<String> = without_extras::kinds()
        .map(|kind| {
            let bits = without_extras::kind_bits(kind);
            assert_eq!(
                without_extras::kind_of(bits),
                kind,
                "plain kind round-trips"
            );
            format!(
                "{}:{}",
                u16::from(bits),
                <&str>::from(without_extras::kind_name(kind))
            )
        })
        .collect();
    assert_eq!(
        actual.join(" "),
        "0:document 1:key-value 2:equals 3:word 4:space",
        "numbering without extras matches"
    );
}

#[test]
fn a_further_vocabulary_is_numbered_after_the_extras_and_each_reads_back() {
    let actual: Vec<String> = with_further::kinds()
        .map(|kind| {
            let bits = with_further::kind_bits(kind);
            assert_eq!(with_further::kind_of(bits), kind, "nested kind round-trips");
            format!(
                "{}:{}",
                u16::from(bits),
                <&str>::from(with_further::kind_name(kind))
            )
        })
        .collect();
    assert_eq!(
        actual.join(" "),
        "0:document 1:key-value 2:equals 3:word 4:space 5:error 6:equals 7:word 8:space",
        "further vocabulary follows extras"
    );
    assert_eq!(
        with_further::kind_of(KindBits::from(9_u16)),
        Nested::Extra(Extra::Error),
        "first number past further vocabulary maps to unknown"
    );
}

#[test]
fn a_number_no_kind_has_is_the_unknown_kind() {
    assert_eq!(
        with_extras::kind_of(KindBits::from(6_u16)),
        Kind::Extra(Extra::Error),
        "unknown number with extras returns fallback"
    );
    assert_eq!(
        without_extras::kind_of(KindBits::from(5_u16)),
        Plain::Token(Token::Space),
        "unknown number without extras returns fallback"
    );
}

#[test]
fn index_kinds_groups_positions_by_kind_in_order() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    {
        let mut builder = author_fixture::writer(Off).table_builder(
            &mut elements,
            &mut symbols,
            ByteSlice::from(&b"ab"[..]),
        );
        author_fixture::writer(Off).enter_node(
            &mut builder,
            KindBits::from(2_u16),
            Offset::from(0_u32),
        );
        author_fixture::writer(Off).token(
            &mut builder,
            KindBits::from(1_u16),
            Offset::from(0_u32),
            Offset::from(1_u32),
        );
        author_fixture::writer(Off).token(
            &mut builder,
            KindBits::from(2_u16),
            Offset::from(1_u32),
            Offset::from(2_u32),
        );
        author_fixture::writer(Off).leave_node(&mut builder, Offset::from(2_u32));
    }
    service::index_kinds(&mut elements);
    assert_eq!(
        elements.as_ref().engine.kind_start,
        vec![
            Count::from(0_usize),
            Count::from(0_usize),
            Count::from(1_usize),
            Count::from(3_usize),
        ],
        "kind_start marks cumulative buckets"
    );
    assert_eq!(
        elements.as_ref().engine.kind_order,
        vec![
            Position::from(1_u32),
            Position::from(0_u32),
            Position::from(2_u32),
        ],
        "kind_order groups positions in ascending order within each kind"
    );
}

#[test]
fn vocabulary_batches_preserve_every_kind_in_numeric_order() {
    check(&super::factory::new(Off));
    let kit = Off;
    for (names, expected) in [
        (kind_names(&kit), "document key-value equals word space"),
        (
            with_extras::kind_names(&kit),
            "document key-value equals word space error",
        ),
        (
            with_further::kind_names(&kit),
            "document key-value equals word space error equals word space",
        ),
    ] {
        let actual = names.0.into_iter().map(<&str>::from).collect::<Vec<_>>();
        assert_eq!(actual, expected.split_whitespace().collect::<Vec<_>>());
    }
}

#[derive(Clone, Default)]
struct GrammarProbe(Arc<AtomicUsize>, Arc<Mutex<Vec<PointName>>>);

impl Instruments for GrammarProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        self.1
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(point);
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        self.1
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(start);
    }
    fn measure_leaf<T>(&self, point: Self::Start, operation: impl FnOnce() -> T) -> T {
        self.1
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(point);
        operation()
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
    fn measure_with_counts<T>(
        &self,
        _point: Self::Start,
        _counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        operation()
    }
}

#[test]
fn preparing_vocabulary_does_not_dispatch_a_second_lending_component() {
    let probe = GrammarProbe::default();
    let _names = with_extras::kind_names(&probe);
    assert_eq!(probe.0.load(Ordering::SeqCst), 0);
    let outer = PointName::from(concat!(module_path!(), "::with_extras::kind_names"));
    let inner = PointName::from(
        "ryo_language::author::concepts::kind_index::service::KindIndexService.collect_names",
    );
    assert_eq!(
        *probe.1.lock().unwrap_or_else(PoisonError::into_inner),
        [outer, inner, outer],
        "one selected kind collection inside the provider clock"
    );
}

crate::kinds!(@names pub(super), without_extras);

#[test]
fn split_vocabulary_runs_once_under_the_collecting_module() {
    let probe = GrammarProbe::default();
    let _names = kind_names(&probe);
    let outer = PointName::from(concat!(module_path!(), "::kind_names"));
    let inner = PointName::from(
        "ryo_language::author::concepts::kind_index::service::KindIndexService.collect_names",
    );
    assert_eq!(
        *probe.1.lock().unwrap_or_else(PoisonError::into_inner),
        [outer, inner, outer]
    );
}

fn check(service: &impl KindIndexServicePort) {
    let names = service.collect_names(["root", "leaf", "root"].into_iter().map(NameText::from));
    assert_eq!(names.0, ["root", "leaf", "root"].map(NameText::from));
    assert_eq!(service.collect_names(std::iter::empty()).0.len(), 0);
}
