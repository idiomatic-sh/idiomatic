//! The `string_annotations` service classifies strings over the parser's own nodes. A string literal is a type expression where
//! the language evaluates it as one: in an annotation, as a type operand of a generic class or of `Annotated`, as a type
//! argument of `cast`, `NewType` or `TypeVar`, or as the value of a `TypeAlias`; never as an operand of `Literal`, as metadata of
//! `Annotated`, in a slice, or as an argument of any other call. Which form a name is comes from the model's static resolution;
//! a name no import of the file brings from a module with such forms is none, and is not resolved at all.
use super::constants::{GENERIC_BUILTINS, GENERIC_MODULES, TYPING_MODULES};
use super::interface::StringAnnotationsServicePort;
use super::types::{FormNaming, FormSource, FormUse, HostPositions};
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lexical_facts::types::NameProvenance;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::{FormImports, ModelPart};
use crate::domain::node::types::{AnnotationSeed, StringSite};
use crate::domain::semantic_syntax::constants::{BOUND, DEFAULT, NEW_TYPE_KEYWORD, TYPE_KEYWORD};
use crate::domain::semantic_syntax::interface::SemanticSyntaxServicePort;
use crate::domain::semantic_syntax::types::Operand;
use crate::domain::semantic_syntax::types::{TypeContext, TypingForm};
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, Arguments, Expr, ExprSubscript, Identifier};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use std::sync::Arc;

