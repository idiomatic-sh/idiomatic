//! Restored unit tests for `ShapesService` bottom-up expression-shape indexing.
use super::interface::ShapeClassesServicePort;
use crate::author::concepts::shapes::interface::ShapesServicePort as _;
use crate::author::concepts::{keys, shapes};
use crate::author::types_test::author_fixture;

use crate::author::concepts::builders::interface::BuildersServicePort as _;

use crate::author::concepts::element_reads::interface::ElementReadsServicePort as _;

use crate::author::concepts::element_reads::types::{Elements, TableBuilder};
use crate::author::concepts::expansion_marks::interface::ExpansionMarksServicePort as _;

use crate::author::concepts::keys::types::ShapeWord;
use crate::author::concepts::shapes::types::{
    KeptShapeWords, PreparedShapes, ShapeClass, ShapeExtent, ShapeIndex, ShapeKey, ShapeStep,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_relations::row_writer::types::ReportText;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, Offset, Position};
use ryo_tree::tree_read::types::{FieldCode, Flags, KindBits};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn off(byte: u32) -> Offset {
    Offset::from(byte)
}

fn pos(index: u32) -> Position {
    Position::from(index)
}

fn table(write: impl FnOnce(&mut TableBuilder<'_>)) -> Elements {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"abcdefgh"[..]),
    );
    write(&mut builder);
    elements
}

