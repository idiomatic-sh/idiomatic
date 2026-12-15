//! Check assignment and literal rows after replacing the string token reader.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures;
use crate::inbound::use_cases::walk::fixtures::Reader;
use ryo_language::{
    Assigns, ByteSlice, Count, Position, Relation, RelationsItem as _, SourcePath, StringLiteral,
};

type Input = &'static str;
type Value = [(usize, usize); 2];
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("file_assignments"),
        word: Word::Succeeds,
        input: || "package p\nvar a, b = `raw`, \"quoted\"\n",
        expect: Expect::Value([(2, 1); 2]),
    },
    Case {
        name: CaseName("short_declarations"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(){ a, b := \"quoted\", `raw` }\n",
        expect: Expect::Value([(2, 1); 2]),
    },
];
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Only recognize raw string literals, so each source has both accepted and rejected strings.
#[derive(Clone)]
struct RawStrings<T>(T);

impl<T: StringTokenServicePort> StringTokenServicePort for RawStrings<T> {
    fn string_token(&self, tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
        self.0.string_token(tree, at).filter(|token| {
            crate::domain::syntax::service::written(tree, *token)
                .0
                .starts_with('`')
        })
    }
}

fn subject(source: Input) -> Value {
    let ordinary = crate::fixtures::contracts::walk();
    let raw = crate::fixtures::contracts::selected(
        crate::domain::language::factory::new,
        |kit| RawStrings(crate::domain::string_token::factory::new(kit)),
        QuietKit,
    );
    let ordinary = Reader::new(
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ordinary,
        ryo_language::testing::trees::factory::new(QuietKit),
    );
    let raw = Reader::new(
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        raw,
        ryo_language::testing::trees::factory::new(QuietKit),
    );
    [
        (Relation::Assigns, Assigns::TYPED_COLUMNS.len()),
        (Relation::StringLiteral, StringLiteral::TYPED_COLUMNS.len()),
    ]
    .map(|(relation, columns)| {
        let request = || fixtures::all_columns(Count::from(columns));
        let path = SourcePath::from("item.go");
        let bytes = ByteSlice::from(source.as_bytes());
        let Ok(all) = ordinary.fill(path, bytes, relation, request()) else {
            panic!("the Go walk must read the source")
        };
        let Ok(filtered) = raw.fill(path, bytes, relation, request()) else {
            panic!("the raw string walk must read the source")
        };
        (usize::from(all.rows), usize::from(filtered.rows))
    })
}
