//! Compare top-level function declarations with the provider's decoded function rows.
use super::walk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::fixtures::reading::Cell;
/// For declaration-only fixtures every function node should produce a row.
pub(crate) fn oracle(text: &str, rows: &[Vec<Cell>]) -> Vec<String> {
    let expected = walk::walked(text)
        .into_iter()
        .filter(|(kind, _)| matches!(kind, Kind::Node(Node::FunctionDeclaration)))
        .count();
    if rows.len() == expected {
        Vec::new()
    } else {
        vec![format!(
            "expected {expected} top-level functions, received {}",
            rows.len()
        )]
    }
}