fn node(
    builder: &mut TableBuilder<'_>,
    kind: u16,
    start: u32,
    end: u32,
    inner: impl FnOnce(&mut TableBuilder<'_>),
) {
    author_fixture::writer(Off).enter_node(builder, KindBits::from(kind), off(start));
    inner(builder);
    author_fixture::writer(Off).leave_node(builder, off(end));
}

fn token(builder: &mut TableBuilder<'_>, start: u32, end: u32) {
    author_fixture::writer(Off).token(builder, KindBits::from(9_u16), off(start), off(end));
}

fn leaf(builder: &mut TableBuilder<'_>, kind: u16, start: u32) {
    node(builder, kind, start, start + 1_u32, |inner| {
        token(inner, start, start + 1_u32);
    });
}

fn kind_and_children(elements: &Elements, at: Position, key: &mut ShapeKey<'_>) -> ShapeStep {
    let kind = author_fixture::reads().kind_at(elements, at);
    shapes::factory::new(Off, keys::factory::new(Off)).push_shape_word(key, ShapeWord::Kind(kind));
    let token_bit = u16::from(Flags::TOKEN);
    for child in author_fixture::reads().children(elements, at) {
        if u16::from(author_fixture::reads().flags_at(elements, child)) & token_bit != 0_u16 {
            continue;
        }
        let ShapeClass::Class(class) =
            shapes::factory::new(Off, keys::factory::new(Off)).child_class(key, child)
        else {
            return ShapeStep::Unbuilt;
        };
        shapes::factory::new(Off, keys::factory::new(Off)).push_shape_word(
            key,
            ShapeWord::Child {
                field: FieldCode::NO_FIELD,
                child: class,
            },
        );
    }
    ShapeStep::Built
}

fn classes_of(elements: &Elements, prepared: &PreparedShapes<'_>) -> String {
    match prepared {
        PreparedShapes::IncompleteSyntax => "IncompleteSyntax".to_owned(),
        PreparedShapes::Partial => "Partial".to_owned(),
        PreparedShapes::Ready(read) => (0_u32..u32::from(author_fixture::reads().end_of(elements)))
            .map(|at| {
                match shapes::factory::new(Off, keys::factory::new(Off))
                    .shape_class_at(read, pos(at))
                {
                    ShapeClass::Class(class) => format!("Class({})", u32::from(class)),
                    ShapeClass::Unclassed => "Unclassed".to_owned(),
                }
            })
            .collect::<Vec<_>>()
            .join(","),
    }
}

fn prepare_classes(
    elements: &Elements,
    extent: ShapeExtent,
    build: impl FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
) -> String {
    let index = ShapeIndex::empty();
    let prepared =
        super::factory::new(Off, keys::factory::new(Off), author_fixture::reads(), build)
            .prepare_shapes(&index, elements, extent);
    classes_of(elements, &prepared)
}

fn prepare_table(
    elements: &Elements,
    build: impl FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
) -> String {
    prepare_classes(elements, ShapeExtent::Table, build)
}

fn built_classes(elements: &Elements) -> String {
    prepare_table(elements, |at, key| kind_and_children(elements, at, key))
}

fn run_unbuilt(offered: &mut Vec<u32>) -> bool {
    let (elements, index) = (twins(), ShapeIndex::empty());
    let prepared = super::factory::new(
        Off,
        keys::factory::new(Off),
        author_fixture::reads(),
        |at, key| {
            offered.push(u32::from(at));
            if at == pos(3_u32) {
                ShapeStep::Unbuilt
            } else {
                kind_and_children(&elements, at, key)
            }
        },
    )
    .prepare_shapes(&index, &elements, ShapeExtent::Table);
    matches!(prepared, PreparedShapes::Partial)
}

fn twins() -> Elements {
    table(|builder| {
        node(builder, 1_u16, 0_u32, 2_u32, |root| {
            leaf(root, 2_u16, 0_u32);
            leaf(root, 2_u16, 1_u32);
        });
    })
}

fn wrapped() -> Elements {
    table(|builder| {
        node(builder, 1_u16, 0_u32, 2_u32, |root| {
            node(root, 3_u16, 0_u32, 1_u32, |wrap| leaf(wrap, 2_u16, 0_u32));
            leaf(root, 2_u16, 1_u32);
        });
    })
}

fn adopted() -> Elements {
    table(|builder| {
        node(builder, 1_u16, 0_u32, 2_u32, |root| {
            token(root, 0_u32, 1_u32);
            token(root, 1_u32, 2_u32);
        });
        author_fixture::marks(Off).adopt(builder, pos(0_u32));
        leaf(builder, 4_u16, 0_u32);
        author_fixture::marks(Off).release(builder);
    })
}

#[test]
fn equal_subtrees_share_one_class() {
    assert_eq!(
        built_classes(&twins()),
        "Class(0),Class(3),Unclassed,Class(3),Unclassed",
        "equal subtrees share one class"
    );
}

#[test]
fn different_words_get_different_classes() {
    let elements = table(|builder| {
        node(builder, 1_u16, 0_u32, 2_u32, |root| {
            node(root, 2_u16, 0_u32, 1_u32, |left| leaf(left, 5_u16, 0_u32));
            node(root, 2_u16, 1_u32, 2_u32, |right| leaf(right, 6_u16, 1_u32));
        });
    });
    assert_eq!(
        built_classes(&elements),
        "Class(0),Class(1),Class(2),Unclassed,Class(4),Class(5),Unclassed",
        "distinct child kinds yield distinct classes"
    );
}

#[test]
fn tokens_are_never_offered_children_first() {
    let (elements, index, mut offered) = (twins(), ShapeIndex::empty(), Vec::new());
    let prepared = super::factory::new(
        Off,
        keys::factory::new(Off),
        author_fixture::reads(),
        |at, key| {
            offered.push(u32::from(at));
            kind_and_children(&elements, at, key)
        },
    )
    .prepare_shapes(&index, &elements, ShapeExtent::Table);
    assert!(
        matches!(prepared, PreparedShapes::Ready(_)),
        "shapes prepare cleanly"
    );
    assert_eq!(
        offered,
        vec![3_u32, 1_u32, 0_u32],
        "only non-token nodes offered"
    );
}

#[test]
fn incomplete_syntax_has_no_classes() {
    let elements = table(|builder| {
        leaf(builder, 2_u16, 0_u32);
        author_fixture::writer(Off).diagnose(
            builder,
            ReportText::from("unclosed"),
            off(0_u32),
            off(1_u32),
        );
    });
    let (index, mut calls) = (ShapeIndex::empty(), 0_u32);
    let prepared = super::factory::new(
        Off,
        keys::factory::new(Off),
        author_fixture::reads(),
        |at, key| {
            calls += 1_u32;
            kind_and_children(&elements, at, key)
        },
    )
    .prepare_shapes(&index, &elements, ShapeExtent::Table);
    assert!(
        matches!(prepared, PreparedShapes::IncompleteSyntax),
        "incomplete syntax answers IncompleteSyntax"
    );
    assert_eq!(calls, 0_u32, "closure is not invoked on incomplete syntax");
}

#[test]
fn an_unbuilt_node_leaves_no_classes() {
    assert!(run_unbuilt(&mut Vec::new()), "unbuilt node yields Partial");
}

#[test]
fn the_walk_continues_after_unbuilt() {
    let mut offered = Vec::new();
    assert!(run_unbuilt(&mut offered), "unbuilt node yields Partial");
    assert_eq!(
        offered,
        vec![3_u32, 1_u32, 0_u32],
        "walk visits remaining nodes"
    );
}

#[test]
fn a_skipped_node_stays_complete() {
    let elements = twins();
    let classes = prepare_table(&elements, |at, key| {
        if at == pos(0_u32) {
            ShapeStep::Skipped
        } else {
            kind_and_children(&elements, at, key)
        }
    });
    assert_eq!(
        classes, "Unclassed,Class(3),Unclassed,Class(3),Unclassed",
        "skipped node stays unclassed"
    );
}

#[test]
fn same_as_takes_the_built_class() {
    let elements = wrapped();
    let classes = prepare_table(&elements, |at, key| {
        if at == pos(1_u32) {
            ShapeStep::SameAs(pos(2_u32))
        } else {
            kind_and_children(&elements, at, key)
        }
    });
    assert_eq!(
        classes, "Class(0),Class(4),Class(4),Unclassed,Class(4),Unclassed",
        "SameAs forwards inner class"
    );
}

#[test]
fn same_as_an_unclassed_node_takes_unclassed() {
    let elements = wrapped();
    let classes = prepare_table(&elements, |at, key| match u32::from(at) {
        1_u32 => ShapeStep::SameAs(pos(2_u32)),
        0_u32 | 2_u32 => ShapeStep::Skipped,
        _ => kind_and_children(&elements, at, key),
    });
    assert_eq!(
        classes, "Unclassed,Unclassed,Unclassed,Unclassed,Class(4),Unclassed",
        "SameAs unclassed stays unclassed"
    );
}

#[test]
fn built_once_until_cleared() {
    let (elements, mut index, mut calls) = (twins(), ShapeIndex::empty(), 0_u32);
    let run = |idx: &ShapeIndex, count: &mut u32| {
        let prepared = super::factory::new(
            Off,
            keys::factory::new(Off),
            author_fixture::reads(),
            |at, key| {
                *count += 1_u32;
                kind_and_children(&elements, at, key)
            },
        )
        .prepare_shapes(idx, &elements, ShapeExtent::Table);
        classes_of(&elements, &prepared)
    };
    let (first, again) = (run(&index, &mut calls), run(&index, &mut calls));
    assert_eq!(calls, 3_u32, "second prepare reuses cached classes");
    shapes::factory::new(Off, keys::factory::new(Off)).clear_shapes(&mut index);
    let rebuilt = run(&index, &mut calls);
    assert_eq!(calls, 6_u32, "clear triggers rebuild on next prepare");
    assert_eq!(first, again, "cached classes match");
    assert_eq!(first, rebuilt, "rebuilt classes match");
}

#[test]
fn clear_and_reprepare_reuses_retained_key_index_buffers() {
    let elements = twins();
    let mut index = ShapeIndex::empty();
    let keys = keys::factory::new(Off);
    let shapes = shapes::factory::new(Off, keys.clone());
    let reads = author_fixture::reads();

    let prepare = |idx: &ShapeIndex| {
        let prepared =
            super::factory::new(Off, keys.clone(), author_fixture::reads(), |at, key| {
                shapes.push_shape_word(key, ShapeWord::Kind(reads.kind_at(&elements, at)));
                for child in reads.children(&elements, at) {
                    if let ShapeClass::Class(rep) = shapes.child_class(key, child) {
                        shapes.push_shape_word(
                            key,
                            ShapeWord::Child {
                                field: FieldCode::NO_FIELD,
                                child: rep,
                            },
                        );
                    }
                }
                ShapeStep::Built
            })
            .prepare_shapes(idx, &elements, ShapeExtent::Table);
        assert!(
            matches!(prepared, PreparedShapes::Ready(_)),
            "shape indexing should succeed"
        );
    };

    prepare(&index);
    let first = index.0.get().expect("first prepare initializes index");
    let classes_ptr = first.classes.as_ptr();
    let words_ptr = first.words.as_ptr();
    let records_ptr = first.records.as_ptr();
    let scratch_ptr = first.scratch.as_ptr();
    let classes_cap = first.classes.capacity();
    let words_cap = first.words.capacity();
    let records_cap = first.records.capacity();
    let buckets_cap = first.buckets.capacity();
    let scratch_cap = first.scratch.capacity();
    assert!(classes_cap > 0_usize);
    assert!(words_cap > 0_usize);
    assert!(records_cap > 0_usize);
    assert!(buckets_cap > 0_usize);
    assert!(scratch_cap > 0_usize);

    shapes.clear_shapes(&mut index);
    assert!(index.0.get().is_none(), "clear empties ShapeIndex");

    prepare(&index);
    let second = index.0.get().expect("second prepare initializes index");
    assert_eq!(second.classes.as_ptr(), classes_ptr);
    assert_eq!(second.words.as_ptr(), words_ptr);
    assert_eq!(second.records.as_ptr(), records_ptr);
    assert_eq!(second.scratch.as_ptr(), scratch_ptr);
    assert_eq!(second.classes.capacity(), classes_cap);
    assert_eq!(second.words.capacity(), words_cap);
    assert_eq!(second.records.capacity(), records_cap);
    assert_eq!(second.buckets.capacity(), buckets_cap);
    assert_eq!(second.scratch.capacity(), scratch_cap);
}

#[test]
fn own_tree_offers_no_added_element() {
    let elements = adopted();
    let check = |extent: ShapeExtent| {
        let mut offered = Vec::new();
        let classes = prepare_classes(&elements, extent, |at, key| {
            offered.push(u32::from(at));
            let kind = author_fixture::reads().kind_at(&elements, at);
            shapes::factory::new(Off, keys::factory::new(Off))
                .push_shape_word(key, ShapeWord::Kind(kind));
            ShapeStep::Built
        });
        (offered, classes)
    };
    let (own_offered, own_classes) = check(ShapeExtent::OwnTree);
    assert_eq!(own_offered, vec![0_u32], "OwnTree skips adopted nodes");
    assert_eq!(
        own_classes, "Class(0),Unclassed,Unclassed,Unclassed,Unclassed",
        "OwnTree leaves adopted unclassed"
    );
    let (table_offered, table_classes) = check(ShapeExtent::Table);
    assert_eq!(
        table_offered,
        vec![3_u32, 0_u32],
        "Table extent includes adopted"
    );
    assert_eq!(
        table_classes, "Class(0),Unclassed,Unclassed,Class(3),Unclassed",
        "Table extent classifies adopted node"
    );
}

#[test]
fn a_rewrite_keeps_the_compacted_prefix() {
    let elements = twins();
    let classes = prepare_table(&elements, |at, key| {
        shapes::factory::new(Off, keys::factory::new(Off))
            .push_shape_word(key, ShapeWord::Literal(Symbol::from(1_u32)));
        shapes::factory::new(Off, keys::factory::new(Off))
            .push_shape_word(key, ShapeWord::Literal(Symbol::from(2_u32)));
        if at == pos(1_u32) {
            shapes::factory::new(Off, keys::factory::new(Off))
                .push_shape_word(key, ShapeWord::Literal(Symbol::from(2_u32)));
            rewrite_shape_words(key, |_words| KeptShapeWords(Count::from(2_usize)));
        }
        ShapeStep::Built
    });
    assert_eq!(
        classes, "Class(3),Class(3),Unclassed,Class(3),Unclassed",
        "compacted key merges with equal prefix"
    );
}

#[test]
fn child_class_reads_a_built_child() {
    let elements = table(|builder| {
        node(builder, 1_u16, 0_u32, 2_u32, |root| {
            node(root, 3_u16, 0_u32, 1_u32, |left| leaf(left, 2_u16, 0_u32));
            node(root, 3_u16, 1_u32, 2_u32, |right| leaf(right, 2_u16, 1_u32));
        });
    });
    assert_eq!(
        built_classes(&elements),
        "Class(0),Class(4),Class(5),Unclassed,Class(4),Class(5),Unclassed",
        "parent keys read built child classes"
    );
}

#[test]
fn two_reads_borrow_at_once() {
    let (elements, index) = (twins(), ShapeIndex::empty());
    let build = |at, key: &mut ShapeKey<'_>| kind_and_children(&elements, at, key);
    let first = super::factory::new(Off, keys::factory::new(Off), author_fixture::reads(), build)
        .prepare_shapes(&index, &elements, ShapeExtent::Table);
    let second = super::factory::new(Off, keys::factory::new(Off), author_fixture::reads(), build)
        .prepare_shapes(&index, &elements, ShapeExtent::Table);
    assert_eq!(
        classes_of(&elements, &first),
        classes_of(&elements, &second),
        "simultaneous borrows match"
    );
}

#[derive(Clone, Default)]
struct ShapeProbe(Arc<AtomicUsize>);
impl Instruments for ShapeProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.shapes.index")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.shapes.index")
        );
        let [count] = counts else {
            panic!("expected one element count")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"elements"));
        assert_eq!(u64::from(count.value), 5);
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