/// Worker-bound string annotations.
pub(super) struct StringAnnotationsService<I, M, L, P, S> {
    /// Request the model parts needed for this operation.
    builder: M,
    /// Read syntax positions and lexical scopes.
    lexical: L,
    /// Project lexical rows and source positions.
    facts: Arc<P>,
    /// Classify typing forms and their operands.
    syntax: S,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    S: SemanticSyntaxServicePort,
> StringAnnotationsService<I, M, L, P, S>
{
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(
        builder: M,
        lexical: L,
        facts: Arc<P>,
        syntax: S,
        instruments: I,
    ) -> Self {
        Self {
            builder,
            lexical,
            facts,
            syntax,
            instruments,
        }
    }

    /// The module an import statement's alias brings its name from, by its first part; none for a relative import, whose names
    /// are the project's own.
    fn imported_module<'a>(
        &self,
        tree: TypedTree<'_, 'a>,
        alias: Position,
    ) -> Option<NameText<'a>> {
        let crate::domain::node::types::FoundNode::Present(AnyNodeRef::Alias(typed)) =
            self.lexical.node_at(tree, alias)
        else {
            return None;
        };
        let crate::domain::node::types::FoundNode::Present(parent) = self
            .lexical
            .node_at(tree, self.lexical.parent_of(tree, alias))
        else {
            return None;
        };
        let module = if let AnyNodeRef::StmtImportFrom(from) = parent
            && from.level == 0
        {
            from.module.as_ref()?.as_str()
        } else if matches!(parent, AnyNodeRef::StmtImport(_)) {
            typed.name.as_str()
        } else {
            return None;
        };
        module.split('.').next().map(NameText::from)
    }

    /// The name an alias binds: its `as` name, or the first part of what it imports.
    fn bound_name<'a>(&self, tree: TypedTree<'_, 'a>, alias: Position) -> Option<NameText<'a>> {
        let crate::domain::node::types::FoundNode::Present(AnyNodeRef::Alias(typed)) =
            self.lexical.node_at(tree, alias)
        else {
            return None;
        };
        match &typed.asname {
            Some(renamed) => Some(NameText::from(renamed.as_str())),
            None => typed.name.as_str().split('.').next().map(NameText::from),
        }
    }

    /// The name a name or a chain of attributes starts from; none for any other expression.
    fn base_name<'a>(&self, tree: TypedTree<'_, 'a>, expression: Position) -> Option<NameText<'a>> {
        let mut at = expression;
        loop {
            let crate::domain::node::types::FoundNode::Present(current) =
                self.lexical.node_at(tree, at)
            else {
                return None;
            };
            if let AnyNodeRef::ExprName(name) = current {
                return Some(NameText::from(name.id.as_str()));
            } else if let AnyNodeRef::ExprAttribute(attribute) = current {
                at = self.lexical.id_of(&*attribute.value);
            } else {
                return None;
            }
        }
    }

    /// Whether the name `base` can name a typing form `asked` for: an import of the file brings it from a module with such forms,
    /// or it is a builtin generic class. A name that cannot is no form whatever it resolves to, so it is never resolved.
    fn may_name(
        &self,
        tree: TypedTree<'_, '_>,
        imports: &FormImports,
        base: NameText<'_>,
        asked: FormUse,
    ) -> FormNaming {
        let brought = |aliases: &[Position]| {
            aliases
                .iter()
                .any(|alias| self.bound_name(tree, *alias) == Some(base))
        };
        let possible = match asked {
            FormUse::Called | FormUse::Annotating => brought(&imports.typing),
            FormUse::Subscripted => {
                brought(&imports.typing)
                    || brought(&imports.generic)
                    || GENERIC_BUILTINS.contains(&<&str>::from(base))
            }
        };
        if possible {
            FormNaming::Possible
        } else {
            FormNaming::Impossible
        }
    }

    /// Whether `host`, under the subscription of `Annotated`, is its first operand: the type; the rest is metadata.
    fn annotated_operand(
        &self,
        tree: TypedTree<'_, '_>,
        subscription: &ExprSubscript,
        at: Position,
        host: Position,
    ) -> TypeContext {
        let Expr::Tuple(operands) = &*subscription.slice else {
            return TypeContext::Type;
        };
        let Some(first) = operands.elts.first() else {
            return TypeContext::Value;
        };
        let slice = self.lexical.id_of(&*subscription.slice);
        let mut owner = host;
        while self.lexical.parent_of(tree, owner) != slice && owner != at {
            owner = self.lexical.parent_of(tree, owner);
        }
        if owner == self.lexical.id_of(first) {
            TypeContext::Type
        } else {
            TypeContext::Value
        }
    }

    /// Whether `argument`, among the arguments of a call of `form`, is one the form reads as a type.
    fn type_argument(
        &self,
        tree: TypedTree<'_, '_>,
        arguments: &Arguments,
        argument: Position,
        form: TypingForm,
    ) -> TypeContext {
        if let crate::domain::node::types::FoundNode::Present(AnyNodeRef::Keyword(keyword)) =
            self.lexical.node_at(tree, argument)
        {
            let name = keyword.arg.as_ref().map(Identifier::as_str);
            return if matches!(
                (form, name),
                (TypingForm::Cast, Some(TYPE_KEYWORD))
                    | (TypingForm::NewType, Some(NEW_TYPE_KEYWORD))
                    | (TypingForm::TypeVar, Some(BOUND | DEFAULT))
            ) {
                TypeContext::Type
            } else {
                TypeContext::Value
            };
        }
        let operands = arguments.iter_source_order().map(|each| match each {
            ArgOrKeyword::Arg(expression) => Operand::Expression(self.lexical.id_of(expression)),
            ArgOrKeyword::Keyword(keyword) => Operand::Keyword(self.lexical.id_of(keyword)),
        });
        self.syntax
            .operand_place(operands, Operand::Expression(argument), form)
    }

    /// The callee the arguments at `arguments` are handed to: a call's function; for the arguments of a class definition, its
    /// first decorator, as the first expression the definition writes.
    fn callee(&self, tree: TypedTree<'_, '_>, arguments: Position) -> Option<Position> {
        let crate::domain::node::types::FoundNode::Present(parent) = self
            .lexical
            .node_at(tree, self.lexical.parent_of(tree, arguments))
        else {
            return None;
        };
        if let AnyNodeRef::ExprCall(call) = parent {
            Some(self.lexical.id_of(&*call.func))
        } else if let AnyNodeRef::StmtClassDef(class) = parent {
            class
                .decorator_list
                .first()
                .map(|decorator| self.lexical.id_of(&decorator.expression))
        } else {
            None
        }
    }

    /// The typing form the expression at `expression` names, for what `asked`.
    fn form_of(
        &self,
        source: &mut FormSource<'_, '_, '_>,
        expression: Position,
        asked: FormUse,
    ) -> TypingForm {
        let tree = source.tree;
        let Some(base) = self.base_name(tree, expression) else {
            return TypingForm::Other;
        };
        if self.may_name(tree, source.imports, base, asked) == FormNaming::Impossible {
            return TypingForm::Other;
        }
        self.builder
            .built(source.model, source.built, ModelPart::Resolution, tree);
        match self.facts.qualify(source.model, expression, source.path) {
            NameProvenance::Import | NameProvenance::Builtin(_) => self
                .syntax
                .typing_form(NameText::from(source.path.0.as_ref())),
            NameProvenance::Local | NameProvenance::Unresolved | NameProvenance::Ambiguous => {
                TypingForm::Other
            }
        }
    }
}

