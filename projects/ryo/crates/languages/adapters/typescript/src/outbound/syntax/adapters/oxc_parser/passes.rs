//! Borrowed traversals of the current Oxc program.
use super::types::Production;
use super::types::{Context, OxcBuffers};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::{ClauseStart, Sharing};
use crate::domain::file_view::types::{ParserScratch, WalkBuffers};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_allocator::Allocator;
use oxc_ast::ast::Decorator;
use oxc_parser::ParserReturn;
use oxc_regular_expression::Options;
use ryo_language::connection::types::{FieldRequest, FillDemand, WalkRequest};
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, StreamTotals};
use ryo_language::walk::concepts::syntax_visit::schema::ChildKinds;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::{Count, NameText, Offset, TokenDemand};
use std::iter::Peekable;
use strum::IntoEnumIterator as _;

/// Oxc wrappers whose child order or nesting differs from `ESTree`.
/// Both destinations receive the same typed grammar callbacks.
macro_rules! estree_children {
    () => {
        fn visit_binding_property(&mut self, it: &BindingProperty<'ast>) {
            self.enter_node(AstKind::BindingProperty(self.alloc(it)));
            if source_order(it.value.span(), it.key.span()) == Ordering::Less {
                self.visit_binding_pattern(&it.value);
                self.visit_property_key(&it.key);
            } else {
                self.visit_property_key(&it.key);
                self.visit_binding_pattern(&it.value);
            }
            self.close();
        }

        fn visit_object_property(&mut self, it: &ObjectProperty<'ast>) {
            self.enter_node(AstKind::ObjectProperty(self.alloc(it)));
            if source_order(it.value.span(), it.key.span()) == Ordering::Less {
                self.visit_expression(&it.value);
                self.visit_property_key(&it.key);
            } else {
                self.visit_property_key(&it.key);
                self.visit_expression(&it.value);
            }
            self.close();
        }

        fn visit_assignment_target_property_property(
            &mut self,
            it: &AssignmentTargetPropertyProperty<'ast>,
        ) {
            self.enter_node(AstKind::AssignmentTargetPropertyProperty(self.alloc(it)));
            if source_order(it.binding.span(), it.name.span()) == Ordering::Less {
                self.visit_assignment_target_maybe_default(&it.binding);
                self.visit_property_key(&it.name);
            } else {
                self.visit_property_key(&it.name);
                self.visit_assignment_target_maybe_default(&it.binding);
            }
            self.close();
        }

        fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'ast>) {
            let it = self.alloc(it);
            self.enter_node(AstKind::VariableDeclarator(it));
            let previous = self.hold;
            self.binding = BindingVisit::Pending(OxcBinding {
                decorators: &[],
                end: it
                    .type_annotation
                    .as_ref()
                    .map_or(BindingEnd::Native, |ty| {
                        BindingEnd::Extended(ty.span.end.into())
                    }),
            });
            self.visit_binding_pattern(&it.id);
            self.hold = previous;
            if let Some(ty) = &it.type_annotation {
                self.visit_ts_type_annotation(ty);
            }
            self.close();
            if let Some(init) = &it.init {
                self.visit_expression(init);
            }
            self.close();
        }

        fn visit_formal_parameter(&mut self, it: &FormalParameter<'ast>) {
            let it = self.alloc(it);
            let property = it.accessibility.is_some() || it.readonly || it.r#override;
            if property {
                self.begin(
                    Node::TSParameterProperty,
                    it.span,
                    Production::Synthetic,
                    Context::Ordinary,
                );
            }
            let assignment = it.initializer.is_some();
            if property {
                self.visit_decorators(&it.decorators);
            }
            if assignment {
                if !property {
                    self.binding = BindingVisit::Pending(OxcBinding {
                        end: BindingEnd::Native,
                        decorators: &it.decorators,
                    });
                }
                self.begin(
                    Node::AssignmentPattern,
                    Span::new(it.pattern.span().start, it.span.end),
                    Production::Native(AstKind::FormalParameter(it)),
                    Context::Ordinary,
                );
                if let BindingVisit::Pending(binding) = std::mem::take(&mut self.binding) {
                    for decorator in binding.decorators {
                        self.visit_decorator(decorator);
                    }
                }
            }
            let end = it
                .type_annotation
                .as_ref()
                .map(|ty| ty.span.end)
                .or_else(|| {
                    it.optional.then(|| {
                        if assignment {
                            it.pattern.span().end + 1
                        } else {
                            it.span.end
                        }
                    })
                });
            let previous = self.hold;
            self.binding = BindingVisit::Pending(OxcBinding {
                end: end.map_or(BindingEnd::Native, |offset| {
                    BindingEnd::Extended(offset.into())
                }),
                decorators: if property || assignment {
                    &[]
                } else {
                    &it.decorators
                },
            });
            self.visit_binding_pattern(&it.pattern);
            self.hold = previous;
            if let Some(ty) = &it.type_annotation {
                self.visit_ts_type_annotation(ty);
            }
            self.close();
            if let Some(value) = &it.initializer {
                self.visit_expression(value);
                self.close();
            }
            if property {
                self.close();
            }
        }

        fn visit_formal_parameter_rest(&mut self, it: &FormalParameterRest<'ast>) {
            self.visit_decorators(&it.decorators);
            let previous = self.hold;
            self.binding = BindingVisit::Pending(OxcBinding {
                end: it
                    .type_annotation
                    .as_ref()
                    .map_or(BindingEnd::Native, |ty| {
                        BindingEnd::Extended(ty.span.end.into())
                    }),
                decorators: &[],
            });
            self.visit_binding_rest_element(&it.rest);
            self.hold = previous;
            if let Some(ty) = &it.type_annotation {
                self.visit_ts_type_annotation(ty);
            }
            self.close();
        }

        fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'ast>) {
            self.enter_node(AstKind::ArrowFunctionExpression(self.alloc(it)));
            if let Some(params) = &it.type_parameters {
                self.visit_ts_type_parameter_declaration(params);
            }
            self.visit_formal_parameters(&it.params);
            if let Some(ty) = &it.return_type {
                self.visit_ts_type_annotation(ty);
            }
            if let Some(expr) = it.get_expression() {
                self.visit_expression(expr);
            } else {
                self.visit_function_body(&it.body);
            }
            self.close();
        }

        fn visit_template_literal(&mut self, it: &TemplateLiteral<'ast>) {
            self.enter_node(AstKind::TemplateLiteral(self.alloc(it)));
            let mut expressions = it.expressions.iter();
            for quasi in &it.quasis {
                self.visit_template_element(quasi);
                if let Some(expr) = expressions.next() {
                    self.visit_expression(expr);
                }
            }
            self.close();
        }

        fn visit_ts_template_literal_type(&mut self, it: &TSTemplateLiteralType<'ast>) {
            self.enter_node(AstKind::TSTemplateLiteralType(self.alloc(it)));
            let mut types = it.types.iter();
            for quasi in &it.quasis {
                self.visit_template_element(quasi);
                if let Some(ty) = types.next() {
                    self.visit_ts_type(ty);
                }
            }
            self.close();
        }
    };
}

