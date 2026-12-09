//! Unit tests for rule cut construction and file-subject scope propagation.

use crate::cases::{ALPHA_ROOT_QUERY, single_pack};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::ExpansionService;
use crate::expansion::types::ExpansionAccess;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::crossings::service::{compute_rule_cut, compute_subject_scopes};
use crate::partition::concepts::crossings::types::SubjectUse;
use crate::partition::concepts::locality::service::compute_local_steps;
use crate::partition::types::RuleCut;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal, StepScope};
use ryo_relations::CatalogService;
use std::collections::BTreeSet;

#[test]
fn compute_rule_cut_and_subject_scopes_handle_file_local_rule() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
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
    let rule = RuleOrdinal::from(0_u32);
    let local = compute_local_steps(&expanded.steps, rule, AnchorMode::Ordinary, &[]);
    let scopes: Vec<StepScope> = local
        .iter()
        .map(|&loc| match loc {
            Locality::Local => StepScope::PerFile,
            Locality::Wide => StepScope::CrossFile,
        })
        .collect();
    assert!(matches!(
        compute_rule_cut(&expanded.steps, rule, &local, &scopes),
        RuleCut::FileLocal
    ));
    let subjects = compute_subject_scopes(&expanded.steps, rule, &BTreeSet::new());
    assert!(
        subjects
            .iter()
            .any(|use_kind| matches!(use_kind, SubjectUse::File(_)))
    );
}