impl<
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    S: SemanticSyntaxServicePort,
> StringAnnotationsServicePort for StringAnnotationsService<I, M, L, P, S>
{
    fn form_imports(
        &self,
        tree: TypedTree<'_, '_>,
        aliases: &[Position],
        imports: &mut FormImports,
    ) {
        imports.typing.clear();
        imports.generic.clear();
        for alias in aliases {
            let Some(module) = self.imported_module(tree, *alias) else {
                continue;
            };
            if TYPING_MODULES.contains(&<&str>::from(module)) {
                imports.typing.push(*alias);
            } else if GENERIC_MODULES.contains(&<&str>::from(module)) {
                imports.generic.push(*alias);
            } else {
                // A module with no typing form: its names are none.
            }
        }
    }

    fn type_position(&self, source: &mut FormSource<'_, '_, '_>, site: StringSite) -> TypeContext {
        let tree = source.tree;
        let mut allowed = site.seed == AnnotationSeed::Annotation;
        let mut established = false;
        let mut below = site.at;
        loop {
            // The ancestors through the string's statement, and no further than the expression of the string that holds it.
            let above = self.lexical.parent_of(tree, below);
            let root = tree
                .segments
                .binary_search_by_key(&below, |segment| segment.first)
                .is_ok();
            if above == below
                || root
                || matches!(
                    self.lexical.node_at(tree, below),
                    crate::domain::node::types::FoundNode::Present(node) if node.is_statement()
                )
            {
                break;
            }
            let parent_node = self.lexical.node_at(tree, above);
            if matches!(
                parent_node,
                crate::domain::node::types::FoundNode::Present(AnyNodeRef::ExprSlice(_))
            ) {
                return TypeContext::Value;
            } else if let crate::domain::node::types::FoundNode::Present(
                AnyNodeRef::ExprSubscript(subscription),
            ) = parent_node
            {
                let form = self.form_of(
                    source,
                    self.lexical.id_of(&*subscription.value),
                    FormUse::Subscripted,
                );
                if form == TypingForm::Literal {
                    return TypeContext::Value;
                }
                if form == TypingForm::Annotated && !established {
                    if self.annotated_operand(tree, subscription, above, site.at)
                        == TypeContext::Value
                    {
                        return TypeContext::Value;
                    }
                    allowed = true;
                    established = true;
                }
                if form == TypingForm::Generic
                    && !established
                    && self.lexical.id_of(&*subscription.slice) == below
                {
                    allowed = true;
                    established = true;
                }
            } else if let crate::domain::node::types::FoundNode::Present(AnyNodeRef::Arguments(
                arguments,
            )) = parent_node
                && !established
            {
                let Some(function) = self.callee(tree, above) else {
                    return TypeContext::Value;
                };
                let form = self.form_of(source, function, FormUse::Called);
                if self.type_argument(tree, arguments, below, form) == TypeContext::Value {
                    return TypeContext::Value;
                }
                allowed = true;
                established = true;
            } else if let crate::domain::node::types::FoundNode::Present(AnyNodeRef::StmtAnnAssign(
                assignment,
            )) = parent_node
                && !allowed
            {
                let annotation = self.lexical.id_of(&*assignment.annotation);
                if annotation != below
                    && self.form_of(source, annotation, FormUse::Annotating)
                        == TypingForm::TypeAlias
                {
                    allowed = true;
                    established = true;
                }
            } else {
                // Other ancestor kinds neither establish nor exclude a type position.
            }
            below = above;
        }
        if allowed {
            TypeContext::Type
        } else {
            TypeContext::Value
        }
    }

    fn type_strings(
        &self,
        source: &mut FormSource<'_, '_, '_>,
        sites: &[StringSite],
        hosts: &mut HostPositions,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(StringAnnotationsService.type_strings)
        )));
        hosts.clear();
        for site in sites {
            if self.type_position(source, *site) == TypeContext::Type {
                hosts.push(site.at);
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