pub(super) mod context;
pub(super) mod flow;
pub(super) mod pattern_facts;
pub(super) mod patterns;
pub(super) mod projection;
pub(super) mod semantics;
pub(super) mod stream;
pub(super) mod writer;

/// The observer, source reader and spelling lookup for this file.
pub(super) struct SyntaxOxcPassReader<'a, I, T, L> {
    /// Selected file observer.
    pub(super) instruments: &'a I,
    /// Source prefix reader for regex patterns.
    pub(super) source: &'a T,
    /// Canonical spelling service.
    pub(super) lookup: &'a L,
}

/// Emit nodes immediately, retaining borrowed identities for fields and requested analysis.
pub(super) struct SyntaxOxcWriterReader<'a, 'ast, I, R, D, Tree> {
    /// Selected file observer.
    pub(super) instruments: &'a I,
    /// Sibling role classifier.
    pub(super) roles: &'a R,
    /// Numeric property formatter.
    pub(super) decoder: &'a D,
    /// Supplied numbered writer.
    pub(super) builder: &'a mut Tree,
    /// Per-file facts and sibling workspace.
    pub(super) buffers: &'a mut WalkBuffers,
    /// Reusable parser state.
    pub(super) projection: &'a mut OxcBuffers,
    /// Oxc nodes indexed by their assigned writer position.
    pub(super) native: Vec<Production<'ast>>,
    /// Validated text for checking transformed names.
    pub(super) prefix: NameText<'ast>,
    /// Original byte length including any malformed suffix.
    pub(super) length: Offset,
    /// Projection selected for the current segment.
    pub(super) demand: TokenDemand,
    /// Whether semantic positions will be projected after syntax.
    pub(super) fills: FillDemand,
    /// Whether the engine needs grammar roles.
    pub(super) fields: FieldRequest,
    /// End of the last covered source interval.
    pub(super) cursor: Offset,
    /// Changes to the next binding node.
    binding: BindingVisit<'ast>,
    /// Depth of the binding awaiting an annotation.
    hold: BindingClose,
}

