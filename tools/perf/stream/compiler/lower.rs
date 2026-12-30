//! Offline composition root. Bind all pack clauses to the provider vocabulary.
#![forbid(unsafe_code)]
use instrumentation::Off;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_plan::pattern_plan::{interface::PatternPlanServicePort, types::*};
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName, SyntaxProperty,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use serde_json::{Value, json};
use std::fs::read_to_string;

fn fact(p: MatchProperty) -> &'static str {
    use SyntaxProperty::*;
    match p {
        MatchProperty::Fact(StaticName) => "StaticName",
        MatchProperty::Fact(StringDecoded) => "StringDecoded",
        MatchProperty::Fact(QualifiedName) => "QualifiedName",
        MatchProperty::Fact(ExpressionKey) => "ExpressionKey",
        MatchProperty::Fact(NumericFloat) => "NumericFloat",
        MatchProperty::Fact(NumericDigits) => "NumericDigits",
        MatchProperty::Fact(NumericValue) => "NumericValue",
        MatchProperty::Fact(NumericOrder) => "NumericOrder",
        MatchProperty::Text => "Text",
        _ => panic!("unsupported fact {p:?}"),
    }
}

fn operand(value: &MatchValue) -> Value {
    match value {
        MatchValue::Read(slot, p) => json!({"Read":[slot.0,fact(*p)]}),
        MatchValue::Subtract(a, b) => {
            let (MatchValue::Number(l), MatchValue::Number(r)) = (a.as_ref(), b.as_ref()) else {
                panic!("nonconstant subtraction")
            };
            json!({"Number":i64::from(*l).checked_sub(i64::from(*r)).expect("overflow")})
        }
        MatchValue::Number(n) => json!({"Number":i64::from(*n)}),
        MatchValue::Bytes(s) => json!({"Text":s.as_ref()}),
        MatchValue::ByteSet(v) => json!({"Set":v.iter().map(|w|w.as_ref()).collect::<Vec<_>>()}),
        _ => panic!("unsupported operand {value:?}"),
    }
}

fn condition(c: &MatchCondition) -> Value {
    let (left, prior) = match &c.left {
        MatchValue::PriorCountInFile(arg) => (arg.as_ref(), true),
        value => (value, false),
    };
    let MatchValue::Read(slot, p) = left else {
        panic!("unsupported left operand")
    };
    json!({"slot":slot.0,"prior":prior,"property":fact(*p),"op":format!("{:?}",c.comparison),"rhs":operand(&c.right)})
}

fn local(t: &StructuralTest) -> Value {
    use StructuralFactValue as V;
    let (property, comparison, rhs) = match t {
        StructuralTest::Matches(p) => ("Text", Comparison::Matches, json!({"Text":p.as_ref()})),
        StructuralTest::Excludes(p) => ("Text", Comparison::Excludes, json!({"Text":p.as_ref()})),
        StructuralTest::Source(p) => ("Text", Comparison::Equal, json!({"Text":p.as_ref()})),
        StructuralTest::Fact {
            property,
            comparison,
            value,
        } => {
            let rhs = match value {
                V::Number(n) => json!({"Number":i64::from(*n)}),
                V::Bytes(s) => json!({"Text":s.as_ref()}),
                V::ByteSet(v) => json!({"Set":v.iter().map(|s|s.as_ref()).collect::<Vec<_>>()}),
            };
            (fact(MatchProperty::Fact(*property)), *comparison, rhs)
        }
        StructuralTest::Join {
            other_slot,
            other_prop,
            self_prop,
            comparison,
        } => (
            fact(*self_prop),
            *comparison,
            json!({"Read":[other_slot.0,fact(*other_prop)]}),
        ),
        _ => panic!("unsupported binding test {t:?}"),
    };
    json!({"property":property,"op":format!("{comparison:?}"),"rhs":rhs})
}

fn relation(e: &StructuralEdge, v: &KindVocabulary) -> Value {
    let mut node = shape(&e.target, v);
    node["via"] = match e.navigation {
        Navigation::Field(id) => json!({"Field":v.fields[usize::from(id.0)].as_ref()}),
        other => json!(format!("{other:?}")),
    };
    node["seal"] = match e.seal {
        Seal::Count(n) => json!({"Count":n.0}),
        other => json!(format!("{other:?}")),
    };
    if let EdgeKey::Equal {
        owner,
        sibling,
        property,
    } = e.key
    {
        node["key"] = json!([owner.0, sibling.0, fact(property)]);
    }
    match &e.through {
        EdgePath::Direct => (),
        EdgePath::Outside(kinds) => {
            node["outside"] = json!(
                kinds
                    .iter()
                    .map(|k| v.kinds[usize::from(k.0)].as_ref())
                    .collect::<Vec<_>>()
            )
        }
        other => panic!("unsupported traversal {other:?}"),
    }
    node
}

