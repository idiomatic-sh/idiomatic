//! Implementation of `NameFactsServicePort`: names, bindings, parameters, and heritage from TypeScript trees.
use super::constants::{
    BLOCK_COMMENT, BLOCK_END, CLOSE_PARAMETERS, CONSTANT, EXTENDS, HASHBANG, LINE_COMMENT,
    OPEN_COMPUTED, OPEN_PARAMETERS, USING,
};
use super::interface::AnnotatesRowsServicePort;
use super::interface::InheritsRowsServicePort;
use super::interface::NameFactsServicePort;
use super::interface::ParameterRowsServicePort;
use super::types::{Assignment, NameReference, TokenSpelling};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use crate::domain::word_assembly::interface::WordAssemblyServicePort;
use ryo_language::AnnotatesRow;
use ryo_language::DeclarationKind;
use ryo_language::Dictionary;
use ryo_language::InheritsRow;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::ParameterRow;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::TermsServicePort;
use ryo_language::UnknownReason;

/// Reads name facts with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct NameFactsService<Owner, V = (), S = (), A = (), Terms = (), Output = ()> {
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Composite name operations for this worker.
    assembly: A,
    /// Selected language term encoding.
    terms: Terms,
}

impl<I, V, S, A, Terms> NameFactsService<I, V, S, A, Terms>
where
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(
        instruments: I,
        views: V,
        syntax: S,
        assembly: A,
        terms: Terms,
    ) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
            assembly,
            terms,
        }
    }
}