/// `ESTree` includes these Oxc siblings in the next binding.
pub(super) struct OxcBinding<'a> {
    /// Decorators on the binding itself.
    pub(super) decorators: &'a [Decorator<'a>],
    /// Extended end of an annotated or optional binding.
    end: BindingEnd,
}

impl<'a, I, T, F> From<(&'a I, &'a T, &'a F)> for SyntaxOxcPassReader<'a, I, T, F> {
    fn from((instruments, source, lookup): (&'a I, &'a T, &'a F)) -> Self {
        Self {
            instruments,
            source,
            lookup,
        }
    }
}

impl<'a, 'ast, I, R, D, Tree>
    From<(
        &'a I,
        &'a R,
        &'a D,
        &'a mut Tree,
        &'a mut ParserScratch<OxcBuffers>,
        &'a ParserReturn<'ast>,
        WalkRequest<'ast>,
        NameText<'ast>,
        TokenDemand,
    )> for SyntaxOxcWriterReader<'a, 'ast, I, R, D, Tree>
{
    fn from(
        (instruments, roles, decoder, builder, scratch, parsed, request, prefix, demand): (
            &'a I,
            &'a R,
            &'a D,
            &'a mut Tree,
            &'a mut ParserScratch<OxcBuffers>,
            &'a ParserReturn<'ast>,
            WalkRequest<'ast>,
            NameText<'ast>,
            TokenDemand,
        ),
    ) -> Self {
        Self {
            instruments,
            roles,
            decoder,
            builder,
            buffers: &mut scratch.walk,
            projection: &mut scratch.projection,
            native: if request.fills == FillDemand::Wanted || request.fields == FieldRequest::Wanted
            {
                Vec::with_capacity(parsed.tokens.len())
            } else {
                Vec::new()
            },
            prefix,
            length: u32::try_from(<&[u8]>::from(request.source).len())
                .unwrap_or(u32::MAX)
                .into(),
            demand,
            fills: request.fills,
            fields: request.fields,
            cursor: 0_u32.into(),
            binding: BindingVisit::Idle,
            hold: BindingClose::Ordinary,
        }
    }
}

/// Borrowed visitors selected in the parser factory.
pub(super) trait Visitors {
    /// Open production stack and merged lexemes.
    type Grammar<'a, 'ast, Sink: 'a, Roles: 'a, L: Iterator>;
    /// Requested pattern leaf collector.
    type Pattern<'a, T: 'a>;
    /// Visitor for syntax-only literal requests.
    type Literals<'a, F: 'a>;
}
/// The source and live parse remain borrowed through candidate resolution.
pub(super) struct NativeReader<'a, 'ast, I, V, H> {
    /// Per-worker measurements.
    pub(super) instruments: &'a I,
    /// Live syntax, lexemes and trivia.
    pub(super) parsed: &'a ParserReturn<'ast>,
    /// Arena shared with requested pattern parses.
    pub(super) arena: &'ast Allocator,
    /// Placed field roles.
    pub(super) holding: &'a H,
    /// Engine matcher.
    pub(super) sink: &'a mut V,
}

