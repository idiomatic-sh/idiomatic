//! Shared inputs for the observable behavior and allocation contracts.
use ryo_operators::compare::types::Function;

/// Authored scalar identities, public names and admissibility for comparison.
pub(crate) const SCALARS: [(Function, &str, bool); 14] = [
    (Function::Camel, "camel", false),
    (Function::Concat, "concat", false),
    (Function::EndsWith, "ends_with", true),
    (Function::FloatTextGreaterOrEqual, "float_text_gte", true),
    (Function::GlobAny, "glob_any", true),
    (Function::IntegerSuccessor, "integer_successor", true),
    (Function::Kebab, "kebab", false),
    (Function::Lower, "lower", false),
    (Function::Matches, "matches", true),
    (Function::NaturalLess, "natural_lt", true),
    (Function::NumericGreaterOrEqual, "numeric_gte", true),
    (Function::Pascal, "pascal", false),
    (Function::Snake, "snake", false),
    (Function::StartsWith, "starts_with", true),
];
