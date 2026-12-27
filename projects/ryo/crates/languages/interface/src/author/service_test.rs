//! Unit tests for language author entry helpers and `kinds!` const conversions.

use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::concepts::decoded::interface::DecodedServicePort as _;
use crate::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use crate::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use crate::author::concepts::element_reads::types::{Elements, TableBuilder};
use crate::author::concepts::files::interface::FilesServicePort as _;
use crate::author::concepts::flow::interface::FlowServicePort as _;
use crate::author::concepts::keys::interface::KeysServicePort as _;
use crate::author::concepts::keys::types::{KeyWordPush, RetainedKeyIndex, ShapeWord};
use crate::author::concepts::names::interface::NamesServicePort as _;
use crate::author::concepts::notes::interface::NotesServicePort as _;
use crate::author::concepts::notes::types::Noted;
use crate::author::concepts::project_context::interface::ProjectContextServicePort as _;
use crate::author::concepts::shapes::types::{PreparedShapes, ShapeExtent, ShapeIndex, ShapeStep};
use crate::author::concepts::source_trees::interface::SourceTreesServicePort as _;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::concepts::targets::interface::TargetsServicePort as _;
use crate::author::concepts::targets::types::{TargetReach, WrittenTarget};
use crate::author::schema::CheckedNames;
use crate::walk::concepts::syntax_stream::schema::FlowEdge;

use crate::author::types::{
    ByteSlice, FilePath, InvalidSequences, ManifestName, ObservedEntries, ObservedEntryState,
    PrimaryFileRole, SourcePath, SourceRuns, ValidatedSource,
};
use crate::author::types_test::author_fixture;

use super::interface::AuthorServicePort;
use crate::author::concepts::shape_classes::interface::ShapeClassesServicePort as _;
use crate::author::concepts::shapes::interface::ShapesServicePort as _;
use instrumentation::Off;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::{ByteSpan, CellWord, NameText, Offset, Position};
use ryo_tree::tree_read::types::KindBits;
use std::borrow::Cow;

#[test]
fn author_components_share_tree_symbols_and_names() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let source = ByteSlice::from(&b"ab"[..]);
    {
        let writer = author_fixture::writer(Off);
        let mut builder = writer.table_builder(
            crate::author::concepts::element_reads::types::TableStorage {
                elements: &mut elements,
                symbols: &mut symbols,
            },
            source,
        );

        let gap = |_builder: &mut TableBuilder<'_>, _start: Offset, _end: Offset| {};
        let mut worker = crate::author::concepts::source_trees::factory::new(Off, writer, gap);
        let mut tree = worker.lossless(&mut builder, Offset::from(0_u32));
        worker.lossless_enter(&mut tree, KindBits::from(1_u16), Offset::from(0_u32));
        worker.lossless_token(
            &mut tree,
            KindBits::from(2_u16),
            Offset::from(0_u32),
            Offset::from(2_u32),
        );
        worker.lossless_leave(&mut tree, Offset::from(2_u32));
    }
    assert_eq!(
        author_fixture::reads().positions(&elements).count(),
        2_usize,
        "lossless tree wrote root and token"
    );
    let token_sym = author_fixture::reads().text_at(&elements, Position::from(1_u32));
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, token_sym),
        SymbolText::Text(NameText::from("ab")),
        "token text round-trips through SymbolTable"
    );

    let start = author_fixture::names().begin_name(&symbols);
    author_fixture::names().push_text(&mut symbols, NameText::from("xy"));
    let _named = author_fixture::names().end_name(&mut symbols, source, start);

    crate::author::concepts::notes::factory::new(Off)
        .note_word(&mut symbols, CellWord::from(1_u64));
    assert_eq!(
        crate::author::concepts::notes::factory::new(Off).has_noted_words(&symbols),
        Noted::Words,
        "notes track noted words"
    );

    let mut float_buf = FloatBuffer::empty();
    assert_eq!(
        <&str>::from(
            crate::author::types_test::fixture_inputs::decoded(Off)
                .binary64_text(FloatBits::from(2.0_f64.to_bits()), &mut float_buf)
        ),
        "2.0",
        "decoded formats binary64"
    );
    assert_eq!(
        crate::author::concepts::files::factory::new(Off).primary_role_from_manifests(
            SourcePath::from("pkg/manifest.cfg"),
            [ManifestName::from("manifest.cfg")].into_iter(),
        ),
        PrimaryFileRole::Configuration,
        "files classifies manifest"
    );
    assert_eq!(
        <&str>::from(
            crate::author::concepts::flow::factory::new(Off).flow_edge_word(FlowEdge::Control)
        ),
        "control",
        "flow maps edge kind"
    );

    let mut keys = RetainedKeyIndex::<Position, ShapeWord>::empty();
    assert_eq!(
        crate::author::concepts::keys::factory::new(Off)
            .push_key_word(&mut keys, ShapeWord::Identifier(Symbol::from(0_u32))),
        KeyWordPush::Pushed,
        "keys accepts shape word"
    );
    let _class = crate::author::concepts::keys::factory::new(Off)
        .intern_key(&mut keys, Position::from(0_u32));

    let mut shapes = ShapeIndex::empty();
    let prepared = crate::author::concepts::shape_classes::factory::new(
        Off,
        crate::author::concepts::keys::factory::new(Off),
        author_fixture::reads(),
        |_, _| ShapeStep::Built,
    )
    .prepare_shapes(&shapes, &elements, ShapeExtent::Table);
    assert!(matches!(prepared, PreparedShapes::Ready(_)));
    crate::author::types_test::fixture_inputs::shapes(Off).clear_shapes(&mut shapes);
    assert_eq!(shapes, ShapeIndex::empty());

    let batch = ObservedEntries::from(Vec::new());
    let state = crate::author::concepts::project_context::factory::new(Off)
        .state(&batch, &FilePath::from("a".to_owned()));
    assert_eq!(state, ObservedEntryState::Unknown);
    let reach = crate::author::concepts::targets::factory::new(Off)
        .reach_of(WrittenTarget(NameText::from("docs/a.txt")));
    assert_eq!(reach, TargetReach::Inside);
}