#[test]
fn cold_shape_index_preserves_representatives_and_reuses_the_first_scan() {
    let tree = twins();
    check(
        &mut super::factory::new(
            Off,
            keys::factory::new(Off),
            author_fixture::reads(),
            |at, key| kind_and_children(&tree, at, key),
        ),
        &tree,
    );
    let probe = ShapeProbe::default();

    let mut index = ShapeIndex::empty();
    let elements = twins();
    let mut visited = Vec::new();
    let empty = super::factory::new(
        probe.clone(),
        keys::factory::new(Off),
        author_fixture::reads(),
        |_, _| panic!("empty tree"),
    )
    .prepare_shapes(&index, &Elements::empty(), ShapeExtent::OwnTree);
    assert!(matches!(empty, PreparedShapes::Ready(_)));
    shapes::factory::new(Off, keys::factory::new(Off)).clear_shapes(&mut index);
    for _ in 0_u8..2 {
        let result = super::factory::new(
            probe.clone(),
            keys::factory::new(Off),
            author_fixture::reads(),
            |at, key| {
                visited.push(u32::from(at));
                kind_and_children(&elements, at, key)
            },
        )
        .prepare_shapes(&index, &elements, ShapeExtent::OwnTree);
        assert_eq!(
            classes_of(&elements, &result),
            "Class(0),Class(3),Unclassed,Class(3),Unclassed"
        );
    }
    assert_eq!(visited, [3, 1, 0]);
    assert_eq!(probe.0.load(Ordering::SeqCst), 1);
}

/// Decode the borrowed representatives in fixture order.
#[derive(Debug)]
struct ExpectedClasses<'a>(&'a Elements, &'static str);

impl PartialEq<ExpectedClasses<'_>> for PreparedShapes<'_> {
    fn eq(&self, other: &ExpectedClasses<'_>) -> bool {
        classes_of(other.0, self) == other.1
    }
}

fn check(service: &mut impl ShapeClassesServicePort, elements: &Elements) {
    let index = ShapeIndex::empty();
    let expected = ExpectedClasses(elements, "Class(0),Class(3),Unclassed,Class(3),Unclassed");
    assert_eq!(
        service.prepare_shapes(&index, elements, ShapeExtent::OwnTree),
        expected
    );
}
/// Rewrites the active key's words in place and truncates to the compacted length (test-only).
#[cfg(test)]
fn rewrite_shape_words<Compact>(key: &mut ShapeKey<'_>, compact: Compact)
where
    Compact: FnOnce(&mut [ShapeWord]) -> KeptShapeWords,
{
    let kept = compact(key.index.scratch.as_mut_slice());
    key.index.scratch.truncate(usize::from(kept.0));
}