impl<'a, 'ast, I, V, H>
    From<(
        &'a I,
        &'a ParserReturn<'ast>,
        &'ast Allocator,
        &'a mut V,
        &'a H,
    )> for NativeReader<'a, 'ast, I, V, H>
{
    fn from(
        (instruments, parsed, arena, sink, holding): (
            &'a I,
            &'a ParserReturn<'ast>,
            &'ast Allocator,
            &'a mut V,
            &'a H,
        ),
    ) -> Self {
        Self {
            instruments,
            parsed,
            arena,
            holding,
            sink,
        }
    }
}

/// Native source spelling.
type SourceText = str;
/// Byte boundary in the live program.
type Boundary = u32;
/// Preorder or sibling position.
type Index = u32;
/// Position among the placed children.
type Placed = usize;
/// Whether the visitor still owes the sink a closing event.
#[derive(Default, Clone, Copy, Eq, PartialEq)]
enum DeliveryState {
    /// Visit the children before closing.
    #[default]
    Open,
    /// A leaf or skipped subtree is complete.
    Complete,
}
/// How shorthand properties assign the next field.
#[derive(PartialEq, Eq)]
enum PropertyPhase {
    /// No shorthand value encountered.
    Initial,
    /// Assignment supplied the value already.
    Defaulted,
}
/// Effects of a captured expression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpressionEffect {
    /// No evaluation effects observed.
    Pure,
    /// At least one effectful expression.
    Observable,
}
/// An annotation or optional marker extends a binding's native span.
#[derive(Clone, Copy)]
enum BindingEnd {
    /// Keep the parser end.
    Native,
    /// Include the annotation.
    Extended(Offset),
}
/// Work awaiting the next binding production.
#[derive(Default)]
enum BindingVisit<'a> {
    /// No pending decorators or annotation.
    #[default]
    Idle,
    /// Visit decorators after opening this production.
    Pending(OxcBinding<'a>),
}
/// Which invocation closes the current binding.
#[derive(PartialEq, Eq, Clone, Copy)]
enum BindingClose {
    /// Ordinary visit.
    Ordinary,
    /// Wait until the enclosing annotation at this depth finishes.
    Annotation(Count),
}

/// Only the open ancestors and the next lexeme are retained.
pub(super) struct Stream<'a, 'ast, V, H, L: Iterator> {
    /// Shared positional grammar.
    holding: &'a H,
    /// Consumer of balanced events.
    sink: &'a mut V,
    /// Borrowed source for lexical classification.
    source: &'ast SourceText,
    /// Program end including trivia.
    length: Boundary,
    /// File token subscription.
    demand: TokenDemand,
    /// Kinds that may occur in the gaps between structural children.
    lexical: ChildKinds,
    /// Next source-ordered token.
    lexemes: Peekable<L>,
    /// Lexical callbacks and pruned roots.
    totals: StreamTotals,
    /// Open productions.
    stack: Vec<Frame>,
    /// The next close belongs to an already delivered leaf.
    leaf: DeliveryState,
    /// Next preorder position.
    id: Index,
    /// Pending decorated binding.
    binding: BindingVisit<'ast>,
    /// Depth awaiting a type annotation.
    hold: BindingClose,
}

/// Child coordinates include omitted tokens and productions.
struct Frame {
    /// Parent production.
    node: Node,
    /// Exclusive end offset.
    end: Boundary,
    /// Lexical refinement.
    context: Context,
    /// Whether child roles are requested.
    fields: SyntaxDemand,
    /// Optional clause boundaries.
    clauses: [ClauseStart; 3],
    /// Exported and local names coincide.
    shared: Sharing,
    /// Shorthand value already visited.
    defaulted: PropertyPhase,
    /// Number of positional children.
    placed: Placed,
    /// Number of children including trivia.
    ordinal: Index,
    /// Number of non-trivia children.
    significant: Index,
}

