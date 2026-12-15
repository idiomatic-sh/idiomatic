//! Unit tests for `AuthorService` entry helpers and `kinds!` const conversions.

use super::concepts::builders::interface::Builders as _;
use super::concepts::decoded::interface::Decoded as _;
use super::concepts::decoded::types::{FloatBits, FloatBuffer};
use super::concepts::element_reads::interface::ElementReads as _;
use super::concepts::element_reads::types::Elements;
use super::concepts::files::interface::FilesServicePort as _;
use super::concepts::flow::interface::Flow as _;
use super::concepts::flow::types::FlowEdgeKind;
use super::concepts::keys::interface::Keys as _;
use super::concepts::keys::types::{KeyWordPush, RetainedKeyIndex, ShapeWord};
use super::concepts::names::interface::Names as _;
use super::concepts::notes::interface::Notes as _;
use super::concepts::notes::types::Noted;
use super::concepts::project_context::interface::ProjectContextServicePort as _;
use super::concepts::shapes::types::{PreparedShapes, ShapeExtent, ShapeIndex, ShapeStep};
use super::concepts::symbol_table::interface::SymbolTable as _;
use super::concepts::symbol_table::types::{SymbolText, Symbols};
use super::concepts::targets::interface::Targets as _;
use super::concepts::targets::types::{TargetReach, WrittenTarget};
use super::concepts::trees::interface::Trees as _;
use super::service::{AuthorService, count_to_u16, kind_bits_from_le_bytes};
use super::types::{
    ByteSlice, FilePath, ManifestName, ObservedEntries, ObservedEntryState, PrimaryFileRole,
    SourcePath,
};
use crate::Dictionaries as _;
use crate::{ProjectInputsServicePort as _, Shapes as _, ShapesServicePort as _};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{CellWord, NameText, Offset, Position};
use ryo_tree::tree_read::types::KindBits;

