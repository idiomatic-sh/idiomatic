//! Every built-in predicate and writer keeps its public identity.
use crate::scalar_fixtures::SCALARS;
use instrumentation::Off;
use ryo_operators::compare::types::Function;
use ryo_operators::scalar_selection::factory;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use std::collections::BTreeSet;

#[test]
fn native_selection_preserves_the_complete_scalar_vocabulary() {
    let selected = factory::new(Off);
    check(&selected);
    check(&selected.clone());
}

fn check(selection: &impl ScalarSelectionServicePort) {
    let mut seen = BTreeSet::new();
    for (function, spelling, _) in SCALARS {
        assert!(seen.insert(function), "duplicate scalar {spelling}");
        let answer = selection.select(function);
        assert_eq!(answer, function, "{spelling}");
        // A newly exposed operation must also receive a spelling in the public contract.
        let name = match answer {
            Function::Camel => "camel",
            Function::Concat => "concat",
            Function::EndsWith => "ends_with",
            Function::FloatTextGreaterOrEqual => "float_text_gte",
            Function::GlobAny => "glob_any",
            Function::IntegerSuccessor => "integer_successor",
            Function::Kebab => "kebab",
            Function::Lower => "lower",
            Function::Matches => "matches",
            Function::NaturalLess => "natural_lt",
            Function::NumericGreaterOrEqual => "numeric_gte",
            Function::Pascal => "pascal",
            Function::Snake => "snake",
            Function::StartsWith => "starts_with",
        };
        assert_eq!(name, spelling);
    }
}
