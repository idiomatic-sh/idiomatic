//! Token demand and lazy policy execution.
use super::interface::SharedFlowServicePort;
use crate::pack_compile::{
    self,
    interface::PackCompileServicePort as _,
    schema::{AnchorProgram, BoundCandidate},
    service_test,
};
use instrumentation::Off;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, SuppressionRequest, SyntaxItem, SyntaxValue,
};
use ryo_language::walk::concepts::{
    syntax_session::interface::SyntaxSessionServicePort,
    syntax_stream::interface::SyntaxStreamServicePort,
    syntax_visit::{interface::SyntaxVisitServicePort, schema::SyntaxNode},
};
use ryo_language::{ByteSpan, SuppressionKind, SyntaxProperty};
use ryo_language::{
    SyntaxAcceptance, TokenDemand,
    author::types::ByteSlice,
    connection::{concepts::vocabulary::types::WalkVocabulary, errors::WalkError},
};
use ryo_plan::pattern_plan::types::MatchValue;

use std::cell::Cell;

struct Grammar(Cell<usize>);
struct Session<'a, S>(&'a mut S);
impl<'a, S> From<(&'a Grammar, &'a mut S)> for Session<'a, S> {
    fn from((_, sink): (&'a Grammar, &'a mut S)) -> Self {
        Self(sink)
    }
}
impl SyntaxStreamServicePort for Grammar {
    type Session<'a, S: SyntaxVisitServicePort + 'a> = Session<'a, S>;
    fn expression_prefix<'a>(&self, source: ByteSlice<'a>) -> impl Iterator<Item = u8> + 'a {
        <&[u8]>::from(source).iter().copied()
    }
    fn fact(&self, _source: ByteSlice<'_>, property: SyntaxProperty) -> SyntaxValue {
        self.0.set(self.0.get() + 1);
        if property == SyntaxProperty::StringDecoded {
            SyntaxValue::Text(String::with_capacity(1024 * 1024))
        } else {
            assert_eq!(property, SyntaxProperty::DecorationItem);
            SyntaxValue::Items(
                vec![SyntaxItem {
                    key: "x".repeat(1024 * 1024).into_boxed_str(),
                    span: ByteSpan {
                        start: 0_u32.into(),
                        end: 1_u32.into(),
                    },
                }]
                .into_boxed_slice(),
            )
        }
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}
impl<S: SyntaxVisitServicePort> SyntaxSessionServicePort for Session<'_, S> {
    fn visit(
        &mut self,
        _source: ByteSlice<'_>,
        demand: TokenDemand,
        _annotations: &mut Vec<ScopedAnnotation>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        assert_eq!(demand, TokenDemand::WithTokens);
        self.0.enter(SyntaxNode {
            id: 0,
            kind: 5,
            tag: 0,
            field: 0,
            ordinal: 0,
            trivia: false,
            significant: 0,
            start: 0,
        });
        self.0.leave(1);
        Ok(SyntaxAcceptance::Accepted)
    }
}

struct Policy<'a>(&'a Cell<usize>);
impl PolicyServicePort for Policy<'_> {
    type Facts = usize;
    fn prepare(&self, source: ByteSlice<'_>, _annotations: &[ScopedAnnotation], facts: &mut usize) {
        self.0.set(self.0.get() + 1);
        *facts = <&[u8]>::from(source).len();
    }
    fn decide(&self, facts: &usize, request: SuppressionRequest<'_>) -> Disposition {
        assert_eq!(*facts, 1);
        assert_eq!(request.kind, SuppressionKind::Attributes);
        if <&str>::from(request.argument) == "omit" {
            Disposition::Suppress
        } else {
            Disposition::Publish
        }
    }
}

