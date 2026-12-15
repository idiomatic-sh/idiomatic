//! Tests for `ConstraintsService`.

use super::interface::ConstraintsServicePort;
use super::types::{At, Constraint, ConstraintBytes};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::service::span_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::{position, tree_of, walked};
use ryo_language::NameText;
use ryo_language::{Count, Offset};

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
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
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
    let table = tree_of(source);
    let tree = walked(table.as_ref(), source);
    let comment = |index| position(&tree, Kind::Token(Token::Comment), index);
    let seeded = crate::fixtures::reading::seeded([
        "go:build",
        "linux && arm64",
        "+build",
        "linux,arm64",
        "",
    ]);
    let [modern, expression, legacy, tags, empty] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = crate::domain::file_view::types::GoFillScratch::default();
    let words = crate::fixtures::reading::words(&mut dictionary, &mut scratch);
    let first = ryo_language::DirectiveRow {
        file: tree.file,
        span: span_of(&tree, comment(0)),
        kind: modern,
        text: expression,
    };
    let second = ryo_language::DirectiveRow {
        file: tree.file,
        span: span_of(&tree, comment(1)),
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
    let mut parsed =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let builder = ryo_language::TreeRead::writer(&mut parsed, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut *builder,
    };
    let start = Offset::from(0_u32);
    let end = Offset::from(17_u32);
    out.enter(Kind::Node(Node::File), start);
    out.token(Kind::Token(Token::Comment), start, end, None);
    out.leave(Offset::from(18_u32));
    let invalid = walked(ryo_language::TreeRead::finished(builder).as_ref(), bytes);
    let at = position(&invalid, Kind::Token(Token::Comment), 0);
    assert_eq!(service.constraint_at(&invalid, at), Constraint::GoBuild);
    let undecodable = ryo_language::DirectiveRow {
        file: invalid.file,
        span: ryo_language::ByteSpan { start, end },
        kind: empty,
        text: empty,
    };
    assert_eq!(
        service.directive_rows(&invalid, &words).collect::<Vec<_>>(),
        [undecodable]
    );
}
