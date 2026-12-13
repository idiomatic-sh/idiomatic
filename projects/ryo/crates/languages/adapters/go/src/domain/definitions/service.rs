//! Implementation of `Definitions`.

use super::constants::{
    ALIAS, CONSTANT, DEFINED_TYPE, EMBEDDED_FIELD, FIELD, FUNCTION, IMPORT, INTERFACE,
    INTERFACE_METHOD, LABEL, METHOD, RANGE_VARIABLE, SHORT_VARIABLE, STRUCT, TYPE_PARAMETER,
    TYPE_SWITCH_VARIABLE, VARIABLE,
};
use super::interface::Definitions;
use super::types::{
    Annotation, Assignment, Binding, Declaration, DeclarationShape, Defined, Meaning, NameSpelling,
};
use crate::domain::assignments::interface::Assignments;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNames;
use crate::domain::go_names::types::Blankness;
use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::Roles;
use crate::domain::scopes::interface::Scopes;
use crate::domain::signatures::constants::{PARAMETER, RECEIVER, RESULT, VARIADIC};
use crate::domain::signatures::interface::Signatures;
use crate::domain::signatures::types::{Listing, SignatureRefinement};
use crate::domain::specs::interface::Specs;
use crate::domain::specs::types::{Declares, Underlying};
use crate::domain::syntax::interface::ReadSyntax as _;
use crate::domain::syntax::interface::ReadWords as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::{DeclarationKind, NameText, Position, Rows, Symbol, TreeRead as _};

/// Provider-bound Definitions operations.
#[derive(Clone, Debug)]
pub(crate) struct DefinitionsService<I, A, N, R, S, G, P> {
    /// Selected instruments for this provider.
    instruments: I,
    /// Selected assignments for this provider.
    assignments: A,
    /// Selected names for this provider.
    names: N,
    /// Selected roles for this provider.
    roles: R,
    /// Selected scopes for this provider.
    scopes: S,
    /// Selected signatures for this provider.
    signatures: G,
    /// Selected specs for this provider.
    specs: P,
}

impl<
    I: ryo_language::Instruments,
    A: Assignments,
    N: GoNames,
    R: Roles,
    S: Scopes,
    G: Signatures,
    P: Specs,
