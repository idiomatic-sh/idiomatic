//! Dispatch each demand through the typed reader selected for this worker.
use super::interface::{FillsServicePort, RelationReadersServicePort};
use crate::domain::file_view::types::{
    FlowInput, FlowScope, PassState, TokenOrdinal, TokenSpellings, TypeScriptFile,
    TypeScriptWalkFile,
};
use crate::domain::nodes::types::Node;
use crate::domain::patterns::constants::REGEXP_CONSTRUCTOR;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::AbsenceCause;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as _;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::Fill;

/// One provider's relation readers and worker recorder.
pub(super) struct FillsService<I, R> {
    /// Recorder shared with the bound readers.
    instruments: I,
    /// Reader implementations selected at the provider edge.
    readers: R,
}

impl<I, R> FillsService<I, R>
where
    I: Instruments,
{
    /// Bind the selected dependencies for all files on the worker.
    pub(super) const fn new(instruments: I, readers: R) -> Self {
        Self {
            instruments,
            readers,
        }
    }
}

/// Whether a file contains a regex carrier requiring lazy pattern parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CarrierPresence {
    /// No regex literal or `RegExp(...)` constructor call was found.
    Absent,
    /// At least one carrier was found.
    Present,
}

/// Returns the decoded text of `token_pos` from `decoded`, if present.
fn decoded_token_text<'a>(
    tree: &FileColumns,
    decoded: &'a TokenSpellings,
    token_pos: Position,
) -> Option<NameText<'a>> {
    let Ok(index) = usize::try_from(u32::from(token_pos)) else {
        return None;
    };
    let ordinal = index.checked_sub(usize::from(FileSummary::from(tree).nodes))?;
    let Ok(ordinal_u32) = u32::try_from(ordinal) else {
        return None;
    };
    let Ok(found) = decoded
        .places
        .binary_search_by_key(&TokenOrdinal(ordinal_u32), |entry| entry.token)
    else {
        return None;
    };
    let entry = *decoded.places.get(found)?;
    let Ok(from) = usize::try_from(u32::from(entry.start)) else {
        return None;
    };
    let Ok(to) = usize::try_from(u32::from(entry.end)) else {
        return None;
    };
    decoded.texts.0.get(from..to).map(NameText::from)
}

/// Checks whether `tree` contains any `RegExp(...)` or `new RegExp(...)` call expression.
fn has_regexp_constructor(
    tree: &FileColumns,
    script: NameText<'_>,
    decoded: &TokenSpellings,
) -> CarrierPresence {
    let calls = &tree[syntax_types::kind_bits(Kind::Node(Node::CallExpression))];
    let news = &tree[syntax_types::kind_bits(Kind::Node(Node::NewExpression))];
    for &call in calls.iter().chain(news.iter()) {
        let Some(callee) = Element::from((tree, call))
            .children
            .iter()
            .copied()
            .find(|&child| {
                matches!(
                    syntax_types::kind_of(Element::from((tree, child)).kind),
                    Kind::Node(_)
                )
            })
        else {
            continue;
        };
        if syntax_types::kind_of(Element::from((tree, callee)).kind) != Kind::Node(Node::Identifier)
        {
            continue;
        }
        let name = Element::from((tree, callee))
            .children
            .iter()
            .copied()
            .find(|&child| {
                matches!(
                    syntax_types::kind_of(Element::from((tree, child)).kind),
                    Kind::Token(Token::Identifier | Token::Keyword)
                )
            })
            .and_then(|tok| decoded_token_text(tree, decoded, tok))
            .or_else(|| {
                let source = <&str>::from(script);
                let span = Element::from((tree, callee)).span;
                let Ok(from) = usize::try_from(u32::from(span.start)) else {
                    return None;
                };
                let Ok(to) = usize::try_from(u32::from(span.end)) else {
                    return None;
                };
                source.get(from..to).map(NameText::from)
            });
        if name.is_some_and(|word| <&str>::from(word) == REGEXP_CONSTRUCTOR) {
            return CarrierPresence::Present;
        }
    }
    CarrierPresence::Absent
}

