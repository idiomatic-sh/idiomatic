//! Implementation of `Definitions`.

use super::constants::{
    ALIAS, CONSTANT, DEFINED_TYPE, EMBEDDED_FIELD, FIELD, FUNCTION, IMPORT, INTERFACE,
    INTERFACE_METHOD, LABEL, METHOD, RANGE_VARIABLE, SHORT_VARIABLE, STRUCT, TYPE_PARAMETER,
    TYPE_SWITCH_VARIABLE, VARIABLE,
};
use super::interface::Definitions;
use super::types::{
    Annotation, Assignment, Declaration, DeclarationShape, Defined, Meaning, NameSpelling,
};
use crate::domain::assignments::interface::{Assignments as _, WriteStatements};
use crate::domain::assignments::service::AssignmentsService;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::go_names::types::Blankness;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::constants::{PARAMETER, RECEIVER, RESULT, VARIADIC};
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::signature_lookup::types::{Listing, SignatureRefinement};
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::spec_lookup::types::{Declares, Underlying};
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::syntax::service::{
    ancestors, before, kind, kind_bits, node_cell, nodes, parent, span_of, spanned, token, word,
};
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::{DeclarationKind, NameText, Position, Rows, Symbol, TreeRead as _};

/// Worker-bound reader for definitions.
#[derive(Debug)]
pub(super) struct DefinitionsService<I, N, T, S, R, C, H, P> {
    /// Worker traversal shared with the other declaration readers.
    readers: DeclarationReaders<R, C, H, P>,
    /// Recorder selected at worker construction.
    instruments: I,
    /// Worker-selected names.
    names: N,
    /// Worker-selected tokens.
    tokens: T,
    /// Worker-selected statements.
    statements: S,
}
impl<
    I,
    N,
    T,
    S,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> DefinitionsService<I, N, T, S, R, C, H, P>
{
    /// Bind this reader once for the worker.
    pub(super) const fn new(
        instruments: I,
        names: N,
        tokens: T,
        statements: S,
        readers: DeclarationReaders<R, C, H, P>,
    ) -> Self {
        Self {
            readers,
            instruments,
            names,
            tokens,
            statements,
        }
    }
    /// The type declaration, or the file, that holds the element at `at`.
    fn holder(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        ancestors(tree, at)
            .find(|each| kind(tree, *each) == Kind::Node(Node::TypeSpec))
            .unwrap_or_else(|| self.readers.scopes.enclosing(tree, at))
    }

    /// What the fields of the list that holds the field at `field` declare.
    fn meaning(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> Option<Meaning> {
        let list = parent(tree, field);
        let listed = self.readers.signatures.listing(tree, list)?;
        let function = || {
            self.readers
                .signatures
                .callable(tree, list)
                .map(|each| each.callable)
        };
        let variadic = || {
            self.readers
                .fields
                .field_type(tree, field)
                .is_some_and(|each| kind(tree, each) == Kind::Node(Node::Ellipsis))
        };
        let (kind, word, owner) = match listed {
            Listing::Members => (DeclarationKind::Property, FIELD, self.holder(tree, field)),
            Listing::Methods => (
                DeclarationKind::Method,
                INTERFACE_METHOD,
                self.holder(tree, field),
            ),
            Listing::Receiver => (DeclarationKind::Parameter, RECEIVER, function()?),
            Listing::Parameters => (
                DeclarationKind::Parameter,
                if variadic() { VARIADIC } else { PARAMETER },
                function()?,
            ),
            Listing::Results => (DeclarationKind::Parameter, RESULT, function()?),
            Listing::TypeParameters => {
                let owner = parent(tree, list);
                let owner = if kind(tree, owner) == Kind::Node(Node::FuncType) {
                    parent(tree, owner)
                } else {
                    owner
                };
                (DeclarationKind::TypeParameter, TYPE_PARAMETER, owner)
            }
        };
        Some(Meaning { kind, word, owner })
    }
}

/// What a declaration is: its shared kind and Go's word for it.
const fn defined(kind: DeclarationKind, word: SignatureRefinement) -> Defined {
    Defined { kind, word }
}

impl<
    I: ryo_language::Instruments,
    N: GoNamesServicePort,
    T: StringTokenServicePort,
    S: WriteStatements,
    R: FieldsServicePort,
    C: ScopeLookupServicePort,
    H: SignatureLookupServicePort,
    P: SpecLookupServicePort,
> Definitions for DefinitionsService<I, N, T, S, R, C, H, P>
{
    fn defines_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::DefinesRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DefinitionsService.defines_rows)
            )));
        for wanted in [
            Kind::Node(Node::FuncDecl),
            Kind::Node(Node::TypeSpec),
            Kind::Node(Node::ValueSpec),
            Kind::Node(Node::ImportSpec),
            Kind::Node(Node::Field),
            Kind::Node(Node::AssignStmt),
            Kind::Node(Node::RangeStmt),
            Kind::Node(Node::LabeledStmt),
        ] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                for declared in self.declarations(tree, at) {
                    let Some(name) = self.declared_name(tree, words, &declared) else {
                        continue;
                    };
                    rows.write(ryo_language::DefinesRow {
                        id: node_cell(tree, at),
                        kind: declared.defined.kind,
                        refinement: self.word(words, declared.defined.word),
                        name,
                        owner: node_cell(tree, declared.owner),
                        file: tree.file,
                        span: span_of(tree, declared.named),
                    });
                }
            }
        }
        self.instruments.leave(mark, &[]);
    }

    fn assigns_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::AssignsRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DefinitionsService.assigns_rows)
            )));
        self.statements.statement_rows(tree, rows);
        for &at in tree
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::ValueSpec)))
        {
            for assigned in self.initializers(tree, at) {
                rows.write(ryo_language::AssignsRow {
                    occurrence: node_cell(tree, at),
                    binding: node_cell(tree, assigned.binding),
                    value: node_cell(tree, assigned.value),
                    owner: self.readers.scopes.owner(tree, at),
                    file: tree.file,
                    span: span_of(tree, assigned.value),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }

    fn annotates_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::AnnotatesRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DefinitionsService.annotates_rows)
            )));
        for wanted in [Kind::Node(Node::Field), Kind::Node(Node::ValueSpec)] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                for annotated in self.annotations(tree, at) {
                    rows.write(ryo_language::AnnotatesRow {
                        occurrence: node_cell(tree, annotated.annotation),
                        owner: node_cell(tree, annotated.target),
                        annotation: spanned(tree, words, annotated.annotation),
                        file: tree.file,
                        span: span_of(tree, annotated.annotation),
                    });
                }
            }
        }
        self.instruments.leave(mark, &[]);
    }

    fn word(
        &self,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        text: SignatureRefinement,
    ) -> Symbol {
        word(symbols, NameText::from(text.0))
    }

    fn shape(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> DeclarationShape {
        match kind(tree, at) {
            Kind::Node(Node::FuncDecl) => DeclarationShape::Function,
            Kind::Node(Node::TypeSpec) => DeclarationShape::Type,
            Kind::Node(Node::ValueSpec) => DeclarationShape::Values,
            Kind::Node(Node::ImportSpec) => DeclarationShape::Import,
            Kind::Node(Node::Field) => DeclarationShape::Field,
            Kind::Node(Node::AssignStmt | Node::RangeStmt) => DeclarationShape::Variables,
            Kind::Node(Node::LabeledStmt) => DeclarationShape::Label,
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => DeclarationShape::Nothing,
        }
    }

    fn function_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration> {
        let parts = self.readers.signatures.signature(tree, at);
        let name = parts
            .name
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)?;
        let (kind, word) = if parts.receiver.is_some() {
            (DeclarationKind::Method, METHOD)
        } else {
            (DeclarationKind::Function, FUNCTION)
        };
        Some(Declaration {
            defined: defined(kind, word),
            written: NameSpelling::Identifier,
            owner: self.readers.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn label_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration> {
        let name = nodes(tree, at)
            .next()
            .filter(|each| kind(tree, *each) == Kind::Node(Node::Ident))
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)?;
        Some(Declaration {
            defined: defined(DeclarationKind::Label, LABEL),
            written: NameSpelling::Identifier,
            owner: self.readers.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn type_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration> {
        let name = self
            .readers
            .specs
            .name(tree, at)
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)?;
        let (kind, word) = match self.readers.specs.underlying(tree, at) {
            Underlying::Structure => (DeclarationKind::Struct, STRUCT),
            Underlying::Interface => (DeclarationKind::Interface, INTERFACE),
            Underlying::Alias => (DeclarationKind::TypeAlias, ALIAS),
            Underlying::Other => (DeclarationKind::Type, DEFINED_TYPE),
        };
        Some(Declaration {
            defined: defined(kind, word),
            written: NameSpelling::Identifier,
            owner: self.readers.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn value_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let (kind, word) = match self.readers.specs.declares(tree, at) {
            Some(Declares::Constants) => (DeclarationKind::Constant, CONSTANT),
            Some(Declares::Variables | Declares::Types | Declares::Imports) | None => {
                (DeclarationKind::Variable, VARIABLE)
            }
        };
        let owner = self.readers.scopes.enclosing(tree, at);
        self.readers
            .specs
            .names(tree, at)
            .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)
            .map(move |named| Declaration {
                defined: defined(kind, word),
                written: NameSpelling::Identifier,
                owner,
                named,
            })
    }

    fn import_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration> {
        if self
            .readers
            .specs
            .import_name(tree, at)
            .is_some_and(|each| self.names.blankness(tree, each) == Blankness::Blank)
        {
            return None;
        }
        Some(Declaration {
            defined: defined(DeclarationKind::Import, IMPORT),
            written: NameSpelling::Import,
            owner: self.readers.scopes.enclosing(tree, at),
            named: self
                .readers
                .specs
                .import_name(tree, at)
                .or_else(|| self.readers.specs.import_path(tree, at))
                .unwrap_or(at),
        })
    }

    fn field_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let meant = self.meaning(tree, at);
        let identified = meant.into_iter().flat_map(move |meant| {
            self.readers
                .fields
                .field_names(tree, at)
                .filter(|each| self.names.blankness(tree, *each) == Blankness::Named)
                .map(move |named| Declaration {
                    defined: defined(meant.kind, meant.word),
                    written: NameSpelling::Identifier,
                    owner: meant.owner,
                    named,
                })
        });
        let embedded = meant
            .filter(|meant| meant.kind == DeclarationKind::Property)
            .filter(|_| self.readers.fields.field_names(tree, at).next().is_none())
            .and_then(|meant| {
                self.readers
                    .fields
                    .field_type(tree, at)
                    .map(|named| Declaration {
                        defined: defined(DeclarationKind::Property, EMBEDDED_FIELD),
                        written: NameSpelling::Embedded,
                        owner: meant.owner,
                        named,
                    })
            });
        identified.chain(embedded)
    }

    fn variable_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let declares = AssignmentsService
            .operator(tree, at)
            .is_some_and(|each| each.token == Token::Define);
        let word = if kind(tree, at) == Kind::Node(Node::RangeStmt) {
            RANGE_VARIABLE
        } else if kind(tree, parent(tree, at)) == Kind::Node(Node::TypeSwitchStmt) {
            TYPE_SWITCH_VARIABLE
        } else {
            SHORT_VARIABLE
        };
        let owner = self.readers.scopes.enclosing(tree, at);
        AssignmentsService
            .left(tree, at)
            .filter(move |each| {
                declares
                    && kind(tree, *each) == Kind::Node(Node::Ident)
                    && self.names.blankness(tree, *each) == Blankness::Named
            })
            .map(move |named| Declaration {
                defined: defined(DeclarationKind::Variable, word),
                written: NameSpelling::Identifier,
                owner,
                named,
            })
    }

    fn declared_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        declaration: &Declaration,
    ) -> Option<Symbol> {
        match declaration.written {
            NameSpelling::Identifier => self.names.name_of(tree, symbols, declaration.named),
            NameSpelling::Embedded => self.names.embedded_name(tree, symbols, declaration.named),
            NameSpelling::Import => Some(self.names.import_binding(
                tree,
                symbols,
                parent(tree, declaration.named),
            )),
        }
    }

    fn annotations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Annotation> + 'a {
        let listed = (kind(tree, at) == Kind::Node(Node::Field))
            .then(|| self.readers.signatures.listing(tree, parent(tree, at)))
            .flatten();
        let field_type = matches!(
            listed,
            Some(Listing::Members | Listing::Receiver | Listing::Parameters | Listing::Results)
        )
        .then(|| self.readers.fields.field_type(tree, at))
        .flatten();
        let spec_type = (kind(tree, at) == Kind::Node(Node::ValueSpec))
            .then(|| self.readers.specs.value_type(tree, at))
            .flatten();
        let fields = field_type.into_iter().flat_map(move |annotation| {
            let mut named = self.readers.fields.field_names(tree, at).peekable();
            let unnamed = named.peek().is_none().then_some(Annotation {
                annotation,
                target: at,
            });
            named
                .map(move |target| Annotation { annotation, target })
                .chain(unnamed)
        });
        let specs = spec_type.into_iter().flat_map(move |annotation| {
            self.readers
                .specs
                .names(tree, at)
                .map(move |target| Annotation { annotation, target })
        });
        fields.chain(specs)
    }

    fn initializers<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Assignment> + 'a {
        let assign = token(tree, at, Token::Assign);
        self.readers
            .specs
            .names(tree, at)
            .zip(nodes(tree, at).skip_while(move |each| {
                assign.is_none_or(|assign| before(tree, *each, assign) == SiblingOrder::Before)
            }))
            .filter(move |(binding, value)| {
                kind(tree, *binding) == Kind::Node(Node::Ident)
                    && self.tokens.string_token(tree, *value).is_some()
            })
            .map(|(binding, value)| Assignment { binding, value })
    }

    fn declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let shaped = self.shape(tree, at);
        let one = match shaped {
            DeclarationShape::Function => self.function_declaration(tree, at),
            DeclarationShape::Type => self.type_declaration(tree, at),
            DeclarationShape::Import => self.import_declaration(tree, at),
            DeclarationShape::Label => self.label_declaration(tree, at),
            DeclarationShape::Values
            | DeclarationShape::Field
            | DeclarationShape::Variables
            | DeclarationShape::Nothing => None,
        };
        let values =
            (shaped == DeclarationShape::Values).then(|| self.value_declarations(tree, at));
        let fields = (shaped == DeclarationShape::Field).then(|| self.field_declarations(tree, at));
        let variables =
            (shaped == DeclarationShape::Variables).then(|| self.variable_declarations(tree, at));
        one.into_iter()
            .chain(values.into_iter().flatten())
            .chain(fields.into_iter().flatten())
            .chain(variables.into_iter().flatten())
    }
}
