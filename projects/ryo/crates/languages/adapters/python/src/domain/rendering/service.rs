//! The services of the `rendering` concept: the text of an expression in a syntax role. Only the forms whose embedding the
//! syntax tree proves are rendered; every other valid form is no text, which the caller answers as unsupported rather than
//! silently losing a row.
use super::constants::LIST_SEPARATOR;
use super::interface::RenderingServicePort;
use super::types::{RenderMatch, RenderRead, RenderRole, RenderedText};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::types::SyntaxFile;
use ruff_python_ast::{ExprContext, ExprList, ExprRef, ExprTuple};
use ruff_text_size::Ranged as _;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::RenderOutcome;
use ryo_language::RenderReason;
use ryo_language::RenderRequest;
use ryo_language::TextId;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;

/// The source text an expression spans.
fn source_slice<'a>(expr: ExprRef<'_>, source: NameText<'a>) -> Option<NameText<'a>> {
    let range = expr.range();
    let (Ok(start), Ok(end)) = (
        usize::try_from(range.start().to_u32()),
        usize::try_from(range.end().to_u32()),
    ) else {
        return None;
    };
    <&str>::from(source).get(start..end).map(NameText::from)
}

/// Renders a tuple expression in `role`.
fn render_tuple(tuple: &ExprTuple, role: RenderRole, source: NameText<'_>) -> Option<RenderedText> {
    let mut items = Vec::with_capacity(tuple.elts.len());
    for item in &tuple.elts {
        items.push(
            render_expression(ExprRef::from(item), RenderRole::PositionalArgument, source)?.0,
        );
    }
    let mut text = items.join(LIST_SEPARATOR);
    if items.len() == 1 {
        text.push(',');
    }
    if role == RenderRole::AttributeReceiver || role == RenderRole::PositionalArgument {
        Some(RenderedText(format!("({text})")))
    } else {
        Some(RenderedText(text))
    }
}

/// Renders a list expression.
fn render_list(list: &ExprList, source: NameText<'_>) -> Option<RenderedText> {
    let mut items = Vec::with_capacity(list.elts.len());
    for item in &list.elts {
        items.push(
            render_expression(ExprRef::from(item), RenderRole::PositionalArgument, source)?.0,
        );
    }
    Some(RenderedText(format!("[{}]", items.join(LIST_SEPARATOR))))
}

/// The `rendering` concept's implementation.
#[derive(Debug)]
pub(super) struct RenderingService<I, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Kit selected once for all render requests.
    instruments: I,
}

impl<Voc: NameBatchServicePort, I: Instruments> RenderingService<I, Voc> {
    /// Bind the provider kit before the walk.
    #[must_use = "returns the expression renderer"]
    pub(super) const fn new(spelling: Voc, instruments: I) -> Self {
        Self {
            spelling,
            instruments,
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments> RenderingServicePort for RenderingService<I, Voc> {
    type Instruments = I;

    fn render_file(
        &self,
        syntax: &SyntaxFile<'_>,
        request: &RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> RenderOutcome {
        let RenderRead::Role(role) = RenderRead::from(request.context) else {
            return RenderOutcome::Unsupported(RenderReason::from(NoSyntaxRenderer));
        };
        let place = usize::try_from(u32::from(request.node)).unwrap_or(usize::MAX);
        let Some(expr) = syntax.nodes.get(place).and_then(|node| node.as_expr_ref()) else {
            return RenderOutcome::Unsupported(RenderReason::from(NoSyntaxRenderer));
        };
        if role == RenderRole::AssignmentTarget && self.target(expr) == Flag::Lowered {
            return RenderOutcome::NotApplicable;
        }
        match self.render(expr, role, syntax.text) {
            RenderMatch::Rendered(text) => RenderOutcome::Rendered(TextId::from(u32::from(
                self.spelling.word(words, NameText::from(text.0.as_str())),
            ))),
            RenderMatch::Unproven => {
                RenderOutcome::Unsupported(RenderReason::from(NoSyntaxRenderer))
            }
        }
    }

    fn target(&self, expr: ExprRef<'_>) -> Flag {
        let stored = match expr {
            ExprRef::Name(name) => name.ctx == ExprContext::Store,
            ExprRef::Attribute(attribute) => attribute.ctx == ExprContext::Store,
            ExprRef::Subscript(subscript) => subscript.ctx == ExprContext::Store,
            ExprRef::Tuple(tuple) => tuple.ctx == ExprContext::Store,
            ExprRef::List(list) => list.ctx == ExprContext::Store,
            ExprRef::Starred(starred) => starred.ctx == ExprContext::Store,
            ExprRef::BoolOp(_)
            | ExprRef::Named(_)
            | ExprRef::BinOp(_)
            | ExprRef::UnaryOp(_)
            | ExprRef::Lambda(_)
            | ExprRef::If(_)
            | ExprRef::Dict(_)
            | ExprRef::Set(_)
            | ExprRef::ListComp(_)
            | ExprRef::SetComp(_)
            | ExprRef::DictComp(_)
            | ExprRef::Generator(_)
            | ExprRef::Await(_)
            | ExprRef::Yield(_)
            | ExprRef::YieldFrom(_)
            | ExprRef::Compare(_)
            | ExprRef::Call(_)
            | ExprRef::FString(_)
            | ExprRef::TString(_)
            | ExprRef::StringLiteral(_)
            | ExprRef::BytesLiteral(_)
            | ExprRef::NumberLiteral(_)
            | ExprRef::BooleanLiteral(_)
            | ExprRef::NoneLiteral(_)
            | ExprRef::EllipsisLiteral(_)
            | ExprRef::Slice(_)
            | ExprRef::IpyEscapeCommand(_) => false,
        };
        if stored { Flag::Raised } else { Flag::Lowered }
    }

    fn render(&self, expr: ExprRef<'_>, role: RenderRole, source: NameText<'_>) -> RenderMatch {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RenderingService.render)
            )),
            || RenderMatch::from(render_expression(expr, role, source)),
        )
    }
}

