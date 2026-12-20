//! Tests for `ConstraintsService`.

use super::interface::ConstraintsServicePort;
use super::types::{At, Constraint, ConstraintBytes};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::GoFillScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::DirectiveRow;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
type Input = (&'static [u8], usize);
type Value = Constraint;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("recognizes_go_build_in_header"),
        word: Word::Succeeds,
        input: || (b"//go:build linux\npackage p\n", 0),
        expect: Expect::Value(Constraint::GoBuild),
    },
    Case {
        name: CaseName("recognizes_plus_build_before_blank_line"),
        word: Word::Succeeds,
        input: || (b"// +build linux\n\npackage p\n", 0),
        expect: Expect::Value(Constraint::PlusBuild),
    },
    Case {
        name: CaseName("ignores_plus_build_without_following_blank_line"),
        word: Word::Succeeds,
        input: || (b"// +build linux\npackage p\n", 0),
        expect: Expect::Value(Constraint::Other),
    },
];

fn subject((bytes, at): Input) -> Value {
    super::factory::new(QuietKit, crate::fixtures::contracts::names())
        .constraint(ConstraintBytes(bytes), At(at))
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::fixtures::contracts::names(),
    ));
    let service = super::factory::new(QuietKit, crate::fixtures::contracts::names());
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    for (line, kind, argument) in [
        ("//go:build linux && arm64", "go:build", "linux && arm64"),
        ("//  +build  α,β  ", "+build", "α,β"),
        ("//go:build\u{a0}linux\u{2003}", "go:build", "linux"),
        ("//\u{2003}+build\u{2028}linux", "+build", "linux"),
        ("// ordinary", "", ""),
    ] {
        let found = service.written(ConstraintBytes(line.as_bytes()));
        assert_eq!(<&str>::from(service.kind_of(found)), kind);
        assert_eq!(
            <&str>::from(service.argument(NameText::from(line))),
            argument
        );
    }
}

fn check(service: &impl ConstraintsServicePort) {
    let source =
        b"//go:build linux && arm64\n// +build linux,arm64\n\npackage p\n//go:build ignored\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let comment = |index| reading::position(&tree, Kind::Token(Token::Comment), index);
    let seeded = reading::seeded(["go:build", "linux && arm64", "+build", "linux,arm64", ""]);
    let [modern, expression, legacy, tags, empty] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = GoFillScratch::default();
    let words = reading::words(&mut dictionary, &mut scratch);
    let first = DirectiveRow {
        file: tree.file,
        span: Element::from((tree.table, comment(0))).span,
        kind: modern,
        text: expression,
    };
    let second = DirectiveRow {
        file: tree.file,
        span: Element::from((tree.table, comment(1))).span,
        kind: legacy,
        text: tags,
    };
    assert_eq!(
        service.written(ConstraintBytes(b"// +build linux")),
        Constraint::PlusBuild
    );
    assert_eq!(
        service.constraint(ConstraintBytes(source), At(0)),
        Constraint::GoBuild
    );
    assert_eq!(
        service.kind_of(Constraint::GoBuild),
        NameText::from("go:build")
    );
    assert_eq!(
        service.argument(NameText::from("// +build linux")),
        NameText::from("linux")
    );
    assert_eq!(service.constraint_at(&tree, comment(2)), Constraint::Other);
    assert_eq!(
        service.directive_rows(&tree, &words).collect::<Vec<_>>(),
        [first, second]
    );

    // The current parser stops before an invalid byte. Supply the full comment span to
    // exercise the service contract when a syntax reader retains those bytes.
    let bytes = b"//go:build linux\xff\n";
    let mut parsed = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut parsed, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    let start = Offset::from(0_u32);
    let end = Offset::from(17_u32);
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::File)),
        FieldCode::from(0_u16),
        start,
    );
    out.token(
        syntax_types::kind_bits(Kind::Token(Token::Comment)),
        FieldCode::from(0_u16),
        start,
        end,
    );
    out.leave_node(Offset::from(18_u32));
    let invalid = reading::walked(TreeRead::finished(builder).as_ref(), bytes);
    let at = reading::position(&invalid, Kind::Token(Token::Comment), 0);
    assert_eq!(service.constraint_at(&invalid, at), Constraint::GoBuild);
    let undecodable = DirectiveRow {
        file: invalid.file,
        span: ByteSpan { start, end },
        kind: empty,
        text: empty,
    };
    assert_eq!(
        service.directive_rows(&invalid, &words).collect::<Vec<_>>(),
        [undecodable]
    );
}