#[test]
fn computes_policy_facts_only_once_for_surviving_captures() {
    let plans = [
        "match n: token word where n.text = a; emit n suppress attributes(omit);",
        "match n: token word where n.text = a; emit n suppress attributes(keep);",
    ]
    .map(service_test::lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile");
    let calls = Cell::new(0);
    let policy = Policy(&calls);
    let grammar = Grammar(Cell::new(0));
    let worker = super::factory::new(
        &grammar,
        &policy,
        crate::anchor_match::factory::new(
            crate::anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    check(&worker, &program, &calls);
    assert_eq!(grammar.0.get(), 0);
}
fn check(worker: &impl SharedFlowServicePort, program: &AnchorProgram, calls: &Cell<usize>) {
    assert_eq!(
        worker
            .execute(program, "src/lib.rs".into(), b"b".as_slice().into())
            .expect("visit"),
        []
    );
    assert_eq!(calls.get(), 0);
    let hits = worker
        .execute(program, "src/lib.rs".into(), b"a".as_slice().into())
        .expect("visit");
    assert_eq!(
        hits,
        [BoundCandidate {
            rule: 1,
            id: 0,
            start: 0,
            end: 1
        }]
    );
    assert_eq!(calls.get(), 1);
}

struct PairGrammar;
struct Pairs<'a, S>(&'a mut S);
impl<'a, S> From<(&'a PairGrammar, &'a mut S)> for Pairs<'a, S> {
    fn from((_, sink): (&'a PairGrammar, &'a mut S)) -> Self {
        Self(sink)
    }
}
impl SyntaxStreamServicePort for PairGrammar {
    type Session<'a, S: SyntaxVisitServicePort + 'a> = Pairs<'a, S>;
    fn expression_prefix<'a>(&self, source: ByteSlice<'a>) -> impl Iterator<Item = u8> + 'a {
        <&[u8]>::from(source).iter().copied()
    }
    fn fact(&self, source: ByteSlice<'_>, property: SyntaxProperty) -> SyntaxValue {
        let bytes = <&[u8]>::from(source);
        match (property, bytes) {
            (SyntaxProperty::NumericValue, [value, ..]) => {
                SyntaxValue::Number(i64::from(value - b'0').into())
            }
            (SyntaxProperty::DecorationTarget, b"ab") => SyntaxValue::Text("group".into()),
            (SyntaxProperty::DecorationItem, b"ab") => SyntaxValue::Items(
                vec![SyntaxItem {
                    key: "b".into(),
                    span: ByteSpan {
                        start: 1_u32.into(),
                        end: 2_u32.into(),
                    },
                }]
                .into_boxed_slice(),
            ),
            _ => SyntaxValue::Absent,
        }
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}
impl<S: SyntaxVisitServicePort> SyntaxSessionServicePort for Pairs<'_, S> {
    fn visit(
        &mut self,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _annotations: &mut Vec<ScopedAnnotation>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let node = |id, kind, field, start| SyntaxNode {
            id,
            kind,
            field,
            start,
            tag: 0,
            ordinal: id,
            trivia: false,
            significant: id,
        };
        self.0.enter(node(0, 0, 0, 0));
        for (id, start) in [(1, 0), (5, 5)] {
            self.0.enter(node(id, 1, 1, start));
            self.0.enter(node(id + 1, 2, 1, start));
            self.0.leave(start + 2);
            self.0.enter(node(id + 2, 2, 2, start + 3));
            self.0.leave(start + 4);
            self.0.leave(start + 4);
        }
        self.0.leave(9);
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[test]
fn compares_only_correlated_bindings_then_projects_original_intervals() {
    let plans = [
        r#"match root { has list {member: a: _,inner: b: item} } where strip_prefix(a.text,"_") = b.text and a.end_line + 1 = b.line and b.column = 1; emit gap(a,b);"#,
        r#"match list {member: a: item, inner: b: item} where between(a,b) matches "^ $" and b.start - a.end = 1; emit span(a,b);"#,
        "match list {member: a: item, inner: b: item} where a.text != b.text and b.end >= 4; emit b;",
        "match list {member: a: item, inner: b: item} where a.text = b.text; emit a suppress attributes(omit);",
        r#"match list {member: a: item, inner: b: item} where strip_prefix(a.text,"_") = b.text; emit a;"#,
        "match list {member: a: item, inner: b: item} where a.column = 3 and b.column = 6; emit from_line(a,b);",
        "match list {member: a: item} where a.line = 1; emit through_line(a,a);",
    ].map(service_test::lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile");
    let calls = Cell::new(0);
    let policy = Policy(&calls);
    let worker = super::factory::new(
        &PairGrammar,
        &policy,
        crate::anchor_match::factory::new(
            crate::anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    let hits = worker
        .execute(
            &program,
            "src/lib.rs".into(),
            b"_x\nx _x y".as_slice().into(),
        )
        .expect("visit");
    let ranges: Vec<_> = hits
        .iter()
        .map(|hit| (hit.rule, hit.start, hit.end))
        .collect();
    assert_eq!(
        ranges,
        [
            (0, 2, 3),
            (1, 5, 9),
            (2, 3, 4),
            (2, 8, 9),
            (4, 0, 2),
            (5, 3, 9),
            (6, 0, 3)
        ]
    );
    assert_eq!(calls.get(), 0);
}

#[test]
fn seals_following_and_enclosing_shapes_on_their_own_close() {
    let plans=[
        "match a: item { next b: item }; emit gap(a,b);",
        "match b: item { prev a: item }; emit span(a,b);",
        "match a: item { before b: item where b.text = y }; emit a;",
        "match a: item { after b: item where b.text = _x }; emit a;",
        "match a: item { not exists nearest list {inner: b: item where b.text = x} }; emit a;",
        "match a: item { ancestor root { count(has list) = 2 }, nearest b: list { inner: c: item where c.text = x } }; emit b;",
    ].map(service_test::lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile axes");
    let calls = Cell::new(0);
    let policy = Policy(&calls);
    let worker = super::factory::new(
        &PairGrammar,
        &policy,
        crate::anchor_match::factory::new(
            crate::anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    let hits = worker
        .execute(
            &program,
            "src/lib.rs".into(),
            b"_x\nx _x y".as_slice().into(),
        )
        .expect("visit");
    let ranges: Vec<_> = hits
        .iter()
        .map(|hit| (hit.rule, hit.start, hit.end))
        .collect();
    assert_eq!(
        ranges,
        [
            (0, 2, 3),
            (0, 7, 8),
            (1, 0, 4),
            (1, 5, 9),
            (2, 5, 7),
            (3, 3, 4),
            (3, 8, 9),
            (4, 5, 7),
            (4, 8, 9),
            (5, 0, 4)
        ]
    );
}

#[test]
fn filters_each_witness_before_grouping_interleaved_projections() {
    let plans = [
        "match list { has a: item, has b: item } where max(a.numeric_value) = 1 and a.numeric_value < 2; emit b;",
        "match list { has a: item, has b: item } where max(a.numeric_value) = 1; emit b;",
        "match list { has a: item, has b: item } where a.numeric_value > 1 and max(a.numeric_value) = 2; emit b;",
    ].map(service_test::lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile");
    let calls = Cell::new(0);
    let policy = Policy(&calls);
    let worker = super::factory::new(
        &PairGrammar,
        &policy,
        crate::anchor_match::factory::new(
            crate::anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    for input in ["1  2 2  1", "2  1 1  2"] {
        let hits = worker
            .execute(&program, "unit".into(), input.as_bytes().into())
            .expect("visit");
        assert_eq!(
            hits.iter()
                .map(|hit| (hit.rule, hit.start))
                .collect::<Vec<_>>(),
            [
                (0, 0),
                (0, 3),
                (0, 5),
                (0, 8),
                (2, 0),
                (2, 3),
                (2, 5),
                (2, 8)
            ]
        );
    }
}

#[test]
fn collection_projection_preserves_owner_in_both_condition_orders() {
    let plans = [
        r#"match list {member: a: item} where a.decoration_item = "b" and a.decoration_target = "group"; emit a;"#,
        r#"match list {member: a: item} where a.decoration_item = "b" and max(a.numeric_value) = a.numeric_value; emit a;"#,
        r#"match list {member: a: item} where a.decoration_target = "group" and a.decoration_item = "b"; emit a;"#,
    ].map(service_test::lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile");
    let calls = Cell::new(0);
    let policy = Policy(&calls);
    let worker = super::factory::new(
        &PairGrammar,
        &policy,
        crate::anchor_match::factory::new(
            crate::anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    let hits = worker
        .execute(&program, "unit".into(), b"ab c ab c".as_slice().into())
        .expect("visit");
    assert_eq!(
        hits.iter()
            .map(|hit| (hit.rule, hit.start, hit.end))
            .collect::<Vec<_>>(),
        [
            (0, 1, 2),
            (0, 6, 7),
            (1, 1, 2),
            (1, 6, 7),
            (2, 1, 2),
            (2, 6, 7)
        ]
    );
}

#[test]
fn oversized_strings_and_items_are_read_again_on_the_next_file() {
    for query in [
        r#"match n: token word where n.string_decoded = "a"; emit n;"#,
        r#"match n: token word where n.decoration_item = "a"; emit n;"#,
    ] {
        let program = pack_compile::factory::new(Off)
            .compile(&[service_test::lower(query)])
            .expect("compile");
        let grammar = Grammar(Cell::new(0));
        let calls = Cell::new(0);
        let policy = Policy(&calls);
        let worker = super::factory::new(
            &grammar,
            &policy,
            crate::anchor_match::factory::new(
                crate::anchor_match::concepts::transitions::factory::new(Off),
                Off,
            ),
            Off,
        );
        for file in ["a", "b"] {
            assert_eq!(
                worker
                    .execute(&program, file.into(), b"a".as_slice().into())
                    .expect("visit"),
                []
            );
        }
        assert_eq!(grammar.0.get(), 2, "{query}");
    }
}

#[test]
fn missing_set_operand_rejects_the_projection() {
    let plan = service_test::lower(
        "match n: list { has a: item, has b: item } where same_set(a.text,b.text) = 1; emit n;",
    );
    let mut program = pack_compile::factory::new(Off)
        .compile(&[plan])
        .expect("compile");
    let MatchValue::SameSet(_, right) = &mut program.flows[0].conditions[0].condition.left else {
        panic!("expected set guard")
    };
    *right = 99_usize.into();
    let calls = Cell::new(0);
    let policy = Policy(&calls);
    let worker = super::factory::new(
        &PairGrammar,
        &policy,
        crate::anchor_match::factory::new(
            crate::anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    assert_eq!(
        worker
            .execute(&program, "unit".into(), b"ab c de f".as_slice().into())
            .expect("visit"),
        []
    );
}

#[test]
fn compares_sets_only_within_a_single_projection() {
    let plans = [
        "match n: list { has a: item, has b: item } where same_set(a.text,b.text) = 1; emit n;",
        "match n: list { has a: item, inner: b: item } where same_set(a.text,b.text) = 1; emit n;",
    ]
    .map(service_test::lower);
    let program = pack_compile::factory::new(Off)
        .compile(&plans)
        .expect("compile");
    let calls = Cell::new(0);
    let policy = Policy(&calls);
    let worker = super::factory::new(
        &PairGrammar,
        &policy,
        crate::anchor_match::factory::new(
            crate::anchor_match::concepts::transitions::factory::new(Off),
            Off,
        ),
        Off,
    );
    let hits = worker
        .execute(&program, "unit".into(), b"ab c de f".as_slice().into())
        .expect("visit");
    assert_eq!(
        hits.iter()
            .map(|hit| (hit.rule, hit.start))
            .collect::<Vec<_>>(),
        [(0, 0), (0, 5)]
    );
}
