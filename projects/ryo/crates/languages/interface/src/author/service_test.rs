//! Unit tests for language author entry helpers and `kinds!` const conversions.
use super::concepts::builders::interface::Builders as _;
use super::concepts::decoded::interface::DecodedServicePort as _;
use super::concepts::decoded::types::{FloatBits, FloatBuffer};
use super::concepts::element_reads::interface::ElementReads as _;
use super::concepts::element_reads::types::{Elements, TableBuilder};
use super::concepts::files::interface::FilesServicePort as _;
use super::concepts::flow::interface::FlowServicePort as _;
use super::concepts::flow::types::FlowEdgeKind;
use super::concepts::keys::interface::KeysServicePort as _;
use super::concepts::keys::types::{KeyWordPush, RetainedKeyIndex, ShapeWord};
use super::concepts::names::interface::NamesServicePort as _;
use super::concepts::notes::interface::NotesServicePort as _;
use super::concepts::notes::types::Noted;
use super::concepts::project_context::interface::ProjectContextServicePort as _;
use super::concepts::shapes::types::{PreparedShapes, ShapeExtent, ShapeIndex, ShapeStep};
use super::concepts::symbol_table::interface::SymbolTableServicePort as _;
use super::concepts::symbol_table::types::{SymbolText, Symbols};
use super::concepts::targets::interface::TargetsServicePort as _;
use super::concepts::targets::types::{TargetReach, WrittenTarget};
use super::concepts::trees::interface::Trees as _;
use super::service::{count_to_u16, kind_bits_from_le_bytes};
use super::types::{
    ByteSlice, CheckedNames, FilePath, ManifestName, ObservedEntries, ObservedEntryState,
    PrimaryFileRole, SourcePath,
};
use crate::FrozenDictionary;
use crate::walk::interface::AuthorServicePort;
use crate::{
    BuildersService, Dictionaries as _, ElementReadsService, LosslessTreesService,
    ProjectInputsServicePort as _, ShapeClassesServicePort as _, ShapesServicePort as _,
};
use instrumentation::Off;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::{CellWord, NameText, Offset, Position};
use ryo_tree::tree_read::types::KindBits;

