//! Behavioral tests for the canonical Rust provider: expression facts, vocabulary, and `PolicyServicePort`.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort as _;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, Disposition, ScopedAnnotation, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, SuppressionKind, SyntaxAcceptance, SyntaxProperty, TokenDemand};

/// Consumer probing a single `SyntaxProperty` at an exact byte span.
struct ExprProbe {
    /// Requested property to inspect.
    property: SyntaxProperty,
    /// Target expression start byte offset.
    target_start: u32,
    /// Target expression end byte offset.
    target_end: u32,
    /// First non-absent fact returned at the target span.
    value: SyntaxValue,
}

/// Bound walk session for `ExprProbe`.
struct ExprWalk<'a, T>(&'a mut ExprProbe, &'a T);

impl TreeConsumerServicePort for ExprProbe {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = ExprWalk<'a, T>
    where
        Self: 'a;
}

impl<'a, T: SyntaxTreeServicePort> From<(&'a mut ExprProbe, &'a T)> for ExprWalk<'a, T> {
    fn from((probe, tree): (&'a mut ExprProbe, &'a T)) -> Self {
        Self(probe, tree)
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ExprWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let Self(probe, tree) = self;
        let mut stack = vec![tree.root()];
        let mut children = Vec::new();
        while let Some(node) = stack.pop() {
            let facts = tree.node(node);
            let start = u32::from(facts.span.start);
            let end = u32::from(facts.span.end);
            if start == probe.target_start && end == probe.target_end {
                let value = tree.fact(node, probe.property)?;
                if value != SyntaxValue::Absent {
                    probe.value = value;
                    return Ok(());
                }
            }
            if start <= probe.target_start && probe.target_end <= end {
                children.clear();
                tree.children(node, &mut children);
                for child in children.iter().rev().copied() {
                    stack.push(child);
                }
            }
        }
        Ok(())
    }
}

/// Open one tree session for `provider`.
fn open_tree_session<'a, P, C>(
    provider: &'a P,
    consumer: &'a mut C,
    storage: &'a mut P::Storage,
) -> P::Session<'a, C>
where
    P: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort + 'a,
{
    P::Session::from((provider, consumer, storage))
}

/// Probe a single `SyntaxProperty` on one wrapped Rust expression.
fn probe_rust_expr_fact(text: &str, property: SyntaxProperty) -> SyntaxValue {
    let worker = crate::factory::new(QuietKit);
    let prefix = "fn _e() { let _ = ";
    let suffix = "; }";
    let wrapped = format!("{prefix}{text}{suffix}");
    let trimmed = text.trim();
    let trim_offset = text.find(trimmed).unwrap_or(0);
    let target_start = u32::try_from(prefix.len() + trim_offset).unwrap_or(0);
    let target_end = u32::try_from(prefix.len() + trim_offset + trimmed.len()).unwrap_or(0);
    let mut probe = ExprProbe {
        property,
        target_start,
        target_end,
        value: SyntaxValue::Absent,
    };
    let mut storage = worker.storage();
    let status = open_tree_session(&worker, &mut probe, &mut storage).open_tree(
        "case.rs".into(),
        wrapped.as_bytes().into(),
        TokenDemand::NodesOnly,
        FlowDemand::Dormant,
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    probe.value
}

/// Scenarios exercised on the canonical Rust walk provider.
#[derive(Clone, Copy)]
enum Scenario {
    /// Expression compatibility across casts, literals, and macro boundaries.
    ExpressionCompatibility,
    /// Expression structure, numeric ordering, and side-effect purity.
    ExpressionStructureAndEffects,
    /// Warning-group policy precedence across allow/expect/warn/deny/forbid.
    WarningsLevelPolicy,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("expression_compatibility_respects_cast_and_macro_boundaries"),
        word: Word::Succeeds,
        input: || Scenario::ExpressionCompatibility,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("expression_structure_and_effects"),
        word: Word::Succeeds,
        input: || Scenario::ExpressionStructureAndEffects,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("warnings_only_controls_warning_levels"),
        word: Word::Succeeds,
        input: || Scenario::WarningsLevelPolicy,
        expect: Expect::Value("ok"),
    },
];

