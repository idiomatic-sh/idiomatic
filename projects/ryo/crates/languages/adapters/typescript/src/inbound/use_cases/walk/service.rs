//! The fillers of the `walk` use case: every catalog relation TypeScript fills, coverage metadata,
//! independent lazy materialization of `oxc_semantic` bindings, CFG, and regex patterns, notes
//! serialization, and vocabulary.

use super::readers::source_location::composition::SourceLocationItem;
use super::use_case::{EmbeddedReaders, WalkPorts};
use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::fields::interface::Fields as _;
use crate::domain::fields::service::FieldsService;
use crate::domain::file_view::types::{
    PassState, TokenOrdinal, TokenSpellings, TypeScriptFile, TypeScriptWalk, TypeScriptWalkFile,
};
use crate::domain::nodes::types::Node;
use crate::domain::patterns::constants::REGEXP_CONSTRUCTOR;
use crate::domain::syntax::service::{kind_bits, kind_name, kind_of, kinds};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{FlowInput, FlowScope, SyntaxSource};
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Connection as _, ConnectionService, Coverage, Demand,
    Dictionary, FieldNames, FileCompleteness, FileRows, FileTree, Fill, FillCompleteness, Fillers,
    FixedNames, Instruments, KindBits, NameText, NamedRequest, NoSyntaxRenderer, Position,
    Relation, RelationsItem, Rows, SyntaxCompleteness, TableFill, TextCarriage, TreeRead as _,
    TreeText as _, Trees as _, TreesService, WalkError, WalkKinds, WalkVocabulary,
};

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
    tree: &FileTree,
    decoded: &'a TokenSpellings,
    token_pos: Position,
) -> Option<NameText<'a>> {
    let Ok(index) = usize::try_from(u32::from(token_pos)) else {
        return None;
    };
    let ordinal = index.checked_sub(usize::from(tree.node_count()))?;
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
    tree: &FileTree,
    script: ByteSlice<'_>,
    decoded: &TokenSpellings,
) -> CarrierPresence {
    let calls = tree.ids_of_kind(kind_bits(Kind::Node(Node::CallExpression)));
    let news = tree.ids_of_kind(kind_bits(Kind::Node(Node::NewExpression)));
    for &call in calls.iter().chain(news.iter()) {
        let Some(callee) = tree
            .children_of(call)
            .iter()
            .copied()
            .find(|&child| matches!(kind_of(tree.kind_of(child)), Kind::Node(_)))
        else {
            continue;
        };
        if kind_of(tree.kind_of(callee)) != Kind::Node(Node::Identifier) {
            continue;
        }
        let name = tree
            .children_of(callee)
            .iter()
            .copied()
            .find(|&child| {
                matches!(
                    kind_of(tree.kind_of(child)),
                    Kind::Token(Token::Identifier | Token::Keyword)
                )
            })
            .and_then(|tok| decoded_token_text(tree, decoded, tok))
            .or_else(|| {
                let source = <&str>::from(TreesService.readable_text(script).0);
                let span = tree.span_of(callee);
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
    tree: &FileTree,
    script: ByteSlice<'_>,
    decoded: &TokenSpellings,
) -> CarrierPresence {
    let bytes = <&[u8]>::from(script);
    for &lit in tree.ids_of_kind(kind_bits(Kind::Node(Node::Literal))) {
        let start = usize::try_from(u32::from(tree.span_of(lit).start)).unwrap_or(usize::MAX);
        if bytes.get(start) == Some(&b'/') {
            return CarrierPresence::Present;
        }
    }
    has_regexp_constructor(tree, script, decoded)
}

impl<S, N> TypeScriptWalkFile<'_, S, S::Scratch, N>
where
    S: SyntaxPort,
{
    /// Lazily populates `self.semantics_buf` via `with_cfg(false)` without building CFG or a second arena.
    fn ensure_semantics(&mut self) {
        if self.semantics_ready == PassState::Unloaded {
            self.syntax.read_semantics(
                SyntaxSource(<&[u8]>::from(self.script)),
                self.dialect,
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
                    text: SyntaxSource(<&[u8]>::from(self.script)),
                    dialect: self.dialect,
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
                    text: SyntaxSource(<&[u8]>::from(self.script)),
                    dialect: self.dialect,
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
            if has_regexp_constructor(self.table, self.script, self.decoded)
                == CarrierPresence::Present
            {
                self.ensure_semantics();
            }
            let semantics = match self.semantics_ready {
                PassState::Loaded => Some(&*self.semantics_buf),
                PassState::Unloaded => None,
            };
            self.syntax.read_patterns(
                SyntaxSource(<&[u8]>::from(self.script)),
                self.table,
                self.decoded,
                semantics,
                self.patterns_buf,
            );
            self.patterns_ready = PassState::Loaded;
        }
    }

    /// Ensures `semantics_buf` is populated and borrows a `TypeScriptFile` exposing `semantics`.
    fn with_semantics<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_>) -> R) -> R {
        self.ensure_semantics();
        let mut view = TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: Some(&*self.semantics_buf),
            flow: None,
            patterns: None,
            decoded: self.decoded,
        };
        run(&mut view)
    }

    /// Ensures CFG blocks and edges are populated and borrows a `TypeScriptFile` exposing `flow`.
    fn with_flow_graph<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_>) -> R) -> R {
        self.ensure_flow_graph();
        with_flow_view(self, run)
    }

    /// Ensures node-positioned CFG steps and memberships are populated and borrows a `TypeScriptFile`.
    fn with_flow_nodes<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_>) -> R) -> R {
        self.ensure_flow_nodes();
        with_flow_view(self, run)
    }

    /// Ensures `patterns_buf` is populated and borrows a `TypeScriptFile` exposing `patterns`.
    fn with_patterns<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_>) -> R) -> R {
        self.ensure_patterns();
        let mut view = TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: None,
            flow: None,
            patterns: Some(&*self.patterns_buf),
            decoded: self.decoded,
        };
        run(&mut view)
    }

    /// Ensures `patterns_buf` only when the file carries regexes, then borrows a `TypeScriptFile`.
    fn with_source_location<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_>) -> R) -> R {
        if has_pattern_carriers(self.table, self.script, self.decoded) == CarrierPresence::Present {
            self.ensure_patterns();
        }
        let patterns = match self.patterns_ready {
            PassState::Loaded => Some(&*self.patterns_buf),
            PassState::Unloaded => None,
        };
        let mut view = TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: None,
            flow: None,
            patterns,
            decoded: self.decoded,
        };
        run(&mut view)
    }
}

