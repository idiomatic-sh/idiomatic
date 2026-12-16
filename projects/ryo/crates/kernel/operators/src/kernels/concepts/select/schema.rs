//! Eligibility of an unmaterialized closure for a direct seed projection.
use crate::kernels::schema::Endpoints;
use crate::operands::types::EdgeKeys;
use crate::operator_catalog::concepts::select_execution::schema::{SeedJoin, SeedProjection};
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::types::{BoundNode, Consumers, PreparedProgram, Producer};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::Shape;

/// The plan facts required to recognize a closure join before consulting live file state.
pub(crate) struct SeedCandidate<'a, 'args>(
    pub &'a PreparedProgram,
    pub &'a BoundNode,
    pub SeedJoin<'a, 'args>,
);

/// Eligible single-consumer closure paired with its seed projection.
pub(crate) struct SeededTarget<'a> {
    /// Plan node of the unmaterialized closure producer.
    pub closure_id: PlanNodeId,
    /// Endpoint columns of the verified unpartitioned closure.
    pub endpoints: Endpoints<'a>,
    /// Schema of the closure's edge input.
    pub edge_shape: &'a Shape,
    /// Verified direct column projection for the seeded traversal.
    pub projection: SeedProjection<'a>,
}

impl<'a> From<SeedCandidate<'a, '_>> for Option<SeededTarget<'a>> {
    fn from(SeedCandidate(program, node, join): SeedCandidate<'a, '_>) -> Self {
        let projection = Option::<SeedProjection<'_>>::from(join)?;
        let [_, Producer::Node(closure_id)] = node.producers.as_slice() else {
            return None;
        };
        let closure_node = program
            .as_ref()
            .nodes
            .get(NodeAddress::from(*closure_id).0)?;
        if closure_node.consumers != Consumers::Single || closure_node.fault.is_some() {
            return None;
        }
        let Call::Closure(closure) = &closure_node.call else {
            return None;
        };
        let unpartitioned = match &closure.keys {
            EdgeKeys::Unwritten => true,
            EdgeKeys::Written(keys) => keys.is_empty(),
        };
        if !unpartitioned {
            return None;
        }
        let [edge_shape] = closure_node.source_shapes.as_slice() else {
            return None;
        };
        Some(SeededTarget {
            closure_id: *closure_id,
            endpoints: Endpoints {
                start: &closure.source,
                end: &closure.destination,
            },
            edge_shape,
            projection,
        })
    }
}
