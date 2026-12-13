//! Implementation of `NameFacts`: names, bindings, parameters, and heritage from TypeScript trees.

use super::constants::{
    BLOCK_COMMENT, BLOCK_END, CLOSE_PARAMETERS, CONSTANT, EXTENDS, HASHBANG, LINE_COMMENT,
    OPEN_COMPUTED, OPEN_PARAMETERS, SELECTION, USING,
};
use super::interface::NameFacts;
use super::types::NameWriter;
use super::types::{Assignment, NameReference, TokenSpelling};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::Integer;
use ryo_language::{
    DeclarationKind, NameText, Position, Symbol, Terms as _, TermsService,
    unknown_reason_from_le_bytes,
};

/// Stateless service implementing `NameFacts`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NameFactsService;

/// No-substitution template literal's cooked value, decoded on its token.
fn template(
    tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
    symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<Symbol> {
    let mut parts = NameFactsService.nodes(tree, at);
    let quasi = parts.next().filter(|_| parts.next().is_none())?;
    let token = SyntaxReadingService
        .children(tree, quasi)
        .find(|child| SyntaxReadingService.kind(tree, *child) == Kind::Token(Token::Template))?;
    SyntaxReadingService
        .decoded_of(tree, token)
        .map(|value| SyntaxReadingService.derived(symbols, value))
}

impl NameFacts for NameFactsService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = NameWriter<'i, I>;
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        NameWriter { instruments }
    }

    fn nodes<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        SyntaxReadingService
            .children(tree, at)
            .filter(|child| matches!(SyntaxReadingService.kind(tree, *child), Kind::Node(_)))
    }

    fn text<'a>(
        &self,
        tree: &TypeScriptFile<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> TokenSpelling<'a> {
        TokenSpelling(<&str>::from(SyntaxReadingService.written(tree, at)))
    }

    fn written(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        SyntaxReadingService.derived(symbols, NameText::from(self.text(tree, at).0))
    }

    fn unknown(&self) -> Symbol {
        TermsService.unknown_symbol(unknown_reason_from_le_bytes((0_u8).to_le_bytes()))
    }

    fn identifier(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        if SyntaxReadingService.kind(tree, at) == Kind::Node(Node::Literal)
            && let Some(value) = self.string(tree, symbols, at)
        {
            return value;
        }
        let token = SyntaxReadingService.children(tree, at).find(|child| {
            matches!(
                SyntaxReadingService.kind(tree, *child),
                Kind::Token(Token::Identifier | Token::PrivateIdentifier | Token::Keyword)
            )
        });
        match token {
            None => self.written(tree, symbols, at),
            Some(token) => match SyntaxReadingService.decoded_of(tree, token) {
                None => SyntaxReadingService.spelling(tree, symbols, token),
                Some(value) => SyntaxReadingService.derived(symbols, value),
            },
        }
    }

    fn string(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol> {
        if SyntaxReadingService.kind(tree, at) == Kind::Node(Node::TemplateLiteral) {
            return template(tree, symbols, at);
        }
        let token = SyntaxReadingService.children(tree, at).find(|child| {
            matches!(
                SyntaxReadingService.kind(tree, *child),
                Kind::Token(Token::String | Token::JsxText)
            )
        })?;
        Some(SyntaxReadingService.decoded_of(tree, token).map_or_else(
            || self.unknown(),
            |value| SyntaxReadingService.derived(symbols, value),
        ))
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
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        spelling: TokenSpelling<'_>,
    ) -> Option<Position> {
        SyntaxReadingService
            .children(tree, at)
            .find(|child| self.text(tree, *child).0 == spelling.0)
    }

    fn name_before(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        before: Option<Position>,
    ) -> Option<Position> {
        self.nodes(tree, at).find(|child| {
            SyntaxReadingService.kind(tree, *child) == Kind::Node(Node::Identifier)
                && before.is_none_or(|limit| {
                    SyntaxReadingService.start_of(tree, *child)
                        < SyntaxReadingService.start_of(tree, limit)
                })
        })
    }

    fn target(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        let element_kind = SyntaxReadingService.kind(tree, at);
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
            if self.token(tree, at, TokenSpelling(OPEN_COMPUTED)).is_some() {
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
            let mark = SyntaxReadingService.begin_name(symbols);
            SyntaxReadingService.push_name(symbols, left);
            SyntaxReadingService.push_text(symbols, NameText::from(SELECTION));
            SyntaxReadingService.push_name(symbols, right);
            return SyntaxReadingService.end_name(symbols, mark);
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
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let callable = matches!(
            SyntaxReadingService.kind(tree, at),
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
            let open = NameFactsService
                .token(tree, at, TokenSpelling(OPEN_PARAMETERS))
                .map(|child| SyntaxReadingService.end_of(tree, child));
            let mut depth = 0_i32;
            let close = SyntaxReadingService
                .children(tree, at)
                .filter(|child| {
                    [OPEN_PARAMETERS, CLOSE_PARAMETERS]
                        .contains(&NameFactsService.text(tree, *child).0)
                })
                .find(|child| {
                    let opening = NameFactsService.text(tree, *child).0 == OPEN_PARAMETERS;
                    depth += if opening { 1_i32 } else { -1_i32 };
                    depth == 0_i32
                })
                .map(|child| SyntaxReadingService.start_of(tree, child));
            let first = NameFactsService.nodes(tree, at).next();
            NameFactsService
                .nodes(tree, at)
                .filter(move |child| match (open, close) {
                    (Some(open), Some(close)) => {
                        SyntaxReadingService.start_of(tree, *child) >= open
                            && SyntaxReadingService.end_of(tree, *child) <= close
                    }
                    (Some(_) | None, None) | (None, Some(_)) => {
                        SyntaxReadingService.kind(tree, at)
                            == Kind::Node(Node::ArrowFunctionExpression)
                            && Some(*child) == first
                    }
                })
        })
    }

    fn parameter_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        let element_kind = SyntaxReadingService.kind(tree, at);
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
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        (u32::from(at)..=u32::from(SyntaxReadingService.last(tree, at)))
            .map(Position::from)
            .filter(move |candidate| {
                if !matches!(
                    SyntaxReadingService.kind(tree, *candidate),
                    Kind::Node(Node::Identifier | Node::PrivateIdentifier | Node::Literal)
                ) {
                    return false;
                }
                let mut child = *candidate;
                while child != at {
                    let enclosing = SyntaxReadingService.parent(tree, child);
                    let enc_kind = SyntaxReadingService.kind(tree, enclosing);
                    let valid = if matches!(
                        enc_kind,
                        Kind::Node(
                            Node::RestElement | Node::AssignmentPattern | Node::TSParameterProperty
                        )
                    ) {
                        NameFactsService.nodes(tree, enclosing).next() == Some(child)
                    } else if enc_kind == Kind::Node(Node::Property) {
                        NameFactsService.nodes(tree, enclosing).last() == Some(child)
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
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let mut children = self
            .nodes(tree, at)
            .filter(|child| SyntaxReadingService.kind(tree, *child) != Kind::Node(Node::Decorator));
        let element_kind = SyntaxReadingService.kind(tree, at);
        let named = if element_kind == Kind::Node(Node::ImportSpecifier) {
            children.last()
        } else if matches!(
            element_kind,
            Kind::Node(
                Node::FunctionDeclaration | Node::FunctionExpression | Node::TSDeclareFunction
            )
        ) {
            self.name_before(
                tree,
                at,
                self.token(tree, at, TokenSpelling(OPEN_PARAMETERS)),
            )
        } else if matches!(
            element_kind,
            Kind::Node(Node::ClassDeclaration | Node::ClassExpression)
        ) {
            self.name_before(tree, at, self.token(tree, at, TokenSpelling(EXTENDS)))
        } else if matches!(
            element_kind,
            Kind::Node(
                Node::MethodDefinition
                    | Node::PropertyDefinition
                    | Node::AccessorProperty
                    | Node::TSPropertySignature
                    | Node::TSMethodSignature
            )
        ) && self.token(tree, at, TokenSpelling(OPEN_COMPUTED)).is_some()
        {
            None
        } else {
            children.next()
        };
        named
            .into_iter()
            .flat_map(move |child| NameFactsService.bindings(tree, child))
    }

    fn declaration_kind(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> DeclarationKind {
        let element_kind = SyntaxReadingService.kind(tree, at);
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
            && SyntaxReadingService
                .children(tree, SyntaxReadingService.parent(tree, at))
                .any(|child| {
                    (SyntaxReadingService.kind(tree, child) == Kind::Token(Token::Keyword)
                        && self.text(tree, child).0 == CONSTANT)
                        || (SyntaxReadingService.kind(tree, child)
                            == Kind::Token(Token::Identifier)
                            && self.text(tree, child).0 == USING)
                })
        {
            return DeclarationKind::Constant;
        }
        DeclarationKind::Variable
    }

    fn referenced(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameReference {
        let enclosing = SyntaxReadingService.parent(tree, at);
        let parent_kind = SyntaxReadingService.kind(tree, enclosing);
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
            && self
                .token(tree, enclosing, TokenSpelling(OPEN_COMPUTED))
                .is_none()
        {
            return NameReference::Binding;
        }
        let mut ancestor = enclosing;
        loop {
            if matches!(
                SyntaxReadingService.kind(tree, ancestor),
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
            if ancestor == SyntaxReadingService.parent(tree, ancestor) {
                break;
            }
            ancestor = SyntaxReadingService.parent(tree, ancestor);
        }
        NameReference::Use
    }

    fn assignment(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Assignment> {
        let mut children = self.nodes(tree, at);
        let binding = children.next()?;
        let value = children.last()?;
        let has_string = SyntaxReadingService
            .children(tree, value)
            .any(|child| SyntaxReadingService.kind(tree, child) == Kind::Token(Token::String));
        has_string.then_some(Assignment { binding, value })
    }

    fn bases<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let interface =
            SyntaxReadingService.kind(tree, at) == Kind::Node(Node::TSInterfaceDeclaration);
        let extends = self
            .token(tree, at, TokenSpelling(EXTENDS))
            .map(|child| SyntaxReadingService.end_of(tree, child));
        self.nodes(tree, at).filter(move |child| {
            if interface {
                return SyntaxReadingService.kind(tree, *child)
                    == Kind::Node(Node::TSInterfaceHeritage);
            }
            matches!(
                SyntaxReadingService.kind(tree, *child),
                Kind::Node(Node::TSClassImplements)
            ) || (extends.is_some_and(|from| SyntaxReadingService.start_of(tree, *child) >= from)
                && !matches!(
                    SyntaxReadingService.kind(tree, *child),
                    Kind::Node(Node::ClassBody | Node::TSTypeParameterInstantiation)
                ))
        })
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteNameFacts for NameWriter<'_, I> {
    fn parameter_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NameWriter.parameter_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::FunctionDeclaration),
                    Kind::Node(Node::FunctionExpression),
                    Kind::Node(Node::ArrowFunctionExpression),
                    Kind::Node(Node::TSDeclareFunction),
                    Kind::Node(Node::TSEmptyBodyFunctionExpression),
                ],
            ) {
                for (ordinal, parameter) in NameFactsService.parameters(file, at).enumerate() {
                    rows.write(ryo_language::ParameterRow {
                        id: FileViewService.node_cell(file, parameter),
                        kind: SyntaxReadingService.parameter_kind(file, parameter),
                        refinement: SyntaxReadingService.kind_symbol(file, &mut words, parameter),
                        name: NameFactsService.parameter_name(file, &mut words, parameter),
                        ordinal: Integer::from(i64::try_from(ordinal).unwrap_or(i64::MAX)),
                        owner: FileViewService.node_cell(file, at),
                        file: file.file,
                        span: FileViewService.span_at(file, parameter),
                    });
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn annotates_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::AnnotatesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NameWriter.annotates_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(file, &[Kind::Node(Node::TSTypeAnnotation)]) {
                let Some(annotation) = NameFactsService.nodes(file, at).next() else {
                    continue;
                };
                rows.write(ryo_language::AnnotatesRow {
                    occurrence: FileViewService.node_cell(file, at),
                    owner: FileViewService.node_cell(file, SyntaxReadingService.parent(file, at)),
                    annotation: NameFactsService.written(file, &mut words, annotation),
                    file: file.file,
                    span: FileViewService.span_at(file, annotation),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn inherits_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::InheritsRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NameWriter.inherits_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::ClassDeclaration),
                    Kind::Node(Node::ClassExpression),
                    Kind::Node(Node::TSInterfaceDeclaration),
                ],
            ) {
                for base in NameFactsService.bases(file, at) {
                    rows.write(ryo_language::InheritsRow {
                        occurrence: FileViewService.node_cell(file, base),
                        declaration: FileViewService.node_cell(file, at),
                        target: NameFactsService.target(file, &mut words, base),
                        file: file.file,
                        span: FileViewService.span_at(file, base),
                    });
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
}