/// Render nested operands as part of the caller's single request.
fn render_expression(
    expr: ExprRef<'_>,
    role: RenderRole,
    source: NameText<'_>,
) -> Option<RenderedText> {
    let raw = match expr {
        ExprRef::Name(name) => Some(name.id.to_string()),
        ExprRef::Attribute(attribute) => Some(format!(
            "{}.{}",
            render_expression(
                ExprRef::from(&*attribute.value),
                RenderRole::AttributeReceiver,
                source
            )?
            .0,
            attribute.attr
        )),
        ExprRef::Subscript(subscript) => Some(format!(
            "{}[{}]",
            render_expression(
                ExprRef::from(&*subscript.value),
                RenderRole::AttributeReceiver,
                source
            )?
            .0,
            render_expression(
                ExprRef::from(&*subscript.slice),
                RenderRole::PositionalArgument,
                source
            )?
            .0
        )),
        ExprRef::Tuple(tuple) => return render_tuple(tuple, role, source),
        ExprRef::List(list) => return render_list(list, source),
        ExprRef::Starred(starred) => {
            if role == RenderRole::AssignmentTarget {
                Some(format!(
                    "*{}",
                    render_expression(ExprRef::from(&*starred.value), role, source)?.0
                ))
            } else {
                None
            }
        }
        ExprRef::StringLiteral(_)
        | ExprRef::BytesLiteral(_)
        | ExprRef::NumberLiteral(_)
        | ExprRef::BooleanLiteral(_)
        | ExprRef::NoneLiteral(_)
        | ExprRef::EllipsisLiteral(_)
        | ExprRef::Lambda(_)
        | ExprRef::Dict(_)
        | ExprRef::Set(_) => {
            if role == RenderRole::AttributeReceiver {
                return None;
            }
            source_slice(expr, source).map(|slice| <&str>::from(slice).to_owned())
        }
        ExprRef::BoolOp(_)
        | ExprRef::Named(_)
        | ExprRef::BinOp(_)
        | ExprRef::UnaryOp(_)
        | ExprRef::If(_)
        | ExprRef::ListComp(_)
        | ExprRef::SetComp(_)
        | ExprRef::DictComp(_)
        | ExprRef::Generator(_)
        | ExprRef::Await(_)
        | ExprRef::Yield(_)
        | ExprRef::YieldFrom(_)
        | ExprRef::Compare(_)
        | ExprRef::Call(_)
        | ExprRef::FString(_)
        | ExprRef::TString(_)
        | ExprRef::Slice(_)
        | ExprRef::IpyEscapeCommand(_) => None,
    };
    raw.map(RenderedText)
}
