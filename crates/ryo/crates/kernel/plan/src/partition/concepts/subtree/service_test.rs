//! Unit tests for local `subtree-class` verification.

use crate::cases::single_pack;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::subtree::service::{is_local_class, subtree_class_has_node_keys};
use crate::partition::concepts::subtree::types::{ClassCheck, NodeKeys};
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, RuleOrdinal, StepNumber};
use ryo_relations::CatalogService;

#[test]
fn subtree_class_checks_node_keys_and_locality() {
    let query = "let nodes = select id, kind, file, span from \"syntax-tree\";\n\
                 let leaves = select id, text from \"syntax-tree\";\n\
                 let c = subtree-class(from=nodes, relation=\"syntax-child\", labels=nodes, leaves=leaves, label=[\"kind\"], leaf-label=[\"text\"], step=[\"id\"], output=\"cls\", id=\"id\", parent=\"parent\", child=\"child\");\n\
                 let pairs = select l.id as id, l.file as file, l.span as span from c as l join c as r on l.cls = r.cls where l.id != r.id;\n\
                 emit pairs subject \"file\" key(\"span\");";
    let pack = single_pack("r0", query);
    let expanded = ExpansionService::new(Off).expand(ExpandRequest {
        pack: &pack,
        context: &ExpansionAccess {
            catalog: &CatalogService,
            operators: &OperatorCatalogService::new(Off),
        },
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let (idx, subtree) = calls(&expanded.steps)
        .iter()
        .enumerate()
        .find_map(|(pos, call)| {
            if let OperatorCall::SubtreeClass(args) = call {
                Some((pos, args))
            } else {
                None
            }
        })
        .expect("subtree-class step");
    assert_eq!(
        subtree_class_has_node_keys(&expanded.steps, subtree),
        NodeKeys::AllNodes
    );
    let all_local = vec![Locality::Local; calls(&expanded.steps).len()];
    assert_eq!(
        is_local_class(
            &expanded.steps,
            RuleOrdinal::from(0_u32),
            &all_local,
            StepNumber::from(idx),
        ),
        ClassCheck::Local
    );
}
