//! Argument positions and ordered names actually read by a program.
use super::types::{ArgumentRole, ArgumentSlot, OperationShape};
use crate::program::service::spelling;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::{Expression, Joining};
use crate::query_tokens::types::ArgumentName;
use instrumentation::Instruments;
use ryo_operators::{OperatorCatalog, OperatorLookup, OperatorName};
use ryo_relations::description::types::RelationName;

/// Resolve distinct written operators in first-use order.
#[derive(Debug)]
pub(crate) struct OperatorUses<'a, O, I> {
    /// Shared operator vocabulary.
    operators: &'a O,
    /// Instruments selected for the checker.
    instruments: &'a I,
}
impl<'a, O: OperatorCatalog, I: Instruments> OperatorUses<'a, O, I> {
    /// Borrow the same collaborators as the enclosing summary.
    pub(crate) const fn new(operators: &'a O, instruments: &'a I) -> Self {
        Self {
            operators,
            instruments,
        }
    }
    /// Collect all operators used by `program` in first-use order.
    pub(crate) fn operators_used(&self, program: &WrittenProgram) -> Vec<OperatorName> {
        let point = concat!(module_path!(), stringify!(::operators_used)).into();
        self.instruments.measure(point, || {
            let mut used = Vec::new();
            for step in &program.steps {
                let operator = match &step.expression {
                    Expression::Select(select) if matches!(select.join, Joining::Joined(_)) => {
                        Some(OperatorName::Join)
                    }
                    Expression::Select(_) => Some(OperatorName::Select),
                    Expression::Call(call) => {
                        match self.operators.find(spelling(&call.name).into()) {
                            OperatorLookup::Named(name) => Some(name),
                            OperatorLookup::Unknown => None,
                        }
                    }
                };
                if let Some(operator) = operator
                    && !used.contains(&operator)
                {
                    used.push(operator);
                }
            }
            used
        })
    }
}