fn shape(m: &StructuralMatch, v: &KindVocabulary) -> Value {
    assert_eq!(m.line_spatial, LineSpatialFilter::Any);
    assert!(matches!(
        m.element,
        MatchElement::Node | MatchElement::Token
    ));
    let slot = match m.capture {
        CaptureMode::Project => Some(0),
        CaptureMode::Operand(n) | CaptureMode::KeyOnly(n) => Some(n.0),
        CaptureMode::Local => None,
    };
    json!({"kinds":m.kinds.iter().map(|k|v.kinds[usize::from(k.0)].as_ref()).collect::<Vec<_>>(),
           "token":m.element==MatchElement::Token,"slot":slot,
           "tests":m.tests.iter().map(local).collect::<Vec<_>>(),
           "edges":[]})
}

fn nodes(root: &StructuralMatch, v: &KindVocabulary) -> Vec<Value> {
    let mut arena = vec![shape(root, v)];
    let mut pending = vec![root];
    let mut next = 0;
    while next < pending.len() {
        let first = arena.len();
        let parent = pending[next];
        arena.extend(parent.edges.iter().map(|e| relation(e, v)));
        pending.extend(parent.edges.iter().map(|e| &e.target));
        arena[next]["edges"] = json!((first..arena.len()).collect::<Vec<_>>());
        next += 1;
    }
    arena
}

fn lower(c: &MatchClause, v: &KindVocabulary) -> Value {
    let group = match c.extent {
        MatchExtent::Single => None,
        MatchExtent::Keyed(n) => Some(n.0),
        other => panic!("unsupported projection {other:?}"),
    };
    let any = c
        .or_groups
        .iter()
        .map(|or| {
            or.0.iter()
                .map(|arm| arm.iter().map(condition).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    json!({"nodes":nodes(&c.root,v),"group":group,"conditions":c.conditions.iter().map(condition).collect::<Vec<_>>(),"any":any})
}
fn main() {
    let provider = ryo_json::factory::new(Off);
    let walk = provider.grammar();
    let n = walk.node_kinds;
    let vocab = KindVocabulary {
        grammar: walk.grammar,
        roots: walk
            .roots
            .into_iter()
            .map(|v| KindWord::from(String::from(v.0)))
            .collect(),
        language: LanguageName::from("json".to_owned()),
        kinds: walk
            .kinds
            .0
            .into_iter()
            .map(|v| KindWord::from(String::from(v.0)))
            .collect(),
        fields: walk
            .fields
            .0
            .into_iter()
            .map(|v| FieldWord::from(String::from(v.0)))
            .collect(),
        fixed: walk
            .fixed
            .0
            .into_iter()
            .map(|v| FixedName::from(String::from(v.0)))
            .collect(),
    };
    let request = read_to_string(
        std::env::args_os()
            .nth(1)
            .expect("module and rule manifest"),
    )
    .unwrap();
    let mut rows = request.lines();
    let mut lib = PatternLibrary::empty();
    for line in rows.by_ref().take_while(|&x| x != "-") {
        let (key, path) = line.split_once('\t').unwrap();
        lib.0
            .insert(key.into(), read_to_string(path).unwrap().as_str().into());
    }
    let parser = ryo_ryoql::factory::new(ryo_ryoql::query_tokens::factory::new(Off), lib, Off);
    let planner = ryo_plan::factory::new(parser, Off);
    let mut compiled = Vec::with_capacity(rows.clone().count());
    for row in rows {
        let (name, path) = row.split_once('\t').unwrap();
        let src = read_to_string(path).unwrap();
        let plan = planner
            .lower_with_capabilities(src.as_str().into(), &vocab, n, provider.capabilities())
            .unwrap();
        let clauses = std::iter::once(&plan.first)
            .chain(&plan.alternatives)
            .map(|clause| {
                assert_eq!(plan.first.suppression, clause.suppression);
                lower(clause, &vocab)
            })
            .collect::<Vec<_>>();
        let mut rule = json!({"name":name,"clauses":clauses});
        match &plan.first.suppression {
            EmissionPolicy::Unconditional => (),
            EmissionPolicy::Comments {
                rules,
                directive,
                entry,
            } => {
                rule["keys"] = json!(rules.iter().map(|k| k.as_ref()).collect::<Vec<_>>());
                rule["directive"] = json!(directive.as_ref());
                rule["entry"] = json!(entry.as_ref());
            }
            other => panic!("unsupported suppression {other:?}"),
        }
        compiled.push(rule);
    }
    assert!(!compiled.is_empty());
    println!("{}", Value::Array(compiled));
}