/// Inputs to one invocation of the pattern parser.
pub(super) struct PatternInput<'a> {
    /// Body spelling in the original file.
    pub(super) body: &'a SourceText,
    /// Decoded flags.
    pub(super) flags: &'a SourceText,
    /// Quoted flag argument for the constructor parser.
    pub(super) carrier: PatternCarrier<'a>,
    /// Parser coordinates in the original file.
    pub(super) options: Options,
    /// Whether the body was statically available.
    pub(super) body_kind: PatternBody,
}

/// Collect pattern syntax nodes in preorder.
pub(super) struct PatternReader<'a, T>(pub(super) &'a mut Vec<T>);
impl<'a, T> From<&'a mut Vec<T>> for PatternReader<'a, T> {
    fn from(nodes: &'a mut Vec<T>) -> Self {
        Self(nodes)
    }
}
/// Process literal nodes without retaining the program.
pub(super) struct LiteralReader<'a, F>(&'a mut F);
impl<'a, F> From<&'a mut F> for LiteralReader<'a, F> {
    fn from(collect: &'a mut F) -> Self {
        Self(collect)
    }
}
/// Delimited preorder preserves grouping while discarding trivia and source offsets.
pub(super) struct ExpressionReader<'a> {
    /// Spelling of the captured expression.
    pub(super) source: &'a SourceText,
    /// Length-delimited node names and values.
    pub(super) shape: Shape,
    /// No calls or mutations in this expression.
    pub(super) effect: ExpressionEffect,
}
impl<'a> From<&'a SourceText> for ExpressionReader<'a> {
    fn from(source: &'a SourceText) -> Self {
        Self {
            source,
            shape: String::new(),
            effect: ExpressionEffect::Pure,
        }
    }
}
/// Serialized structural identity.
type Shape = String;
/// Finish a captured key without exposing its concrete visitor.
pub(super) trait ExpressionKeyServicePort {
    /// Transfer the completed shape to the matcher.
    /// No evaluated side effects.
    fn effect(&self) -> ExpressionEffect;
    /// Transfer structural identity.
    fn finish(self) -> ExpressionKey;
}
impl ExpressionKeyServicePort for ExpressionReader<'_> {
    fn effect(&self) -> ExpressionEffect {
        self.effect
    }
    fn finish(self) -> ExpressionKey {
        ExpressionKey {
            shape: self.shape.into(),
            literals: Box::new([]),
        }
    }
}

impl<'a, 'ast, V, H, L: Iterator>
    From<(&'a mut V, &'a H, &'ast SourceText, Boundary, TokenDemand, L)>
    for Stream<'a, 'ast, V, H, L>
{
    fn from(
        (sink, holding, source, length, demand, lexemes): (
            &'a mut V,
            &'a H,
            &'ast SourceText,
            Boundary,
            TokenDemand,
            L,
        ),
    ) -> Self {
        Self {
            sink,
            holding,
            source,
            length,
            demand,
            lexical: ChildKinds(
                Token::iter()
                    .map(Kind::Token)
                    .chain(Extra::iter().map(Kind::Extra))
                    .fold(0, |bits, kind| {
                        bits | (1 << (u16::from(syntax_types::kind_bits(kind)) % 64))
                    }),
            ),
            lexemes: lexemes.peekable(),
            totals: StreamTotals::default(),
            stack: Vec::new(),
            id: 0,
            binding: BindingVisit::Idle,
            hold: BindingClose::Ordinary,
            leaf: DeliveryState::Open,
        }
    }
}

/// Parser input and flag spelling for a regular expression.
#[derive(Clone, Copy)]
pub(super) enum PatternCarrier<'a> {
    /// Slash-delimited literal.
    Literal,
    /// A constructor without an explicit flag argument.
    Constructor,
    /// A constructor with a string argument for flags.
    WithFlags(&'a SourceText),
}
/// Whether the body is available to the parser.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PatternBody {
    /// Static body or an omitted argument.
    Static,
    /// Only the flag argument can be analyzed.
    Dynamic,
}