/// Checks whether `tree` carries any regex literal (`/.../`) or `RegExp(...)` call.
fn has_pattern_carriers(
    tree: &FileColumns,
    raw: ByteSlice<'_>,
    script: NameText<'_>,
    decoded: &TokenSpellings,
) -> CarrierPresence {
    let bytes = <&[u8]>::from(raw);
    for &lit in &tree[syntax_types::kind_bits(Kind::Node(Node::Literal))] {
        let start =
            usize::try_from(u32::from(Element::from((tree, lit)).span.start)).unwrap_or(usize::MAX);
        if bytes.get(start) == Some(&b'/') {
            return CarrierPresence::Present;
        }
    }
    has_regexp_constructor(tree, script, decoded)
}

impl<S, N> TypeScriptWalkFile<'_, S, S::Projection, N>
where
    S: SyntaxOutboundPort,
{
    /// Lazily populates `self.semantics_buf` via `with_cfg(false)` without building CFG or a second arena.
    fn ensure_semantics(&mut self) {
        if self.semantics_ready == PassState::Unloaded {
            self.syntax.read_semantics(
                self.script,
                self.table,
                self.syntax_scratch,
                self.semantics_buf,
            );
            self.semantics_ready = PassState::Loaded;
        }
    }

    /// Lazily populates `self.flow_buf.blocks` and `edges` without a second arena, piggybacking semantics.
    fn ensure_flow_graph(&mut self) {
        if self.flow_graph_ready == PassState::Unloaded {
            let piggyback = self.semantics_ready == PassState::Unloaded;
            let semantics_out = piggyback.then_some(&mut *self.semantics_buf);
            self.syntax.read_flow(
                FlowInput {
                    script: self.script,
                    scope: FlowScope::GraphOnly,
                },
                self.table,
                self.syntax_scratch,
                self.flow_buf,
                semantics_out,
            );
            self.flow_graph_ready = PassState::Loaded;
            if piggyback {
                self.semantics_ready = PassState::Loaded;
            }
        }
    }

    /// Lazily populates `self.flow_buf.steps` and `members`, piggybacking graph and semantics if unloaded.
    fn ensure_flow_nodes(&mut self) {
        if self.flow_nodes_ready == PassState::Unloaded {
            let include_graph = self.flow_graph_ready == PassState::Unloaded;
            let scope = if include_graph {
                FlowScope::Full
            } else {
                FlowScope::NodesOnly
            };
            let piggyback = self.semantics_ready == PassState::Unloaded;
            let semantics_out = piggyback.then_some(&mut *self.semantics_buf);
            self.syntax.read_flow(
                FlowInput {
                    script: self.script,
                    scope,
                },
                self.table,
                self.syntax_scratch,
                self.flow_buf,
                semantics_out,
            );
            self.flow_nodes_ready = PassState::Loaded;
            if include_graph {
                self.flow_graph_ready = PassState::Loaded;
            }
            if piggyback {
                self.semantics_ready = PassState::Loaded;
            }
        }
    }

    /// Lazily populates `self.patterns_buf` at most once per visited file, invoking `ensure_semantics`
    /// only when a `RegExp(...)` constructor call exists in the file.
    fn ensure_patterns(&mut self) {
        if self.patterns_ready == PassState::Unloaded {
            if has_regexp_constructor(
                self.table,
                self.syntax.readable(self.script.text),
                self.decoded,
            ) == CarrierPresence::Present
            {
                self.ensure_semantics();
            }
            let semantics = match self.semantics_ready {
                PassState::Loaded => Some(&*self.semantics_buf),
                PassState::Unloaded => None,
            };
            self.syntax.read_patterns(
                self.script.text,
                self.table,
                self.decoded,
                semantics,
                self.patterns_buf,
            );
            self.patterns_ready = PassState::Loaded;
        }
    }

    /// Ensures `semantics_buf` is populated and borrows a `TypeScriptFile` exposing `semantics`.
    fn semantics_view(&mut self) -> TypeScriptFile<'_> {
        self.ensure_semantics();
        TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: Some(&*self.semantics_buf),
            flow: None,
            patterns: None,
            decoded: self.decoded,
        }
    }

    /// Ensures CFG blocks and edges are populated and borrows a `TypeScriptFile` exposing `flow`.
    fn flow_graph_view(&mut self) -> TypeScriptFile<'_> {
        self.ensure_flow_graph();
        flow_view(self)
    }

    /// Ensures node-positioned CFG steps and memberships are populated and borrows a `TypeScriptFile`.
    fn flow_nodes_view(&mut self) -> TypeScriptFile<'_> {
        self.ensure_flow_nodes();
        flow_view(self)
    }

    /// Ensures `patterns_buf` is populated and borrows a `TypeScriptFile` exposing `patterns`.
    fn patterns_view(&mut self) -> TypeScriptFile<'_> {
        self.ensure_patterns();
        TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: None,
            flow: None,
            patterns: Some(&*self.patterns_buf),
            decoded: self.decoded,
        }
    }

    /// Ensures `patterns_buf` only when the file carries regexes, then borrows a `TypeScriptFile`.
    fn source_location_view(&mut self) -> TypeScriptFile<'_> {
        if has_pattern_carriers(
            self.table,
            self.script.text,
            self.syntax.readable(self.script.text),
            self.decoded,
        ) == CarrierPresence::Present
        {
            self.ensure_patterns();
        }
        let patterns = match self.patterns_ready {
            PassState::Loaded => Some(&*self.patterns_buf),
            PassState::Unloaded => None,
        };
        TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: None,
            flow: None,
            patterns,
            decoded: self.decoded,
        }
    }
}

