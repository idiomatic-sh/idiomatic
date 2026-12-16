use super::super::super::interface::PrefixSemijoinsServicePort;
use super::super::super::schema::ProbedJoinSpec;
use crate::compare::types::{Comparator, Scalar};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::PrefixCompiler;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix_fields;
use crate::prepare::concepts::prefix_patterns;
use crate::prepare::concepts::prefix_predicates;
use crate::prepare::concepts::prefix_probes;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;

#[test]
fn probed_semijoin_requires_a_shared_key() {
    check(&super::super::super::factory::new(
        Off,
        prefix_patterns::factory::new(
            Off,
            ryo_symbols::factory::new(Off),
            prefix_predicates::factory::new(Off),
            prefix_fields::factory::new(Off),
        ),
        prefix_probes::factory::new(Off),
    ));
}

fn check(service: &impl PrefixSemijoinsServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
    let dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let id = |side: usize| Scalar::Column(side.into(), 0.into(), CellKind::Node);
    let select = |condition| Selection {
        admission: None,
        candidates: Candidates::All,
        values: vec![id(0)],
        condition,
        multiplicity: Multiplicity::All,
    };
    let matched = select(Scalar::Compare(
        Comparator::Equal,
        Box::new(id(0)),
        Box::new(id(1)),
    ));
    let unrelated = select(Scalar::Value(CellKind::Flag, 1_u64.into()));
    let mut compiler = PrefixCompiler::default();
    let spec = ProbedJoinSpec {
        left: &chain,
        right: &chain,
        probed_side: 1.into(),
        selection: &matched,
        elements_rel: Some(0.into()),
        edges_rel: None,
        probed_direct: Presence::Present,
    };
    assert_eq!(
        service.compile_probed_semijoin(&spec, &dictionary, &mut compiler),
        Lowering::Compiled(chain.clone())
    );
    let cartesian = ProbedJoinSpec {
        selection: &unrelated,
        ..spec
    };
    assert_eq!(
        service.compile_probed_semijoin(&cartesian, &dictionary, &mut compiler),
        Lowering::Declined
    );
}