/// Borrows a pure syntax-only `TypeScriptFile` view without triggering any lazy pass.
fn with_syntax_only<S, P, N, R>(
    file: &mut TypeScriptWalkFile<'_, S, P, N>,
    run: impl FnOnce(&mut TypeScriptFile<'_>) -> R,
) -> R {
    let mut view = TypeScriptFile {
        table: file.table,
        source: file.source,
        file: file.file,
        model: file.model,
        semantics: None,
        flow: None,
        patterns: None,
        decoded: file.decoded,
    };
    run(&mut view)
}

/// Borrows a `TypeScriptFile` exposing `file.flow_buf`.
fn with_flow_view<S, P, N, R>(
    file: &mut TypeScriptWalkFile<'_, S, P, N>,
    run: impl FnOnce(&mut TypeScriptFile<'_>) -> R,
) -> R {
    let mut view = TypeScriptFile {
        table: file.table,
        source: file.source,
        file: file.file,
        model: file.model,
        semantics: None,
        flow: Some(&*file.flow_buf),
        patterns: None,
        decoded: file.decoded,
    };
    run(&mut view)
}

/// Direct pass-through helper for `TypeScriptWalk<()>`.
fn with_direct<R>(
    file: &mut TypeScriptFile<'_>,
    run: impl FnOnce(&mut TypeScriptFile<'_>) -> R,
) -> R {
    run(file)
}

/// Generates whole-relation filler methods delegating through `ConnectionService.filled`.
macro_rules! written {
    ($with:path; $( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                instruments: &impl ryo_language::Instruments,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let answer = $with(file, |target| {
                    ConnectionService.filled::<$item>(instruments, target, words, demand, rows)
                });
                instruments.leave(start, &[]);
                answer
            }
        )*
    };
}

/// Generates absent filler methods returning `Fill::Absent`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                _instruments: &impl ryo_language::Instruments,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

/// Relations TypeScript does not fill in `Fillers`.
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            annotation_evaluation: AnnotationEvaluation => NoSuchConstruct;
            attribute_path: AttributePath => NoSuchConstruct;
            binding_event: BindingEvent => NotYetRead;
            binding_resolution: BindingResolution => NotYetRead;
            binding_shadow: BindingShadow => NotYetRead;
            brace_format_field: BraceFormatField => NotYetRead;
            brace_format_parse: BraceFormatParse => NotYetRead;
            bytes_literal: BytesLiteral => NotYetRead;
            constant_key: ConstantKey => NotYetRead;
            document_link: DocumentLink => NotYetRead;
            embedded_expression: EmbeddedExpression => NotYetRead;
            entry: Entry => NotAKeyedDocument;
            expression_type: ExpressionType => NotYetRead;
            file_package: FilePackage => NotYetRead;
            filesystem_executable: FilesystemExecutable => NotYetRead;
            filesystem_file: FilesystemFile => NotYetRead;
            filesystem_line: FilesystemLine => NotYetRead;
            filesystem_line_count: FilesystemLineCount => NotYetRead;
            filesystem_read_failure: FilesystemReadFailure => NotYetRead;
            format_field: FormatField => NotYetRead;
            format_parse: FormatParse => NotYetRead;
            format_specification: FormatSpecification => NotYetRead;
            function_terminal: FunctionTerminal => NotYetRead;
            identifier: Identifier => NotYetRead;
            impl_block: ImplBlock => NotYetRead;
            implicit_symbol: ImplicitSymbol => NotYetRead;
            interpolated_string_literal: InterpolatedStringLiteral => NotYetRead;
            language_target: LanguageTarget => NotYetRead;
            literal_expression_parse: LiteralExpressionParse => NotYetRead;
            literal_properties: LiteralProperties => NotYetRead;
            lookup_scope: LookupScope => NotYetRead;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            mapping: Mapping => NotAKeyedDocument;
            module_identity: ModuleIdentity => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            qualified_name: QualifiedName => NotYetRead;
            raw_format_field: RawFormatField => NotYetRead;
            raw_format_segment: RawFormatSegment => NotYetRead;
            sequence_element: SequenceElement => NotAKeyedDocument;
            source_dependency: SourceDependency => NotYetRead;
            standard_library_import: StandardLibraryImport => NotYetRead;
            token_link: TokenLink => NotYetRead;
            type_bound: TypeBound => NotYetRead;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Expands all filled and absent relation methods shared by `TypeScriptWalk<()>` and `TypeScriptWalk<WalkPorts<..>>`.
macro_rules! typescript_fillers_body {
    (
        syntax: $syntax_with:path,
        semantics: $sem_with:path,
        flow_graph: $flow_graph_with:path,
        flow_nodes: $flow_nodes_with:path,
        patterns: $pat_with:path,
        source_location: $loc_with:path,
    ) => {
        written! {
            $syntax_with;
            comment: Comment => crate::domain::relations::collections::relations::comment::item::CommentItem;
            numeric_literal: NumericLiteral => crate::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem;
            string_literal: StringLiteral => crate::domain::relations::collections::relations::string_literal::item::StringLiteralItem;
            parameter: Parameter => crate::domain::relations::collections::relations::parameter::item::ParameterItem;
            call_argument: CallArgument => crate::domain::relations::collections::relations::call_argument::item::CallArgumentItem;
            function: Function => crate::domain::relations::collections::relations::function::item::FunctionItem;
            compiler_feature: CompilerFeature => crate::domain::relations::collections::relations::compiler_feature::item::CompilerFeatureItem;
            decorates: Decorates => crate::domain::relations::collections::relations::decorates::item::DecoratesItem;
            static_import: StaticImport => crate::domain::relations::collections::relations::static_import::item::StaticImportItem;
            defines: Defines => crate::domain::relations::collections::relations::defines::item::DefinesItem;
            reference: Reference => crate::domain::relations::collections::relations::reference::item::ReferenceItem;
            scope: Scope => crate::domain::relations::collections::relations::scope::item::ScopeItem;
            annotates: Annotates => crate::domain::relations::collections::relations::annotates::item::AnnotatesItem;
            assigns: Assigns => crate::domain::relations::collections::relations::assigns::item::AssignsItem;
            directive: Directive => crate::domain::relations::collections::relations::directive::item::DirectiveItem;
            static_call: StaticCall => crate::domain::relations::collections::relations::static_call::item::StaticCallItem;
            visibility: Visibility => crate::domain::relations::collections::relations::visibility::item::VisibilityItem;
            inherits: Inherits => crate::domain::relations::collections::relations::inherits::item::InheritsItem;
            expression_shape: ExpressionShape => crate::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem;
        }

        written! {
            $sem_with;
            resolves: Resolves => crate::domain::relations::collections::relations::resolves::item::ResolvesItem;
            binding_read: BindingRead => crate::domain::relations::collections::relations::binding_read::item::BindingReadItem;
            binding_use: BindingUse => crate::domain::relations::collections::relations::binding_use::item::BindingUseItem;
            syntax_error: SyntaxError => crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem;
        }

        written! {
            $flow_graph_with;
            flow_block: FlowBlock => crate::domain::relations::collections::relations::flow_block::item::FlowBlockItem;
            flow_edge: FlowEdge => crate::domain::relations::collections::relations::flow_edge::item::FlowEdgeItem;
        }

        written! {
            $flow_nodes_with;
            flow_member: FlowMember => crate::domain::relations::collections::relations::flow_member::item::FlowMemberItem;
            flow_step: FlowStep => crate::domain::relations::collections::relations::flow_step::item::FlowStepItem;
        }

        written! {
            $pat_with;
            pattern_syntax: PatternSyntax => crate::domain::relations::collections::relations::pattern_syntax::item::PatternSyntaxItem;
            pattern_child: PatternChild => crate::domain::relations::collections::relations::pattern_child::item::PatternChildItem;
            pattern_parse: PatternParse => crate::domain::relations::collections::relations::pattern_parse::item::PatternParseItem;
        }

        written! {
            $loc_with;
            source_location: SourceLocation => SourceLocationItem;
        }

        each_absent!(absent);
    };
}

/// Static coverage answer for every catalog relation.
const fn coverage_of(relation: Relation) -> Coverage {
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

/// Shared completeness calculation from a finalized `FileTree`.
fn completeness_of(table: &FileTree) -> FileCompleteness {
    let whole = if usize::from(table.syntax_error_count()) == 0 {
        SyntaxCompleteness::Complete
    } else {
        SyntaxCompleteness::Incomplete
    };
    FileCompleteness {
        syntax: whole,
        lexical: whole,
    }
}

/// Shared fill-completeness calculation from a finalized `FileTree`.
fn fills_are_complete_of(table: &FileTree) -> FillCompleteness {
    if usize::from(table.syntax_error_count()) == 0 {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared token spelling carriage rule.
fn spells_of(kind: KindBits) -> TextCarriage {
    match kind_of(kind) {
        Kind::Token(_) | Kind::Extra(_) => TextCarriage::Carries,
        Kind::Node(_) | Kind::Pattern(_) => TextCarriage::Omitted,
    }
}

/// Shared vocabulary declaration for TypeScript.
fn vocabulary_of() -> WalkVocabulary {
    WalkVocabulary {
        kinds: WalkKinds(kinds().map(kind_name).collect()),
        fields: FieldNames(
            FieldsService
                .fields()
                .map(|field| FieldsService.field_name(field))
                .collect(),
        ),
        fixed: FixedNames(Vec::<NameText<'static>>::new()),
    }
}

impl Fillers for TypeScriptWalk<()> {
    type File<'f>
        = TypeScriptFile<'f>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    typescript_fillers_body! {
        syntax: with_direct,
        semantics: with_direct,
        flow_graph: with_direct,
        flow_nodes: with_direct,
        patterns: with_direct,
        source_location: with_direct,
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.table)
    }

    fn coverage(relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.table)
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - ryo_language::Fillers::named trait boundary
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(
        _file: &mut Self::File<'_>,
        _tree: &FileTree,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

    fn spells(kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary() -> WalkVocabulary {
        vocabulary_of()
    }
}

impl<S, E, N, I> Fillers for TypeScriptWalk<WalkPorts<S, E, N, I>>
where
    S: SyntaxPort + 'static,
    E: EmbeddedReaders,
    N: NotesPort + 'static,
    I: Instruments,
{
    type File<'f>
        = TypeScriptWalkFile<'f, S, S::Scratch, N>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    typescript_fillers_body! {
        syntax: with_syntax_only,
        semantics: TypeScriptWalkFile::with_semantics,
        flow_graph: TypeScriptWalkFile::with_flow_graph,
        flow_nodes: TypeScriptWalkFile::with_flow_nodes,
        patterns: TypeScriptWalkFile::with_patterns,
        source_location: TypeScriptWalkFile::with_source_location,
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.table)
    }

    fn coverage(relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.table)
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - ryo_language::Fillers::named trait boundary
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(file: &mut Self::File<'_>, _tree: &FileTree, _bytes: ByteSlice<'_>, out: &mut Bytes) {
        let notes = file.notes;
        with_syntax_only(file, |view| {
            let note = FactNotesService.noted(view);
            notes.write(&note, out);
        });
    }

    fn spells(kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary() -> WalkVocabulary {
        vocabulary_of()
    }
}