#[test]
fn fixed_vocabulary_preserves_empty_slot_and_declaration_order_for_both_layers() {
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    check(&super::factory::new(dictionaries, Off));
}

/// Compare actual IDs and spellings independently of snapshot allocation identity.
#[derive(Debug)]
struct ExpectedWords<const N: usize>([&'static str; N]);

impl<const N: usize> PartialEq<ExpectedWords<N>> for FrozenDictionary {
    fn eq(&self, other: &ExpectedWords<N>) -> bool {
        let reader = crate::author::types_test::fixture_symbols::new(Off);
        let words = reader.layer(self);
        u64::from(reader.count(&words)) == u64::try_from(N).expect("small fixture")
            && (0_u32..).zip(other.0).all(|(slot, text)| {
                reader.text(&words, TextId::from(slot)) == TextBytes::from(text.as_bytes())
            })
    }
}

fn check(service: &impl AuthorServicePort) {
    let empty = ExpectedWords([""]);
    assert_eq!(service.freeze(CheckedNames::EMPTY).0, empty);
    let names = [NameText::from("zeta"), NameText::from("alpha")];
    let checked = CheckedNames::try_from(names.as_slice()).expect("distinct names");
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let expected = ExpectedWords(["", "zeta", "alpha"]);
    assert_eq!(service.freeze(checked).0, expected);
    let (base, _) = service.freeze(checked);
    for layer in [dictionaries.layer(&base), dictionaries.layer(&base)] {
        assert_eq!(u64::from(dictionaries.count(&layer)), 3);
        for (slot, spelling) in (0_u32..).zip(["", "zeta", "alpha"]) {
            let id = TextId::from(slot);
            let text = TextBytes::from(spelling.as_bytes());
            assert_eq!(dictionaries.text(&layer, id), text);
            assert_eq!(dictionaries.find(&layer, text), TextLookup::Found(id));
        }
    }
}

#[cfg(test)]
pub(crate) mod completion;
#[cfg(test)]
mod flow_table;

#[cfg(test)]
mod words;

#[cfg(feature = "testing")]
#[test]
fn provider_dictionary_fixture_keeps_file_writes_out_of_the_shared_vocabulary() {
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let frozen = FrozenDictionary::empty();
    let mut file = dictionaries.layer(&frozen);
    let local = TextBytes::from(b"file-local".as_slice());
    let id = dictionaries.intern(&mut file, local);
    assert_eq!(dictionaries.find(&file, local), TextLookup::Found(id));
    assert_eq!(dictionaries.find(&frozen, local), TextLookup::Missing);
}

#[test]
fn validated_source_keeps_original_offsets_through_invalid_bytes_and_bom() {
    let raw = ByteSlice::from(&b"\xef\xbb\xbfabc\xff\xce\xbb"[..]);
    let source = ValidatedSource::from(raw);
    let view = ValidatedSource::from(ByteSlice::from(&source));
    assert_eq!(<&str>::from(&view), "\u{feff}abc");
    assert_eq!(ByteSlice::from(&view), raw);
    for (start, end, expected) in [
        (3, 6, SymbolText::Text(NameText::from("abc"))),
        (6, 8, SymbolText::NotUtf8),
        (7, 9, SymbolText::Text(NameText::from("λ"))),
        (7, 8, SymbolText::NotUtf8),
        (9, 10, SymbolText::NoBytes),
    ] {
        assert_eq!(
            SymbolText::from((
                &view,
                ByteSpan {
                    start: start.into(),
                    end: end.into()
                }
            )),
            expected
        );
    }
}

#[test]
fn all_invalid_bytes_need_no_text_runs() {
    let bytes = vec![0xff; 1024 * 1024];
    let source = ValidatedSource::from(ByteSlice::from(bytes.as_slice()));
    assert!(matches!(&source.recovery, SourceRuns::Owned(runs) if runs.capacity() == 0));
    assert!(matches!(&source.widths, Cow::Owned(widths) if widths.capacity() == 0));
    assert_eq!(InvalidSequences::from(&source).count(), bytes.len());
}

#[test]
fn borrowed_recovery_preserves_adjacent_and_trailing_invalid_sequences() {
    let raw = ByteSlice::from(&b"x\xff\xffok\xe2\x82"[..]);
    let checked = ValidatedSource::from(raw);
    let view = ValidatedSource::from(ByteSlice::from(&checked));
    assert_eq!(<&str>::from(&view), "x");
    assert_eq!(
        view.as_ref()
            .iter()
            .map(|run| (run.start, run.text))
            .collect::<Vec<_>>(),
        [(3, "ok")]
    );
    assert!(InvalidSequences::from(&view).eq([1..2, 2..3, 5..7]));
    assert_eq!(
        SymbolText::from((
            &view,
            ByteSpan {
                start: 3.into(),
                end: 5.into()
            }
        )),
        SymbolText::Text(NameText::from("ok"))
    );
}

#[test]
fn malformed_sequences_keep_their_individual_widths_across_text_runs() {
    let raw = ByteSlice::from(&b"\xf0\x90\x80\xffa\xe2\x82\xffb\xff"[..]);
    let source = ValidatedSource::from(raw);
    assert!(InvalidSequences::from(&source).eq([0..3, 3..4, 5..7, 7..8, 9..10]));
}
