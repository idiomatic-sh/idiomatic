//! Independent component replay for `flat_tree_validator`.

use super::direct_match;
use crate::composition;
use instrumentation::Off;
use ryo_language::Flag;
use ryo_operators::flat_tree_validator;
use ryo_operators::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::tree::errors::SiblingPosition;
use ryo_parser::tree::schema::{NodeIndex, SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::{FlatNode, FlatNodeParts, FlatTree, ParserSource, SourceSpan};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Replay `FlatTreeValidatorServicePort::check_flat_tree` over a captured source fixture.
pub(crate) struct FlatTreeValidatorReplay;

/// Prepared inputs for `FlatTreeValidatorReplay`.
pub(crate) struct FlatTreeValidatorPrepared {
    /// Captured UTF-8 source text.
    source: String,
    /// Pre-built flat preorder tree matching `source`.
    nodes: Vec<FlatNode<u8, u8>>,
    /// Recording instrumentation kit.
    kit: RecordingKit,
}

impl ReplayCase<RecordingKit> for FlatTreeValidatorReplay {
    const OPERATION: OperationId = OperationId::new("operators.flat_tree_validator");
    type Prepared = FlatTreeValidatorPrepared;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (source, expected) = direct_match::load_text_and_count(capture)?;
        let end = SourceOffset::try_from(source.len())
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let total =
            NodeIndex::try_from(1_u32).map_err(|error| ReplayError::new(error.to_string()))?;
        let nodes = vec![FlatNode::from(FlatNodeParts {
            kind: 0_u8,
            field: 0_u8,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end,
            },
            subtree_end: total,
            sibling_position: SiblingPosition::Only,
        })];
        Ok(Preparation {
            prepared: FlatTreeValidatorPrepared { source, nodes, kit },
            expected,
        })
    }

    fn run(prepared: &mut Self::Prepared) -> Self::Output<'_> {
        let service = flat_tree_validator::factory::new(prepared.kit.clone());
        let tree = FlatTree::from(prepared.nodes.as_slice());
        let source = ParserSource::from(prepared.source.as_str());
        FlatTreeValidatorServicePort::check_flat_tree(&service, tree, source)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(prepared.nodes.len())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "node-count", *expected, actual);
    }
}

/// Exercise `FlatTreeValidatorServicePort` surface methods outside timed replay runs.
pub(crate) fn verify_surface() -> Result<(), ReplayError> {
    let service = flat_tree_validator::factory::new(Off);
    let check = composition::prepare_flat_tree_validation(service.clone());
    if check() != Flag::Raised {
        return Err(ReplayError::new("flat tree validator check failed"));
    }
    let source = ParserSource::from("abcd");
    let end = SourceOffset::from(4_u32);
    let total = NodeIndex::try_from(1_u32).map_err(|error| ReplayError::new(error.to_string()))?;
    let nodes = [FlatNode::from(FlatNodeParts {
        kind: 0_u8,
        field: 0_u8,
        span: SourceSpan {
            start: SOURCE_OFFSET_ZERO,
            end,
        },
        subtree_end: total,
        sibling_position: SiblingPosition::Only,
    })];
    service
        .validate_flat_tree(FlatTree::from(nodes.as_slice()), source)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    service
        .validate_monotonic_spans(
            source,
            [SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end,
            }],
        )
        .map_err(|error| ReplayError::new(error.to_string()))
}
