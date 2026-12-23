//! Implementation of `FieldPlacingServicePort`: sibling positions, operator lookup, and grammar clauses.
use super::interface::FieldPlacingServicePort;
use super::types::OperatorChild;
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::fields::types::ClauseStart;
use crate::domain::fields::types::{
    ChildFamily, ChildIndex, Field, KindRole, Lastness, Operands, Ordinal, Returning, Setting,
    Sharing, Standing,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;

/// Classifies fields for a single worker.
#[derive(Clone, Debug)]
pub(super) struct FieldPlacingService<I> {
    /// Recorder owned by the worker.
    instruments: I,
}

/// The bytes of sibling `at` as the file spells them.
fn spelled<'a>(family: &ChildFamily<'a>, at: ChildIndex) -> NameText<'a> {
    let from = match family.starts.get(at.0).copied() {
        Some(start) => usize::try_from(u32::from(start)).unwrap_or(usize::MAX),
        None => usize::MAX,
    };
    let to = match family.ends.get(at.0).copied() {
        Some(end) => usize::try_from(u32::from(end)).unwrap_or(usize::MAX),
        None => usize::MAX,
    };
    NameText::from(
        <&str>::from(family.source)
            .get(from..to)
            .unwrap_or_default(),
    )
}

impl<I> FieldPlacingService<I>
where
    I: Instruments,
{
    /// Bind the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Iterates indices of placed node children in source order.
    fn placed_children<'a>(
        &'a self,
        family: &'a ChildFamily<'_>,
    ) -> impl Iterator<Item = ChildIndex> + 'a {
        family
            .kinds
            .iter()
            .enumerate()
            .filter(|&(_, &kind)| {
                matches!(kind, Kind::Node(_)) && self.setting(kind) == Setting::Placed
            })
            .map(|(index, _)| ChildIndex(index))
    }
}

impl<I> FieldPlacingServicePort for FieldPlacingService<I>
where
    I: Instruments,
{
    type Instruments = I;

    fn setting(&self, child: Kind) -> Setting {
        if matches!(
            child,
            Kind::Node(
                Node::Decorator
                    | Node::TSTypeAnnotation
                    | Node::TSTypeParameterDeclaration
                    | Node::TSTypeParameterInstantiation
            )
        ) {
            Setting::Aside
        } else {
            Setting::Placed
        }
    }

    fn place(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Standing {
        let mut ordinal = 0;
        let mut last = None;
        for (at_place, each) in self.placed_children(family).enumerate() {
            if each == at {
                ordinal = at_place;
            }
            last = Some(each);
        }
        Standing {
            ordinal: Ordinal(ordinal),
            lastness: if last == Some(at) {
                Lastness::Last
            } else {
                Lastness::NotLast
            },
        }
    }

    fn placed_nth(&self, family: &ChildFamily<'_>, at: ChildIndex, roles: &[Field]) -> Field {
        let bound = roles.len().saturating_sub(1);
        let ordinal = self
            .placed_children(family)
            .take(bound)
            .position(|each| each == at)
            .unwrap_or(bound);
        self.nth(roles, Ordinal(ordinal))
    }

    fn by_clause(&self, family: &ChildFamily<'_>, at: ChildIndex, initial: Field) -> Field {
        let Some(&start) = family.starts.get(at.0) else {
            return Field::None;
        };
        family
            .clauses
            .iter()
            .rev()
            .find_map(|clause| match clause {
                ClauseStart::At(it) if it.start <= start => Some(it.field),
                ClauseStart::Omitted | ClauseStart::At(_) => None,
            })
            .unwrap_or(initial)
    }

    fn sharing(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Sharing {
        let start = family.starts.get(at.0).copied();
        let all_match = family
            .kinds
            .iter()
            .enumerate()
            .filter(|&(_, &kind)| matches!(kind, Kind::Node(_)))
            .all(|(each, _)| family.starts.get(each).copied() == start);
        if all_match {
            Sharing::Shared
        } else {
            Sharing::Apart
        }
    }

    fn nth(&self, roles: &[Field], ordinal: Ordinal) -> Field {
        roles
            .get(ordinal.0)
            .or_else(|| roles.last())
            .copied()
            .unwrap_or(Field::None)
    }

    fn operator_of(&self, family: &ChildFamily<'_>) -> OperatorChild {
        let operands = if matches!(
            family.holder,
            Node::BinaryExpression | Node::LogicalExpression | Node::AssignmentExpression
        ) {
            Operands::Binary
        } else if matches!(
            family.holder,
            Node::UnaryExpression | Node::UpdateExpression
        ) {
            Operands::Unary
        } else {
            return OperatorChild::Absent;
        };
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(OperatorFinder.operator_of)
        )));
        let operator = operator_token(family, operands);
        self.instruments.leave(mark, &[]);
        operator
    }
    fn returning(&self, holder: Node) -> Returning {
        if matches!(
            holder,
            Node::FunctionDeclaration
                | Node::FunctionExpression
                | Node::ArrowFunctionExpression
                | Node::TSDeclareFunction
                | Node::TSEmptyBodyFunctionExpression
                | Node::TSCallSignatureDeclaration
                | Node::TSConstructSignatureDeclaration
                | Node::TSFunctionType
                | Node::TSConstructorType
                | Node::TSMethodSignature
        ) {
            Returning::Returns
        } else {
            Returning::Holds
        }
    }

    fn kinded(&self, node: Node, field: Field) -> KindRole {
        KindRole { node, field }
    }

    fn by_kind(&self, child: Kind, kinds: &[KindRole], otherwise: Field) -> Field {
        kinds
            .iter()
            .find(|each| child == Kind::Node(each.node))
            .map_or(otherwise, |each| each.field)
    }
}

/// Search past the first operand for binary expressions, skipping parentheses and comments.
fn operator_token(family: &ChildFamily<'_>, operands: Operands) -> OperatorChild {
    let from = match operands {
        Operands::Binary => {
            let Some(left) = family
                .kinds
                .iter()
                .position(|each| matches!(each, Kind::Node(_)))
            else {
                return OperatorChild::Absent;
            };
            left.saturating_add(1)
        }
        Operands::Unary => 0,
    };
    (from..family.kinds.len())
        .find(|&each| {
            family.kinds.get(each).is_some_and(|kind| {
                matches!(kind, Kind::Token(_))
                    && !matches!(kind, Kind::Token(Token::Block | Token::Line))
            }) && !PARENTHESES
                .iter()
                .any(|marker| <&str>::from(spelled(family, ChildIndex(each))) == marker.0)
        })
        .map_or(OperatorChild::Absent, |index| {
            OperatorChild::Present(ChildIndex(index))
        })
}