#[test]
fn author_components_share_tree_symbols_and_names() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let source = ByteSlice::from(&b"ab"[..]);
    {
        let mut builder = BuildersService.table_builder(&mut elements, &mut symbols, source);
        let mut tree = LosslessTreesService.lossless(&mut builder, Offset::from(0_u32));
        let mut gap = |_builder: &mut TableBuilder<'_>, _start: Offset, _end: Offset| {};
        LosslessTreesService.lossless_enter(
            &mut tree,
            KindBits::from(1_u16),
            Offset::from(0_u32),
            &mut gap,
        );
        LosslessTreesService.lossless_token(
            &mut tree,
            KindBits::from(2_u16),
            Offset::from(0_u32),
            Offset::from(2_u32),
            &mut gap,
        );
        LosslessTreesService.lossless_leave(&mut tree, Offset::from(2_u32), &mut gap);
    }
    assert_eq!(
        ElementReadsService.positions(&elements).count(),
        2_usize,
        "lossless tree wrote root and token"
    );
    let token_sym = ElementReadsService.text_at(&elements, Position::from(1_u32));
    assert_eq!(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off
        )
        .text_of(&symbols, source, token_sym),
        SymbolText::Text(NameText::from("ab")),
        "token text round-trips through SymbolTable"
    );

    let start = crate::author::concepts::names::factory::new(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        ),
        Off,
    )
    .begin_name(&symbols);
    crate::author::concepts::names::factory::new(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        ),
        Off,
    )
    .push_text(&mut symbols, NameText::from("xy"));
    let _named = crate::author::concepts::names::factory::new(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        ),
        Off,
    )
    .end_name(&mut symbols, source, start);

    crate::author::concepts::notes::factory::new(Off)
        .note_word(&mut symbols, CellWord::from(1_u64));
    assert_eq!(
        crate::author::concepts::notes::factory::new(Off).has_noted_words(&symbols),
        Noted::Words,
        "notes track noted words"
    );

    let mut float_buf = FloatBuffer::default();
    assert_eq!(
        <&str>::from(
            crate::factory::new(Off)
                .decoded()
                .binary64_text(FloatBits::from(2.0_f64.to_bits()), &mut float_buf)
        ),
        "2.0",
        "decoded formats binary64"
    );
    assert_eq!(
        super::concepts::files::factory::new(Off).primary_role_from_manifests(
            SourcePath::from("pkg/manifest.cfg"),
            [ManifestName::from("manifest.cfg")].into_iter(),
        ),
        PrimaryFileRole::Configuration,
        "files classifies manifest"
    );
    assert_eq!(
        <&str>::from(
            crate::author::concepts::flow::factory::new(Off).flow_edge_word(FlowEdgeKind::Normal)
        ),
        "normal",
        "flow maps edge kind"
    );

    let mut keys = RetainedKeyIndex::<Position, ShapeWord>::default();
    assert_eq!(
        crate::author::concepts::keys::factory::new(Off)
            .push_key_word(&mut keys, ShapeWord::Identifier(Symbol::from(0_u32))),
        KeyWordPush::Pushed,
        "keys accepts shape word"
    );
    let _class = crate::author::concepts::keys::factory::new(Off)
        .intern_key(&mut keys, Position::from(0_u32));

    let mut shapes = ShapeIndex::default();
    let prepared = super::concepts::shape_classes::factory::new(
        Off,
        super::concepts::keys::factory::new(Off),
        ElementReadsService,
        |_, _| ShapeStep::Built,
    )
    .prepare_shapes(&shapes, &elements, ShapeExtent::Table);
    assert!(
        matches!(prepared, PreparedShapes::Ready(_)),
        "shapes prepares complete tree"
    );
    drop(prepared);
    crate::factory::new(Off).shapes().clear_shapes(&mut shapes);
    assert_eq!(shapes, ShapeIndex::default());

    let batch = ObservedEntries::new(Vec::new());
    assert_eq!(
        super::concepts::project_context::factory::new(Off)
            .state(&batch, &FilePath::from("a".to_owned())),
        ObservedEntryState::Unknown,
        "empty batch reports Unknown"
    );
    assert_eq!(
        crate::author::concepts::targets::factory::new(Off)
            .reach_of(WrittenTarget(NameText::from("docs/a.txt"))),
        TargetReach::Inside,
        "relative target reaches inside"
    );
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
    let dictionaries = ryo_symbols::factory::new(Off);
    check(&super::factory::new(&dictionaries, &Off));
}

/// Compare actual IDs and spellings independently of snapshot allocation identity.
#[derive(Debug)]
struct ExpectedWords<const N: usize>([&'static str; N]);

impl<const N: usize> PartialEq<ExpectedWords<N>> for FrozenDictionary {
    fn eq(&self, other: &ExpectedWords<N>) -> bool {
        let reader = ryo_symbols::factory::new(Off);
        let words = reader.layer(self);
        u64::from(reader.count(&words)) == u64::try_from(N).expect("small fixture")
            && (0_u32..).zip(other.0).all(|(slot, text)| {
                reader.text(&words, TextId::from(slot)) == TextBytes::from(text.as_bytes())
            })
    }
}

fn check(service: &impl AuthorServicePort) {
    let empty = ExpectedWords([""]);
    assert_eq!(service.freeze(CheckedNames::default()), empty);
    let names = [NameText::from("zeta"), NameText::from("alpha")];
    let checked = CheckedNames::try_from(names.as_slice()).expect("distinct names");
    let dictionaries = ryo_symbols::factory::new(Off);
    let expected = ExpectedWords(["", "zeta", "alpha"]);
    assert_eq!(service.freeze(checked), expected);
    let base = service.freeze(checked);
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
#[path = "../../tests/support/terms/builder.rs"]
pub(crate) mod terms;
#[cfg(test)]
mod words;

#[cfg(feature = "testing")]
#[test]
fn provider_dictionary_fixture_keeps_file_writes_out_of_the_shared_vocabulary() {
    let dictionaries = crate::testing::dictionaries::factory::new(Off);
    let frozen = FrozenDictionary::default();
    let mut file = dictionaries.layer(&frozen);
    let local = TextBytes::from(b"file-local".as_slice());
    let id = dictionaries.intern(&mut file, local);
    assert_eq!(dictionaries.find(&file, local), TextLookup::Found(id));
    assert_eq!(dictionaries.find(&frozen, local), TextLookup::Missing);
}