> DefinitionsService<I, A, N, R, S, G, P>
{
    /// Bind the worker instruments and readers at provider construction.
    pub(crate) const fn new(
        instruments: I,
        assignments: A,
        names: N,
        roles: R,
        scopes: S,
        signatures: G,
        specs: P,
    ) -> Self {
        Self {
            instruments,
            assignments,
            names,
            roles,
            scopes,
            signatures,
            specs,
        }
    }

    /// The name of the function whose function type is at `function_type`.
    fn signature_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        function_type: Position,
    ) -> Option<Position> {
        self.signatures
            .signature(tree, tree.parent(function_type))
            .name
    }

    /// Whether the assignment or `range` clause at `at` declares what it assigns to: it uses `:=`.
    fn defines(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        self.assignments
            .operator(tree, at)
            .filter(|each| each.token == Token::Define)
            .map(|each| each.at)
    }
    /// The type declaration, or the file, that holds the element at `at`.
    fn holder(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        tree.ancestors(at)
            .find(|each| tree.kind(*each) == Kind::Node(Node::TypeSpec))
            .unwrap_or_else(|| self.scopes.enclosing(tree, at))
    }

    /// What the fields of the list that holds the field at `field` declare.
    fn meaning(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> Option<Meaning> {
        let list = tree.parent(field);
        let listed = self.signatures.listing(tree, list)?;
        let function = || {
            self.signatures
                .callable(tree, list)
                .map(|each| each.callable)
        };
        let variadic = || {
            self.roles
                .field_type(tree, field)
                .is_some_and(|each| tree.kind(each) == Kind::Node(Node::Ellipsis))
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
                let owner = tree.parent(list);
                let owner = if tree.kind(owner) == Kind::Node(Node::FuncType) {
                    tree.parent(owner)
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
    A: Assignments,
    N: GoNames,
    R: Roles,
    S: Scopes,
    G: Signatures,
    P: Specs,
> Definitions for DefinitionsService<I, A, N, R, S, G, P>
{
    fn binding(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        holder: Position,
        ident: Position,
    ) -> Binding {
        match tree.kind(holder) {
            Kind::Node(Node::Field)
                if self
                    .roles
                    .field_names(tree, holder)
                    .any(|each| each == ident) =>
            {
                Binding::Declared
            }
            Kind::Node(Node::ValueSpec)
                if self.specs.names(tree, holder).any(|each| each == ident) =>
            {
                Binding::Declared
            }
            Kind::Node(Node::ImportSpec) if self.specs.import_name(tree, holder) == Some(ident) => {
                Binding::Declared
            }
            Kind::Node(Node::TypeSpec) if self.specs.name(tree, holder) == Some(ident) => {
                Binding::Declared
            }
            Kind::Node(Node::FuncType) if self.signature_name(tree, holder) == Some(ident) => {
                Binding::Declared
            }
            Kind::Node(Node::AssignStmt | Node::RangeStmt)
                if self.defines(tree, holder).is_some()
                    && self
                        .assignments
                        .left(tree, holder)
                        .any(|each| each == ident) =>
            {
                Binding::Declared
            }

            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => Binding::Other,
        }
    }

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
                        id: self.scopes.node_id(tree.file, at),
                        kind: declared.defined.kind,
                        refinement: self.word(words, declared.defined.word),
                        name,
                        owner: self.scopes.node_id(tree.file, declared.owner),
                        file: tree.file,
                        span: tree.span_of(declared.named),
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
        self.assignments.statement_rows(tree, rows);
        for &at in tree
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::ValueSpec)))
        {
            for assigned in self.initializers(tree, at) {
                rows.write(ryo_language::AssignsRow {
                    occurrence: self.scopes.node_id(tree.file, at),
                    binding: self.scopes.node_id(tree.file, assigned.binding),
                    value: self.scopes.node_id(tree.file, assigned.value),
                    owner: self.scopes.owner(tree, at),
                    file: tree.file,
                    span: tree.span_of(assigned.value),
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
                        occurrence: self.scopes.node_id(tree.file, annotated.annotation),
                        owner: self.scopes.node_id(tree.file, annotated.target),
                        annotation: tree.spanned(words, annotated.annotation),
                        file: tree.file,
                        span: tree.span_of(annotated.annotation),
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
        symbols.word(NameText::from(text.0))
    }

    fn shape(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> DeclarationShape {
        match tree.kind(at) {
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
        let parts = self.signatures.signature(tree, at);
        let name = parts
            .name
            .filter(move |each| self.names.blankness(tree, *each) == Blankness::Named)?;
        let (kind, word) = if parts.receiver.is_some() {
            (DeclarationKind::Method, METHOD)
        } else {
            (DeclarationKind::Function, FUNCTION)
        };
        Some(Declaration {
            defined: defined(kind, word),
            written: NameSpelling::Identifier,
            owner: self.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn label_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration> {
        let name = tree
            .nodes(at)
            .next()
            .filter(|each| tree.kind(*each) == Kind::Node(Node::Ident))
            .filter(move |each| self.names.blankness(tree, *each) == Blankness::Named)?;
        Some(Declaration {
            defined: defined(DeclarationKind::Label, LABEL),
            written: NameSpelling::Identifier,
            owner: self.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn type_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration> {
        let name = self
            .specs
            .name(tree, at)
            .filter(move |each| self.names.blankness(tree, *each) == Blankness::Named)?;
        let (kind, word) = match self.specs.underlying(tree, at) {
            Underlying::Structure => (DeclarationKind::Struct, STRUCT),
            Underlying::Interface => (DeclarationKind::Interface, INTERFACE),
            Underlying::Alias => (DeclarationKind::TypeAlias, ALIAS),
            Underlying::Other => (DeclarationKind::Type, DEFINED_TYPE),
        };
        Some(Declaration {
            defined: defined(kind, word),
            written: NameSpelling::Identifier,
            owner: self.scopes.enclosing(tree, at),
            named: name,
        })
    }

    fn value_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a {
        let (kind, word) = match self.specs.declares(tree, at) {
            Some(Declares::Constants) => (DeclarationKind::Constant, CONSTANT),
            Some(Declares::Variables | Declares::Types | Declares::Imports) | None => {
                (DeclarationKind::Variable, VARIABLE)
            }
        };
        let owner = self.scopes.enclosing(tree, at);
        self.specs
            .names(tree, at)
            .filter(move |each| self.names.blankness(tree, *each) == Blankness::Named)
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
            .specs
            .import_name(tree, at)
            .is_some_and(|each| self.names.blankness(tree, each) == Blankness::Blank)
        {
            return None;
        }
        Some(Declaration {
            defined: defined(DeclarationKind::Import, IMPORT),
            written: NameSpelling::Import,
            owner: self.scopes.enclosing(tree, at),
            named: self
                .specs
                .import_name(tree, at)
                .or_else(|| self.specs.import_path(tree, at))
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
            self.roles
                .field_names(tree, at)
                .filter(move |each| self.names.blankness(tree, *each) == Blankness::Named)
                .map(move |named| Declaration {
                    defined: defined(meant.kind, meant.word),
                    written: NameSpelling::Identifier,
                    owner: meant.owner,
                    named,
                })
        });
        let embedded = meant
            .filter(|meant| meant.kind == DeclarationKind::Property)
            .filter(|_| self.roles.field_names(tree, at).next().is_none())
            .and_then(|meant| {
                self.roles.field_type(tree, at).map(|named| Declaration {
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
        let declares = self
            .assignments
            .operator(tree, at)
            .is_some_and(|each| each.token == Token::Define);
        let word = if tree.kind(at) == Kind::Node(Node::RangeStmt) {
            RANGE_VARIABLE
        } else if tree.kind(tree.parent(at)) == Kind::Node(Node::TypeSwitchStmt) {
            TYPE_SWITCH_VARIABLE
        } else {
            SHORT_VARIABLE
        };
        let owner = self.scopes.enclosing(tree, at);
        self.assignments
            .left(tree, at)
            .filter(move |each| {
                declares
                    && tree.kind(*each) == Kind::Node(Node::Ident)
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
                tree.parent(declaration.named),
            )),
        }
    }

    fn annotations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Annotation> + 'a {
        let listed = (tree.kind(at) == Kind::Node(Node::Field))
            .then(|| self.signatures.listing(tree, tree.parent(at)))
            .flatten();
        let field_type = matches!(
            listed,
            Some(Listing::Members | Listing::Receiver | Listing::Parameters | Listing::Results)
        )
        .then(|| self.roles.field_type(tree, at))
        .flatten();
        let spec_type = (tree.kind(at) == Kind::Node(Node::ValueSpec))
            .then(|| self.specs.value_type(tree, at))
            .flatten();
        let fields = field_type.into_iter().flat_map(move |annotation| {
            let mut named = self.roles.field_names(tree, at).peekable();
            let unnamed = named.peek().is_none().then_some(Annotation {
                annotation,
                target: at,
            });
            named
                .map(move |target| Annotation { annotation, target })
                .chain(unnamed)
        });
        let specs = spec_type.into_iter().flat_map(move |annotation| {
            self.specs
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
        let assign = tree.token(at, Token::Assign);
        self.specs
            .names(tree, at)
            .zip(tree.nodes(at).skip_while(move |each| {
                assign.is_none_or(|assign| tree.before(*each, assign) == SiblingOrder::Before)
            }))
            .filter(move |(binding, value)| {
                tree.kind(*binding) == Kind::Node(Node::Ident)
                    && self.names.string_token(tree, *value).is_some()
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