impl<I, V, S, A, Terms> NameFactsService<I, V, S, A, Terms>
where
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    /// No-substitution template literal's cooked value, decoded on its token.
    fn template(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Option<Symbol> {
        let mut parts = self.nodes(tree, at);
        let quasi = parts.next().filter(|_| parts.next().is_none())?;
        let token = self
            .syntax
            .children(tree, quasi)
            .find(|child| self.syntax.kind(tree, *child) == Kind::Token(Token::Template))?;
        Option::from(self.syntax.decoded_of(tree, token))
            .map(|value| self.syntax.derived(symbols, value))
    }
}
impl<I, V, S, A, Terms> NameFactsServicePort for NameFactsService<I, V, S, A, Terms>
where
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    type Instruments = I;

    fn nodes<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.syntax.nodes(tree, at)
    }

    fn text<'a>(&self, tree: &TypeScriptFile<'a>, at: Position) -> TokenSpelling<'a> {
        TokenSpelling(<&str>::from(self.syntax.written(tree, at)))
    }

    fn written(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        self.syntax
            .derived(symbols, NameText::from(self.text(tree, at).0))
    }

    fn unknown(&self) -> Symbol {
        self.terms.unknown_symbol(UnknownReason::from(0_u8))
    }

    fn identifier(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        if self.syntax.kind(tree, at) == Kind::Node(Node::Literal)
            && let super::types::FoundString::Present(value) = self.string(tree, symbols, at)
        {
            return value;
        }
        let token = self.syntax.children(tree, at).find(|child| {
            matches!(
                self.syntax.kind(tree, *child),
                Kind::Token(Token::Identifier | Token::PrivateIdentifier | Token::Keyword)
            )
        });
        match token {
            None => self.written(tree, symbols, at),
            Some(token) => match self.syntax.decoded_of(tree, token) {
                crate::domain::syntax_reading::types::DecodedText::Absent => {
                    self.syntax.spelling(tree, symbols, token)
                }
                crate::domain::syntax_reading::types::DecodedText::Decoded(value) => {
                    self.syntax.derived(symbols, value)
                }
            },
        }
    }

    fn string(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> super::types::FoundString {
        if self.syntax.kind(tree, at) == Kind::Node(Node::TemplateLiteral) {
            return self.template(tree, symbols, at).into();
        }
        let Some(token) = self.syntax.children(tree, at).find(|child| {
            matches!(
                self.syntax.kind(tree, *child),
                Kind::Token(Token::String | Token::JsxText)
            )
        }) else {
            return super::types::FoundString::Absent;
        };
        super::types::FoundString::Present(
            Option::from(self.syntax.decoded_of(tree, token)).map_or_else(
                || self.unknown(),
                |value| self.syntax.derived(symbols, value),
            ),
        )
    }

    fn comment_content<'a>(&self, raw: NameText<'a>) -> NameText<'a> {
        let raw_str = <&str>::from(raw);
        NameText::from(
            raw_str
                .strip_prefix(LINE_COMMENT)
                .or_else(|| raw_str.strip_prefix(HASHBANG))
                .or_else(|| {
                    let rest = raw_str.strip_prefix(BLOCK_COMMENT)?;
                    rest.strip_suffix(BLOCK_END)
                })
                .unwrap_or(raw_str),
        )
    }

    fn token(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        spelling: TokenSpelling<'_>,
    ) -> super::types::FoundToken {
        self.syntax
            .children(tree, at)
            .find(|child| self.text(tree, *child).0 == spelling.0)
            .into()
    }

    fn name_before(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        before: super::types::FoundToken,
    ) -> super::types::FoundIdentifier {
        let before = Option::from(before);
        self.nodes(tree, at)
            .find(|child| {
                self.syntax.kind(tree, *child) == Kind::Node(Node::Identifier)
                    && before.is_none_or(|limit| {
                        self.syntax.start_of(tree, *child) < self.syntax.start_of(tree, limit)
                    })
            })
            .into()
    }

    fn target(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        let element_kind = self.syntax.kind(tree, at);
        if matches!(
            element_kind,
            Kind::Node(Node::Identifier | Node::PrivateIdentifier)
        ) {
            return self.identifier(tree, symbols, at);
        }
        if matches!(element_kind, Kind::Node(Node::ThisExpression | Node::Super)) {
            return self.written(tree, symbols, at);
        }
        if matches!(
            element_kind,
            Kind::Node(Node::MemberExpression | Node::TSQualifiedName)
        ) {
            if matches!(
                self.token(tree, at, TokenSpelling(OPEN_COMPUTED)),
                super::types::FoundToken::Present(_)
            ) {
                return self.unknown();
            }
            let mut parts = self.nodes(tree, at);
            let (Some(left), Some(right)) = (parts.next(), parts.next()) else {
                return self.unknown();
            };
            let left = self.target(tree, symbols, left);
            let right = self.target(tree, symbols, right);
            let unknown = self.unknown();
            if left == unknown || right == unknown {
                return unknown;
            }
            return self.assembly.selection(symbols, left, right);
        }
        if matches!(
            element_kind,
            Kind::Node(
                Node::CallExpression
                    | Node::Decorator
                    | Node::TSInstantiationExpression
                    | Node::ChainExpression
                    | Node::TSClassImplements
                    | Node::TSInterfaceHeritage
            )
        ) {
            return self
                .nodes(tree, at)
                .next()
                .map_or_else(|| self.unknown(), |child| self.target(tree, symbols, child));
        }
        self.unknown()
    }

    fn parameters<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let callable = matches!(
            self.syntax.kind(tree, at),
            Kind::Node(
                Node::FunctionDeclaration
                    | Node::FunctionExpression
                    | Node::ArrowFunctionExpression
                    | Node::TSDeclareFunction
                    | Node::TSEmptyBodyFunctionExpression
                    | Node::TSFunctionType
                    | Node::TSConstructorType
                    | Node::TSCallSignatureDeclaration
                    | Node::TSConstructSignatureDeclaration
                    | Node::TSMethodSignature
            )
        );
        callable.then_some(at).into_iter().flat_map(move |at| {
            let open = Option::from(self.token(tree, at, TokenSpelling(OPEN_PARAMETERS)))
                .map(|child| self.syntax.end_of(tree, child));
            let mut depth = 0_i32;
            let close = self
                .syntax
                .children(tree, at)
                .filter(|child| {
                    [OPEN_PARAMETERS, CLOSE_PARAMETERS].contains(&self.text(tree, *child).0)
                })
                .find(|child| {
                    let opening = self.text(tree, *child).0 == OPEN_PARAMETERS;
                    depth += if opening { 1_i32 } else { -1_i32 };
                    depth == 0_i32
                })
                .map(|child| self.syntax.start_of(tree, child));
            let first = self.nodes(tree, at).next();
            self.nodes(tree, at)
                .filter(move |child| match (open, close) {
                    (Some(open), Some(close)) => {
                        self.syntax.start_of(tree, *child) >= open
                            && self.syntax.end_of(tree, *child) <= close
                    }
                    (Some(_) | None, None) | (None, Some(_)) => {
                        self.syntax.kind(tree, at) == Kind::Node(Node::ArrowFunctionExpression)
                            && Some(*child) == first
                    }
                })
        })
    }

    fn parameter_name(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        let element_kind = self.syntax.kind(tree, at);
        if element_kind == Kind::Node(Node::Identifier) {
            return self.identifier(tree, symbols, at);
        }
        if matches!(
            element_kind,
            Kind::Node(Node::RestElement | Node::AssignmentPattern | Node::TSParameterProperty)
        ) {
            return self.nodes(tree, at).next().map_or_else(
                || self.unknown(),
                |child| self.parameter_name(tree, symbols, child),
            );
        }
        self.unknown()
    }

    fn bindings<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        (u32::from(at)..=u32::from(self.syntax.last(tree, at)))
            .map(Position::from)
            .filter(move |candidate| {
                if !matches!(
                    self.syntax.kind(tree, *candidate),
                    Kind::Node(Node::Identifier | Node::PrivateIdentifier | Node::Literal)
                ) {
                    return false;
                }
                let mut child = *candidate;
                while child != at {
                    let enclosing = self.syntax.parent(tree, child);
                    let enc_kind = self.syntax.kind(tree, enclosing);
                    let valid = if matches!(
                        enc_kind,
                        Kind::Node(
                            Node::RestElement | Node::AssignmentPattern | Node::TSParameterProperty
                        )
                    ) {
                        self.nodes(tree, enclosing).next() == Some(child)
                    } else if enc_kind == Kind::Node(Node::Property) {
                        self.nodes(tree, enclosing).last() == Some(child)
                    } else {
                        matches!(
                            enc_kind,
                            Kind::Node(Node::ArrayPattern | Node::ObjectPattern)
                        )
                    };
                    if !valid {
                        return false;
                    }
                    child = enclosing;
                }
                true
            })
    }

    fn declared<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let mut children = self
            .nodes(tree, at)
            .filter(|child| self.syntax.kind(tree, *child) != Kind::Node(Node::Decorator));
        let element_kind = self.syntax.kind(tree, at);
        let named = if element_kind == Kind::Node(Node::ImportSpecifier) {
            children.last()
        } else if matches!(
            element_kind,
            Kind::Node(
                Node::FunctionDeclaration | Node::FunctionExpression | Node::TSDeclareFunction
            )
        ) {
            Option::from(self.name_before(
                tree,
                at,
                self.token(tree, at, TokenSpelling(OPEN_PARAMETERS)),
            ))
        } else if matches!(
            element_kind,
            Kind::Node(Node::ClassDeclaration | Node::ClassExpression)
        ) {
            Option::from(self.name_before(tree, at, self.token(tree, at, TokenSpelling(EXTENDS))))
        } else if matches!(
            element_kind,
            Kind::Node(
                Node::MethodDefinition
                    | Node::PropertyDefinition
                    | Node::AccessorProperty
                    | Node::TSPropertySignature
                    | Node::TSMethodSignature
            )
        ) && matches!(
            self.token(tree, at, TokenSpelling(OPEN_COMPUTED)),
            super::types::FoundToken::Present(_)
        ) {
            None
        } else {
            children.next()
        };
        named
            .into_iter()
            .flat_map(move |child| self.bindings(tree, child))
    }

    fn declaration_kind(&self, tree: &TypeScriptFile<'_>, at: Position) -> DeclarationKind {
        let element_kind = self.syntax.kind(tree, at);
        if matches!(
            element_kind,
            Kind::Node(
                Node::FunctionDeclaration | Node::TSDeclareFunction | Node::FunctionExpression
            )
        ) {
            return DeclarationKind::Function;
        }
        if matches!(
            element_kind,
            Kind::Node(Node::ClassDeclaration | Node::ClassExpression)
        ) {
            return DeclarationKind::Class;
        }
        if element_kind == Kind::Node(Node::TSInterfaceDeclaration) {
            return DeclarationKind::Interface;
        }
        if element_kind == Kind::Node(Node::TSTypeAliasDeclaration) {
            return DeclarationKind::TypeAlias;
        }
        if element_kind == Kind::Node(Node::TSTypeParameter) {
            return DeclarationKind::TypeParameter;
        }
        if element_kind == Kind::Node(Node::TSEnumDeclaration) {
            return DeclarationKind::Enum;
        }
        if element_kind == Kind::Node(Node::TSEnumMember) {
            return DeclarationKind::EnumMember;
        }
        if element_kind == Kind::Node(Node::TSModuleDeclaration) {
            return DeclarationKind::Namespace;
        }
        if matches!(
            element_kind,
            Kind::Node(
                Node::ImportSpecifier
                    | Node::ImportDefaultSpecifier
                    | Node::ImportNamespaceSpecifier
            )
        ) {
            return DeclarationKind::Import;
        }
        if matches!(
            element_kind,
            Kind::Node(Node::MethodDefinition | Node::TSMethodSignature)
        ) {
            return DeclarationKind::Method;
        }
        if element_kind == Kind::Node(Node::LabeledStatement) {
            return DeclarationKind::Label;
        }
        if matches!(
            element_kind,
            Kind::Node(
                Node::PropertyDefinition | Node::AccessorProperty | Node::TSPropertySignature
            )
        ) {
            return DeclarationKind::Property;
        }
        if element_kind == Kind::Node(Node::VariableDeclarator)
            && self
                .syntax
                .children(tree, self.syntax.parent(tree, at))
                .any(|child| {
                    (self.syntax.kind(tree, child) == Kind::Token(Token::Keyword)
                        && self.text(tree, child).0 == CONSTANT)
                        || (self.syntax.kind(tree, child) == Kind::Token(Token::Identifier)
                            && self.text(tree, child).0 == USING)
                })
        {
            return DeclarationKind::Constant;
        }
        DeclarationKind::Variable
    }

    fn referenced(&self, tree: &TypeScriptFile<'_>, at: Position) -> NameReference {
        let enclosing = self.syntax.parent(tree, at);
        let parent_kind = self.syntax.kind(tree, enclosing);
        if matches!(
            parent_kind,
            Kind::Node(
                Node::ImportSpecifier
                    | Node::ImportDefaultSpecifier
                    | Node::ImportNamespaceSpecifier
                    | Node::MemberExpression
                    | Node::TSQualifiedName
            )
        ) {
            return NameReference::Binding;
        }
        if parent_kind == Kind::Node(Node::Property)
            && self.nodes(tree, enclosing).last() != Some(at)
            && matches!(
                self.token(tree, enclosing, TokenSpelling(OPEN_COMPUTED)),
                super::types::FoundToken::Absent
            )
        {
            return NameReference::Binding;
        }
        let mut ancestor = enclosing;
        loop {
            if matches!(
                self.syntax.kind(tree, ancestor),
                Kind::Node(
                    Node::VariableDeclarator
                        | Node::FunctionDeclaration
                        | Node::FunctionExpression
                        | Node::TSDeclareFunction
                        | Node::ClassDeclaration
                        | Node::ClassExpression
                        | Node::TSTypeAliasDeclaration
                        | Node::TSInterfaceDeclaration
                        | Node::TSEnumDeclaration
                        | Node::TSModuleDeclaration
                        | Node::TSTypeParameter
                        | Node::MethodDefinition
                        | Node::PropertyDefinition
                        | Node::AccessorProperty
                        | Node::TSPropertySignature
                        | Node::TSMethodSignature
                        | Node::TSEnumMember
                )
            ) && self.declared(tree, ancestor).any(|binding| binding == at)
            {
                return NameReference::Binding;
            }
            if self
                .parameters(tree, ancestor)
                .any(|parameter| self.bindings(tree, parameter).any(|binding| binding == at))
            {
                return NameReference::Binding;
            }
            if ancestor == self.syntax.parent(tree, ancestor) {
                break;
            }
            ancestor = self.syntax.parent(tree, ancestor);
        }
        NameReference::Use
    }

    fn assignment(&self, tree: &TypeScriptFile<'_>, at: Position) -> super::types::FoundAssignment {
        let mut children = self.nodes(tree, at);
        let Some(binding) = children.next() else {
            return super::types::FoundAssignment::Absent;
        };
        let Some(value) = children.last() else {
            return super::types::FoundAssignment::Absent;
        };
        let has_string = self
            .syntax
            .children(tree, value)
            .any(|child| self.syntax.kind(tree, child) == Kind::Token(Token::String));
        has_string.then_some(Assignment { binding, value }).into()
    }

    fn bases<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let interface = self.syntax.kind(tree, at) == Kind::Node(Node::TSInterfaceDeclaration);
        let extends = Option::from(self.token(tree, at, TokenSpelling(EXTENDS)))
            .map(|child| self.syntax.end_of(tree, child));
        self.nodes(tree, at).filter(move |child| {
            if interface {
                return self.syntax.kind(tree, *child) == Kind::Node(Node::TSInterfaceHeritage);
            }
            matches!(
                self.syntax.kind(tree, *child),
                Kind::Node(Node::TSClassImplements)
            ) || (extends.is_some_and(|from| self.syntax.start_of(tree, *child) >= from)
                && !matches!(
                    self.syntax.kind(tree, *child),
                    Kind::Node(Node::ClassBody | Node::TSTypeParameterInstantiation)
                ))
        })
    }
    type ParameterRows<'a, Out: RowsServicePort<ParameterRow> + 'a>
        = NameFactsService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;
    type AnnotatesRows<'a, Out: RowsServicePort<AnnotatesRow> + 'a>
        = NameFactsService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;
    type InheritsRows<'a, Out: RowsServicePort<InheritsRow> + 'a>
        = NameFactsService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;
}

