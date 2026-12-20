//! Classify CSS nodes and stream only decoded rows, in traversal order.
use super::interface::NodesServicePort;
use super::types::{Category, Node, StringRowCandidate};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::StringLiteralRow;
use ryo_language::Symbol;
use ryo_replay::PointProbe;

type Input = Node;
type Value = Category;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("classify_nested_component"),
    word: Word::Succeeds,
    input: || Node::Function,
    expect: Expect::Value(Category::ComponentValue),
}];

fn check(service: &impl NodesServicePort) {
    assert_eq!(service.category(Node::Function), Category::ComponentValue);
    let first = StringLiteralRow {
        occurrence: NodeId::from(3_u64),
        owner: NodeId::from(2_u64),
        value: Symbol::from(7_u32),
        import: Flag::Raised,
        file: FileId::from(1_u32),
        span: ByteSpan {
            start: Offset::from(4_u32),
            end: Offset::from(7_u32),
        },
    };
    let last = StringLiteralRow {
        occurrence: NodeId::from(9_u64),
        ..first
    };
    let expected = vec![first, last];
    let candidates = [
        StringRowCandidate::Row(first),
        StringRowCandidate::Skip,
        StringRowCandidate::Row(last),
    ]
    .into_iter();
    assert_eq!(
        service
            .emit_owned_string_rows(candidates)
            .collect::<Vec<_>>(),
        expected
    );
    check_pulls(first, last);
}

/// The caller may stop at a yield or request exhaustion repeatedly.
fn check_pulls(first: StringLiteralRow, last: StringLiteralRow) {
    let point = PointProbe::new("ryo_css::domain::nodes::service::emit_owned_string_rows");
    let service = super::factory::new(point.worker());
    let items = [
        StringRowCandidate::Row(first),
        StringRowCandidate::Skip,
        StringRowCandidate::Row(last),
    ];
    let mut rows = service.emit_owned_string_rows(items.into_iter());
    assert_eq!(
        point
            .verify_once(|| rows.next())
            .expect("a closed first pull"),
        Some(first)
    );
    assert_eq!(
        point
            .verify_once(|| rows.next())
            .expect("skip the missing row"),
        Some(last)
    );
    assert_eq!(
        point
            .verify_once(|| {
                let end = rows.next();
                assert_eq!(rows.next(), None);
                end
            })
            .expect("one terminal pull"),
        None
    );
    assert_eq!(
        point
            .verify_once(|| service.emit_owned_string_rows(items.into_iter()).next())
            .expect("dropping a partially consumed stream"),
        Some(first)
    );
}

#[test]
fn succeeds() {
    let service = super::factory::new(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(service.category(input)));
}