/// Borrows a `TypeScriptFile` exposing `file.flow_buf`.
fn flow_view<'v, S, P, N>(file: &'v mut TypeScriptWalkFile<'_, S, P, N>) -> TypeScriptFile<'v> {
    TypeScriptFile {
        table: file.table,
        source: file.source,
        file: file.file,
        model: file.model,
        semantics: None,
        flow: Some(&*file.flow_buf),
        patterns: None,
        decoded: file.decoded,
    }
}

/// Read using the selected worker and its recorder.
macro_rules! dispatch {
    ($( $method:ident: $relation:ident => $with:path; )*) => {
        $(
            fn $method<S, N>(
                &self,
                file: &mut TypeScriptWalkFile<'_, S, S::Projection, N>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl RowsServicePort<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill where S: SyntaxOutboundPort {
                let start = self.instruments.enter(PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($method)
                )));
                let mut view = $with(file);
                let mut bound=<R::$relation as FillBindingServicePort>::Reader::from((self.readers.$method(),rows,()));
let answer=bound.filled(&mut view,words,demand);
                self.instruments.leave(start, &[]);
                answer
            }
        )*
    };
}

impl<I, R> FillsServicePort<I> for FillsService<I, R>
where
    I: Instruments,
    R: RelationReadersServicePort<I>,
{
    fn coverage(&self, relation: Relation) -> Coverage {
        match relation {
            Relation::AnalyzedSource
            | Relation::FilePackage
            | Relation::FilesystemExecutable
            | Relation::FilesystemFile
            | Relation::FilesystemLine
            | Relation::FilesystemLineCount
            | Relation::FilesystemReadFailure
            | Relation::ManifestDiagnostic
            | Relation::ModuleIdentity
            | Relation::PackageDependency
            | Relation::ProjectNamespaceMembership
            | Relation::SourceDependency
            | Relation::WorkspaceMember => Coverage::Elsewhere,

            Relation::Annotates
            | Relation::Assigns
            | Relation::BindingRead
            | Relation::BindingUse
            | Relation::CallArgument
            | Relation::Comment
            | Relation::CompilerFeature
            | Relation::Decorates
            | Relation::Defines
            | Relation::Directive
            | Relation::ExpressionShape
            | Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::Function
            | Relation::Inherits
            | Relation::NumericLiteral
            | Relation::Parameter
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SourceLocation
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree
            | Relation::Visibility => Coverage::Answers,

            Relation::AnnotationEvaluation | Relation::AttributePath => {
                Coverage::Absent(AbsenceCause::NoSuchConstruct)
            }

            Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
                Coverage::Absent(AbsenceCause::NotAKeyedDocument)
            }

            Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

            Relation::BindingEvent
            | Relation::BindingResolution
            | Relation::BindingShadow
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::BytesLiteral
            | Relation::ConstantKey
            | Relation::DocumentLink
            | Relation::EmbeddedExpression
            | Relation::ExpressionType
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::FunctionTerminal
            | Relation::Identifier
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::LookupScope
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::StandardLibraryImport
            | Relation::TokenLink
            | Relation::TypeBound => Coverage::Absent(AbsenceCause::NotYetRead),
        }
    }

    each_reader!(dispatch);
}