/// Keep the first occurrence of each resolved spelling in source order.
pub(crate) fn record_unique_relation(relations: &mut Vec<RelationName>, resolved: RelationName) {
    if !relations
        .iter()
        .any(|seen| seen.as_ref() == resolved.as_ref())
    {
        relations.push(resolved);
    }
}
/// The operations a query can call, besides `select`.
const SHAPES: [OperationShape; 33] = [
    OperationShape {
        operator: OperatorName::RenderSyntax,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Node,
            ArgumentSlot::Context,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::FitsRendered,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Texts,
            ArgumentSlot::Literals,
            ArgumentSlot::Span,
            ArgumentSlot::MaxLine,
            ArgumentSlot::TabWidth,
        ],
    },
    OperationShape {
        operator: OperatorName::SpanBounds,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Span,
            ArgumentSlot::StartOutput,
            ArgumentSlot::EndOutput,
        ],
    },
    OperationShape {
        operator: OperatorName::SourceMatches,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Span,
            ArgumentSlot::Pattern,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::OrderedDfs,
        inputs: &[ArgumentSlot::From, ArgumentSlot::Edges],
        required: &[
            ArgumentSlot::Root,
            ArgumentSlot::Source,
            ArgumentSlot::Destination,
            ArgumentSlot::Order,
            ArgumentSlot::Edge,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Worklist,
        inputs: &[
            ArgumentSlot::From,
            ArgumentSlot::Edges,
            ArgumentSlot::Lattice,
        ],
        required: &[
            ArgumentSlot::Root,
            ArgumentSlot::State,
            ArgumentSlot::Source,
            ArgumentSlot::Destination,
            ArgumentSlot::Order,
            ArgumentSlot::Before,
            ArgumentSlot::After,
            ArgumentSlot::Lower,
            ArgumentSlot::Upper,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::SpanBetween,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Start, ArgumentSlot::End, ArgumentSlot::Output],
    },
    OperationShape {
        operator: OperatorName::Replace,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Text,
            ArgumentSlot::Pattern,
            ArgumentSlot::Replacement,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::OrderedMatch,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[
            ArgumentSlot::LeftOn,
            ArgumentSlot::RightOn,
            ArgumentSlot::LeftOrder,
            ArgumentSlot::RightOrder,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::AsOf,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[
            ArgumentSlot::LeftOn,
            ArgumentSlot::RightOn,
            ArgumentSlot::LeftOrder,
            ArgumentSlot::RightOrder,
            ArgumentSlot::Bound,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Project,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Columns],
    },
    OperationShape {
        operator: OperatorName::Extend,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Values],
    },
    OperationShape {
        operator: OperatorName::Join,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[
            ArgumentSlot::LeftOn,
            ArgumentSlot::RightOn,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Union,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[],
    },
    OperationShape {
        operator: OperatorName::Intersection,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[],
    },
    OperationShape {
        operator: OperatorName::Difference,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[],
    },
    OperationShape {
        operator: OperatorName::Antijoin,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[ArgumentSlot::LeftOn, ArgumentSlot::RightOn],
    },
    OperationShape {
        operator: OperatorName::GroupCount,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Keys, ArgumentSlot::Count],
    },
    OperationShape {
        operator: OperatorName::GroupDigest,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Keys,
            ArgumentSlot::Distinct,
            ArgumentSlot::Digest,
            ArgumentSlot::Count,
        ],
    },
    OperationShape {
        operator: OperatorName::GroupMin,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Keys, ArgumentSlot::Order],
    },
    OperationShape {
        operator: OperatorName::GroupMax,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Keys, ArgumentSlot::Order],
    },
    OperationShape {
        operator: OperatorName::GroupOrdinal,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Keys,
            ArgumentSlot::Order,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Capture,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Path,
            ArgumentSlot::Pattern,
            ArgumentSlot::Captures,
        ],
    },
    OperationShape {
        operator: OperatorName::Words,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Text, ArgumentSlot::Word],
    },
    OperationShape {
        operator: OperatorName::Rank,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Column,
            ArgumentSlot::Sets,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Axis,
        inputs: &[
            ArgumentSlot::From,
            ArgumentSlot::Relation,
            ArgumentSlot::Domain,
        ],
        required: &[ArgumentSlot::Direction],
    },
    OperationShape {
        operator: OperatorName::Order,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Keys,
            ArgumentSlot::By,
            ArgumentSlot::Position,
            ArgumentSlot::Rank,
            ArgumentSlot::Step,
        ],
    },
    OperationShape {
        operator: OperatorName::Prefixes,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Text,
            ArgumentSlot::Separator,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::SubtreeClass,
        inputs: &[
            ArgumentSlot::From,
            ArgumentSlot::Relation,
            ArgumentSlot::Labels,
            ArgumentSlot::Leaves,
        ],
        required: &[
            ArgumentSlot::Label,
            ArgumentSlot::LeafLabel,
            ArgumentSlot::Step,
            ArgumentSlot::Id,
            ArgumentSlot::Parent,
            ArgumentSlot::Child,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Rows,
        inputs: &[],
        required: &[ArgumentSlot::From, ArgumentSlot::Columns],
    },
    OperationShape {
        operator: OperatorName::Closure,
        inputs: &[ArgumentSlot::Edges],
        required: &[ArgumentSlot::Source, ArgumentSlot::Destination],
    },
    OperationShape {
        operator: OperatorName::Follow,
        inputs: &[ArgumentSlot::Edges],
        required: &[ArgumentSlot::Source, ArgumentSlot::Destination],
    },
    OperationShape {
        operator: OperatorName::Cycles,
        inputs: &[ArgumentSlot::Edges],
        required: &[ArgumentSlot::Source, ArgumentSlot::Destination],
    },
];

/// The shape of a resolved operator, when it is callable. `select` is not a call.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn shape_for(operator: OperatorName) -> Option<&'static OperationShape> {
    SHAPES.iter().find(|shape| shape.operator == operator)
}

/// Whether `name` is one of the arguments in `inputs`.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn is_input(inputs: &[ArgumentSlot], name: &ArgumentName) -> ArgumentRole {
    if inputs
        .iter()
        .any(|slot| super::constants::slot_name(*slot) == spelling(name))
    {
        ArgumentRole::Input
    } else {
        ArgumentRole::Other
    }
}
