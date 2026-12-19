//! External author-library contract tests (`tests.tsv:106`).
use crate::recorder::PointLog;
use crate::subject::author::concepts::keys::interface::KeysServicePort as _;
use crate::subject::author::concepts::keys::types::{KeyWordPush, RetainedKeyIndex, ShapeWord};
use crate::subject::author::types::{Bytes, DependencyFingerprint};
use crate::subject::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use instrumentation::Off;
use instrumentation::{Instruments as _, PointName};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Offset, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{FieldCode, KindBits};
use ryo_tree::trees::interface::TreesServicePort as _;

/// Static configuration identity constructed via `ParseConfigurationIdentity::literal`.
const STATIC_CONFIG: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"author-contract-v1");

/// External instrumentation point verified through public `PointName` and `Instruments`.
const AUTHOR_POINT: PointName = instrumentation::point_literal(b"language.walk.syntax");

/// Pushes every `ShapeWord` in `words` onto `index` and verifies each push succeeds.
fn push_shape_words(
    index: &mut RetainedKeyIndex<Position, ShapeWord>,
    words: &[ShapeWord],
    label: &str,
) {
    for &word in words {
        assert_eq!(
            ryo_language::author::concepts::keys::factory::new(Off).push_key_word(index, word),
            KeyWordPush::Pushed,
            "{label}",
        );
    }
}

/// Verifies `RetainedKeyIndex` interning, cross-index agreement, distinct classes, and `clear_keys` reset.
fn verify_retained_keys() {
    let mut first_index = RetainedKeyIndex::<Position, ShapeWord>::default();
    let mut second_index = RetainedKeyIndex::<Position, ShapeWord>::default();
    let shared_words = [
        ShapeWord::Kind(KindBits::from(1_u16)),
        ShapeWord::Child {
            field: FieldCode::from(1_u16),
            child: Position::from(2_u32),
        },
        ShapeWord::Identifier(Symbol::from(7_u32)),
    ];
    let distinct_words = [ShapeWord::Literal(Symbol::from(9_u32))];

    push_shape_words(&mut first_index, &shared_words, "first key word push");
    let first_class = ryo_language::author::concepts::keys::factory::new(Off)
        .intern_key(&mut first_index, Position::from(10_u32));

    push_shape_words(
        &mut first_index,
        &shared_words,
        "repeat first key word push",
    );
    let first_repeat = ryo_language::author::concepts::keys::factory::new(Off)
        .intern_key(&mut first_index, Position::from(25_u32));

    push_shape_words(&mut second_index, &shared_words, "second key word push");
    let second_class = ryo_language::author::concepts::keys::factory::new(Off)
        .intern_key(&mut second_index, Position::from(10_u32));

    push_shape_words(
        &mut second_index,
        &shared_words,
        "repeat second key word push",
    );
    let second_repeat = ryo_language::author::concepts::keys::factory::new(Off)
        .intern_key(&mut second_index, Position::from(25_u32));

    assert_eq!(
        first_class,
        ryo_language::author::concepts::keys::types::InternedKey::Representative(Position::from(
            10_u32
        ))
    );
    assert_eq!(
        first_class, first_repeat,
        "re-interning equal pushed words resolves to the first representative",
    );
    assert_eq!(
        first_class, second_class,
        "equal ShapeWord sequences across two retained keys yield the same class",
    );
    assert_eq!(
        first_repeat, second_repeat,
        "subsequent interning across both retained keys agrees on the representative",
    );

    push_shape_words(&mut first_index, &distinct_words, "distinct word in first");
    let distinct_first = ryo_language::author::concepts::keys::factory::new(Off)
        .intern_key(&mut first_index, Position::from(30_u32));
    assert_eq!(
        distinct_first,
        ryo_language::author::concepts::keys::types::InternedKey::Representative(Position::from(
            30_u32
        ))
    );
    assert_ne!(
        distinct_first, first_class,
        "distinct ShapeWords intern to a distinct class after scratch reset",
    );

    ryo_language::author::concepts::keys::factory::new(Off).clear_keys(&mut second_index);
    push_shape_words(
        &mut second_index,
        &distinct_words,
        "distinct word after clear_keys",
    );
    let distinct_second = ryo_language::author::concepts::keys::factory::new(Off)
        .intern_key(&mut second_index, Position::from(30_u32));
    assert_ne!(
        distinct_second, first_class,
        "cleared index interns a new representative",
    );
    assert_eq!(
        distinct_first, distinct_second,
        "distinct ShapeWords intern consistently across both indices",
    );
    ryo_language::author::concepts::keys::factory::new(Off).clear_keys(&mut first_index);
}

#[test]
fn external_author_contract() {
    assert_eq!(
        <&str>::from(STATIC_CONFIG),
        "author-contract-v1",
        "static ParseConfigurationIdentity::literal preserves exact bytes",
    );

    // Exercise public tree and instrumentation paths as an external author.
    let kit = PointLog::default();
    let start = kit.enter(AUTHOR_POINT);
    let mut tree = crate::fixture_trees::new(Off).empty();
    let writer = tree.writer(4_usize.into());
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    writer.token(
        KindBits::from(2_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    let finished = writer.finished();
    assert_eq!(
        usize::from(finished.element_count()),
        2_usize,
        "tree wrote root and token"
    );
    kit.leave(start, &[]);
    assert_eq!(
        kit.pair(AUTHOR_POINT),
        (1_usize, 1_usize),
        "public point enter/leave balanced"
    );

    verify_retained_keys();

    // Round-trip all 16 DependencyFingerprint bytes using an asymmetric byte pattern.
    let asymmetric: [u8; 16] = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32,
        0x10,
    ];
    let fingerprint = DependencyFingerprint::from(u128::from_le_bytes(asymmetric));
    let round_tripped = u128::from(fingerprint).to_le_bytes();
    assert_eq!(
        round_tripped, asymmetric,
        "DependencyFingerprint preserves all 16 bytes without loss or byte-swapping",
    );

    // Borrow nonempty notes via Bytes::as_slice and recover the original Vec allocation.
    let original = b"author-notes-payload".to_vec();
    let original_ptr = original.as_ptr();
    let original_cap = original.capacity();
    let notes = Bytes::from(original);
    assert_eq!(
        notes.as_ref(),
        b"author-notes-payload",
        "Bytes::as_slice borrows exact nonempty note bytes",
    );
    let recovered = Vec::<u8>::from(notes);
    assert_eq!(
        recovered.as_ptr(),
        original_ptr,
        "Vec::from(Bytes) returns the original heap allocation without copying",
    );
    assert_eq!(
        recovered.capacity(),
        original_cap,
        "original capacity is preserved"
    );
}