impl<I, V, S, A, Terms, Out: RowsServicePort<ParameterRow>> ParameterRowsServicePort
    for NameFactsService<&NameFactsService<I, V, S, A, Terms>, (), (), (), (), &mut Out>
where
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    fn parameter_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameWriter.parameter_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::FunctionDeclaration),
                    Kind::Node(Node::FunctionExpression),
                    Kind::Node(Node::ArrowFunctionExpression),
                    Kind::Node(Node::TSDeclareFunction),
                    Kind::Node(Node::TSEmptyBodyFunctionExpression),
                ],
            ) {
                for (ordinal, parameter) in reader.parameters(file, at).enumerate() {
                    rows.write(ParameterRow {
                        id: reader.views.node_cell(file, parameter),
                        kind: reader.syntax.parameter_kind(file, parameter),
                        refinement: reader.syntax.kind_symbol(file, &mut words, parameter),
                        name: reader.parameter_name(file, &mut words, parameter),
                        ordinal: Integer::from(i64::try_from(ordinal).unwrap_or(i64::MAX)),
                        owner: reader.views.node_cell(file, at),
                        file: file.file,
                        span: reader.views.span_at(file, parameter),
                    });
                }
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<I, V, S, A, Terms, Out: RowsServicePort<AnnotatesRow>> AnnotatesRowsServicePort
    for NameFactsService<&NameFactsService<I, V, S, A, Terms>, (), (), (), (), &mut Out>
where
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    fn annotates_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameWriter.annotates_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader
                .views
                .of_kinds(file, &[Kind::Node(Node::TSTypeAnnotation)])
            {
                let Some(annotation) = reader.nodes(file, at).next() else {
                    continue;
                };
                rows.write(AnnotatesRow {
                    occurrence: reader.views.node_cell(file, at),
                    owner: reader.views.node_cell(file, reader.syntax.parent(file, at)),
                    annotation: reader.written(file, &mut words, annotation),
                    file: file.file,
                    span: reader.views.span_at(file, annotation),
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<I, V, S, A, Terms, Out: RowsServicePort<InheritsRow>> InheritsRowsServicePort
    for NameFactsService<&NameFactsService<I, V, S, A, Terms>, (), (), (), (), &mut Out>
where
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    fn inherits_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NameWriter.inherits_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::ClassDeclaration),
                    Kind::Node(Node::ClassExpression),
                    Kind::Node(Node::TSInterfaceDeclaration),
                ],
            ) {
                for base in reader.bases(file, at) {
                    rows.write(InheritsRow {
                        occurrence: reader.views.node_cell(file, base),
                        declaration: reader.views.node_cell(file, at),
                        target: reader.target(file, &mut words, base),
                        file: file.file,
                        span: reader.views.span_at(file, base),
                    });
                }
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for NameFactsService<&'a Worker, (), (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            assembly: (),
            terms: (),
        }
    }
}