fn verify_expression_compatibility() {
    let key = |text: &str| probe_rust_expr_fact(text, SyntaxProperty::ExpressionKey);
    let same = |lhs: &str, rhs: &str| {
        let (SyntaxValue::Expression(left), SyntaxValue::Expression(right)) = (key(lhs), key(rhs))
        else {
            panic!("missing expression")
        };
        Compatibility::from((&left, &right)) == Compatibility::Compatible
            && Compatibility::from((&right, &left)) == Compatibility::Compatible
    };
    for (left, right, expected) in [
        ("1", "1_u32", true),
        ("0x1", "1", true),
        ("1u8", "1u16", false),
        ("stringify!(1u8)", "stringify!(1u16)", false),
        ("stringify!(1)", "stringify!(0x1)", false),
        ("{ 0.1f32 }", "{ 0.1 }", true),
        ("0.1f32 as f64", "0.1 as f64", false),
        ("(0.1f32) as f64", "(0.1) as f64", false),
        ("f64::from(0.1f32)", "f64::from(0.1)", false),
        ("f64::from(0.1f64)", "f64::from(0.1)", true),
        ("f64::from(-(0.1f32))", "f64::from(-0.1)", false),
        ("(0.1f32).to_bits()", "(0.1).to_bits()", false),
        ("x.method(0.1f32)", "x.method(0.1)", false),
        ("(0.1f32 + 0.2) as f64", "(0.1 + 0.2) as f64", false),
        ("(0.1f32 + 0.2) as f64", "(0.1 + 0.2f32) as f64", true),
        ("i64::from(!0u8)", "i64::from(!0)", false),
        ("i64::from(!0i32)", "i64::from(!0)", true),
        ("(!0u8) as u32", "(!0) as u32", false),
        ("(!0u32) as u32", "(!0) as u32", true),
        ("(!0u32) as u64", "(!0) as u64", false),
        ("(!0i32) as u32", "(!0) as u32", true),
        ("(x + 0.1f32) as f64", "(x + 0.1) as f64", true),
        ("f(x + 0.1f32)", "f(x + 0.1)", true),
        ("(x + 0.1f32).to_bits()", "(x + 0.1).to_bits()", true),
        ("(1 as f64, 0.1f32)", "(1 as f64, 0.1)", true),
        ("m!((1)) + 0.1f32", "m!((1)) + 0.1", true),
        ("obj\x0B.field", "obj.field", true),
        ("x + 0.1f32", "x + 0.1", true),
        ("0.1f32", "0.1f64", false),
    ] {
        assert_eq!(same(left, right), expected, "{left} versus {right}");
    }
}

fn verify_expression_structure_and_effects() {
    let key = |text: &str| probe_rust_expr_fact(text, SyntaxProperty::ExpressionKey);
    let order = |text: &str| {
        let SyntaxValue::FloatOrder { key: value, .. } =
            probe_rust_expr_fact(text, SyntaxProperty::NumericOrder)
        else {
            panic!("missing numeric order for {text}");
        };
        value
    };
    assert!(order("1f64") < order("2.0"), "1f64 must order below 2.0");
    assert_eq!(order("1f32"), order("1.0"), "1f32 must equal 1.0");
    assert_eq!(
        order("16777217f32"),
        order("16777216.0f32"),
        "f32 rounding must match"
    );
    assert_eq!(
        order("1.00000001f32"),
        order("1.0f32"),
        "f32 precision must round"
    );
    assert_ne!(
        order("1.00000001f64"),
        order("1.0f64"),
        "f64 precision must preserve difference"
    );
    assert_ne!(
        key("(a + b) * c"),
        key("a + (b * c)"),
        "operator grouping must affect key"
    );
    assert_ne!(key("1"), SyntaxValue::Absent, "valid int must yield key");
    assert_eq!(
        key("1unknown"),
        SyntaxValue::Absent,
        "invalid int suffix must be absent"
    );
    assert_eq!(
        probe_rust_expr_fact("0.1bad", SyntaxProperty::NumericOrder),
        SyntaxValue::Absent,
        "invalid float suffix must be absent"
    );
    assert_ne!(
        key("1.5"),
        SyntaxValue::Absent,
        "valid float must yield key"
    );
    assert_eq!(key("1.5"), key("1.50"), "equal floats must match");
    assert_eq!(
        key("{ /* note */ a }"),
        key("{ a }"),
        "comments must not affect key"
    );
    for text in [
        "x = 5", "x += 1", "return 2", "break", "continue", "loop {}",
    ] {
        assert_eq!(
            probe_rust_expr_fact(text, SyntaxProperty::ExpressionPure),
            SyntaxValue::Number(0_i64.into()),
            "{text}"
        );
    }
}

fn verify_warnings_policy() {
    let worker = crate::factory::new(QuietKit);
    for (level, expected) in [
        ("allow", Disposition::Suppress),
        ("expect", Disposition::Suppress),
        ("warn", Disposition::Suppress),
        ("deny", Disposition::Publish),
        ("forbid", Disposition::Publish),
    ] {
        let source = format!("#![allow(warnings)]\n#[{level}(clippy::x)] fn f() {{}}");
        let mut facts = Default::default();
        let end = u32::try_from(source.len()).expect("small file");
        let inner = u32::try_from(source.find('\n').expect("two levels")).expect("small file");
        let outer = u32::try_from(source.find(" fn").expect("owner")).expect("small file");
        let annotation = |start: u32, stop: u32| ScopedAnnotation {
            span: ByteSpan {
                start: start.into(),
                end: stop.into(),
            },
            owner: ByteSpan {
                start: start.into(),
                end: end.into(),
            },
        };
        worker.prepare(
            source.as_bytes().into(),
            &[annotation(0, inner), annotation(inner + 1, outer)],
            &mut facts,
        );
        assert_eq!(
            worker.decide(
                &facts,
                SuppressionRequest {
                    kind: SuppressionKind::Attributes,
                    argument: "clippy::x".into(),
                    span: ByteSpan {
                        start: (end - 2).into(),
                        end: end.into(),
                    },
                },
            ),
            expected,
            "{level}"
        );
    }
}

fn subject(given: Input) -> Value {
    match given {
        Scenario::ExpressionCompatibility => verify_expression_compatibility(),
        Scenario::ExpressionStructureAndEffects => verify_expression_structure_and_effects(),
        Scenario::WarningsLevelPolicy => verify_warnings_policy(),
    }
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
