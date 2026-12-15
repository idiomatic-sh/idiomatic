//! Unit tests for local `subtree-class` verification.
use crate::cases::{LogEvent, TestEventLog, count_enters};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::service as expansion;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::subtree::interface::SubtreeServicePort;
use crate::partition::concepts::subtree::service::subtree_class_has_node_keys;
use crate::partition::concepts::subtree::types::{ClassCheck, NodeKeys};
use crate::{cases, lower_fixture};
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, OperatorItems, RuleOrdinal, StepNumber};
use ryo_relations::CatalogService;

#[test]
fn subtree_class_checks_node_keys_and_locality() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::subtree::service::is_local_class";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(log.clone()));
    let enter = LogEvent::Enter(point.to_owned());
    let leave = LogEvent::Leave {
        point: point.to_owned(),
        counts: Vec::new(),
    };
    cases::check_events(&log.events(), &[enter.clone(), leave.clone(), enter, leave]);
}

fn check(service: &impl SubtreeServicePort) {
    let query = "let nodes = select id, kind, file, span from \"syntax-tree\";\n\
                 let leaves = select id, text from \"syntax-tree\";\n\
                 let c = subtree-class(from=nodes, relation=\"syntax-child\", labels=nodes, leaves=leaves, label=[\"kind\"], leaf-label=[\"text\"], step=[\"id\"], output=\"cls\", id=\"id\", parent=\"parent\", child=\"child\");\n\
                 let pairs = select l.id as id, l.file as file, l.span as span from c as l join c as r on l.cls = r.cls where l.id != r.id;\n\
                 emit pairs subject \"file\" key(\"span\");";
    let pack = lower_fixture::single_pack("r0", query);
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let (idx, subtree) = expansion::calls(&expanded.steps)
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
    let all_local = vec![Locality::Local; crate::expansion::service::calls(&expanded.steps).len()];
    assert_eq!(
        service.is_local_class(
            &expanded.steps,
            RuleOrdinal::from(0_u32),
            &all_local,
            StepNumber::from(idx),
        ),
        ClassCheck::Local
    );
    let mut wide_reader = all_local;
    *wide_reader.last_mut().expect("reader") = Locality::Wide;
    assert_eq!(
        service.is_local_class(
            &expanded.steps,
            RuleOrdinal::from(0_u32),
            &wide_reader,
            StepNumber::from(idx)
        ),
        ClassCheck::Escapes
    );
}