#[test]
fn author_service_composes_all_author_concepts() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let source = ByteSlice::from(&b"ab"[..]);
    {
        let mut builder =
            AuthorService::builders().table_builder(&mut elements, &mut symbols, source);
        let mut tree = AuthorService::trees().lossless(&mut builder, Offset::from(0_u32));
        let mut gap = |_builder: &mut super::concepts::element_reads::types::TableBuilder<'_>,
                       _start: Offset,
                       _end: Offset| {};
        AuthorService::trees().lossless_enter(
            &mut tree,
            KindBits::from(1_u16),
            Offset::from(0_u32),
            &mut gap,
        );
        AuthorService::trees().lossless_token(
            &mut tree,
            KindBits::from(2_u16),
            Offset::from(0_u32),
            Offset::from(2_u32),
            &mut gap,
        );
        AuthorService::trees().lossless_leave(&mut tree, Offset::from(2_u32), &mut gap);
    }
    assert_eq!(
        AuthorService::element_reads().positions(&elements).count(),
        2_usize,
        "lossless tree wrote root and token"
    );
    let token_sym = AuthorService::element_reads().text_at(&elements, Position::from(1_u32));
    assert_eq!(
        AuthorService::symbol_table().text_of(&symbols, source, token_sym),
        SymbolText::Text(NameText::from("ab")),
        "token text round-trips through SymbolTable"
    );

    let start = AuthorService::names().begin_name(&symbols);
    AuthorService::names().push_text(&mut symbols, NameText::from("xy"));
    let _named = AuthorService::names().end_name(&mut symbols, source, start);

    AuthorService::notes().note_word(&mut symbols, CellWord::from(1_u64));
    assert_eq!(
        AuthorService::notes().has_noted_words(&symbols),
        Noted::Words,
        "notes track noted words"
    );

    let mut float_buf = FloatBuffer::default();
    assert_eq!(
        <&str>::from(
            AuthorService::decoded()
                .binary64_text(FloatBits::from(2.0_f64.to_bits()), &mut float_buf)
        ),
        "2.0",
        "decoded formats binary64"
    );
    assert_eq!(
        super::concepts::files::factory::new(instrumentation::Off).primary_role_from_manifests(
            SourcePath::from("pkg/manifest.cfg"),
            [ManifestName::from("manifest.cfg")].into_iter(),
        ),
        PrimaryFileRole::Configuration,
        "files classifies manifest"
    );
    assert_eq!(
        <&str>::from(AuthorService::flow().flow_edge_word(FlowEdgeKind::Normal)),
        "normal",
        "flow maps edge kind"
    );

    let mut keys = RetainedKeyIndex::<Position, ShapeWord>::default();
    assert_eq!(
        AuthorService::keys().push_key_word(&mut keys, ShapeWord::Identifier(Symbol::from(0_u32))),
        KeyWordPush::Pushed,
        "keys accepts shape word"
    );
    let _class = AuthorService::keys().intern_key(&mut keys, Position::from(0_u32));

    let mut shapes = ShapeIndex::default();
    let prepared = crate::factory::new(instrumentation::Off)
        .shapes()
        .prepare_shapes(&shapes, &elements, ShapeExtent::Table, |_, _| {
            ShapeStep::Built
        });
    assert!(
        matches!(prepared, PreparedShapes::Ready(_)),
        "shapes prepares complete tree"
    );
    drop(prepared);
    AuthorService::shapes().clear_shapes(&mut shapes);
    assert_eq!(shapes, ShapeIndex::default());

    let batch = ObservedEntries::new(Vec::new());
    assert_eq!(
        super::concepts::project_context::factory::new(instrumentation::Off)
            .state(&batch, &FilePath::from("a".to_owned())),
        ObservedEntryState::Unknown,
        "empty batch reports Unknown"
    );
    assert_eq!(
        AuthorService::targets().reach_of(WrittenTarget(NameText::from("docs/a.txt"))),
        TargetReach::Inside,
        "relative target reaches inside"
    );
    let _marks = AuthorService::expansion_marks();
}

#[test]
fn const_kind_helpers_round_trip() {
    assert_eq!(
        kind_bits_from_le_bytes(42_u16.to_le_bytes()),
        KindBits::from(42_u16),
        "kind_bits_from_le_bytes constructs matching KindBits"
    );
    assert_eq!(
        count_to_u16(123_usize),
        123_u16,
        "count_to_u16 converts small counts"
    );
}

#[test]
fn fixed_vocabulary_preserves_empty_slot_and_declaration_order_for_both_layers() {
    use ryo_symbols::lookup::{
        interface::LookupServicePort as _,
        types::{TextBytes, TextId, TextLookup},
    };
    let names = [NameText::from("zeta"), NameText::from("alpha")];
    let checked = super::types::CheckedNames::try_from(names.as_slice()).expect("distinct names");
    let dictionaries = ryo_symbols::factory::new(instrumentation::Off);
    let base =
        super::service::FixedVocabulary::new(&dictionaries, &instrumentation::Off).freeze(checked);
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
pub(super) mod completion;
#[cfg(test)]
mod flow_table;
#[cfg(test)]
mod words;

#[cfg(feature = "testing")]
#[test]
fn provider_dictionary_fixture_keeps_file_writes_out_of_the_shared_vocabulary() {
    use crate::{FrozenDictionary, Lookup as _, TextBytes, TextLookup};
    let dictionaries = crate::testing::dictionaries::factory::new(instrumentation::Off);
    let frozen = FrozenDictionary::default();
    let mut file = dictionaries.layer(&frozen);
    let local = TextBytes::from(b"file-local".as_slice());
    let id = dictionaries.intern(&mut file, local);
    assert_eq!(dictionaries.find(&file, local), TextLookup::Found(id));
    assert_eq!(dictionaries.find(&frozen, local), TextLookup::Missing);
}
