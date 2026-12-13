//! The `name_facts` service: free functions over the names the parser's nodes write. The dotted name of an expression, what an import binds and names, what a decorator and a class base name, the name an argument hands on, and
//! how a parameter takes its argument.
//! Writer point names stay stable for replay across changes to service ownership.

use super::interface::NameFacts;
use super::types::{Decoration, ImportedName};
use crate::domain::model::types::TextBuffer;
use crate::domain::name_facts::constants::{
    KEYWORD_ONLY, POSITIONAL_ONLY, POSITIONAL_OR_KEYWORD, VAR_KEYWORD, VAR_POSITIONAL,
};
use crate::domain::name_facts::types::{ParameterPlace, Refinement};
use crate::domain::syntax::constants::EVERYTHING;
use crate::domain::unresolved_names::constants::DOT;
use crate::domain::unresolved_names::types::{Dottedness, Unresolved};

use crate::domain::node_projection::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, Expr, Parameter};
use ruff_text_size::Ranged as _;
use ryo_language::{Integer, NameText, Offset, ParameterKind, Position, TreeRead as _};

/// The place of a parameter that takes its argument one way.
const fn place(
    kind: ParameterKind,
    word: Refinement,
    ordinal: Integer,
    callable: Position,
) -> ParameterPlace {
    ParameterPlace {
        kind,
        word,
        ordinal,
        callable,
    }
}

/// The `name_facts` concept's implementation.
#[derive(Debug)]
pub(crate) struct NameFactsService<I, N> {
    /// Typed syntax projections.
    nodes: N,
    /// Recording kit selected at the provider root.
    instruments: I,
}
impl<I: ryo_language::Instruments, N> NameFactsService<I, N> {
    /// Bind the worker and its projections at link time.
    pub(crate) const fn new(nodes: N, instruments: I) -> Self {
        Self { nodes, instruments }
    }
}
impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeWords
        + crate::domain::node_projection::interface::SemanticNodes
        + crate::domain::node_projection::interface::NodeIdentity
        + crate::domain::node_projection::interface::NodeLookup
        + crate::domain::node_projection::interface::IndexNodes,
> NameFacts for NameFactsService<I, N>
{
    fn dotted(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> Dottedness {
        if let Expr::Name(name) = expression {
            dotted_name.0.push_str(name.id.as_str());
            Dottedness::Dotted
        } else if let Expr::Attribute(attribute) = expression {
            if self.dotted(&attribute.value, dotted_name) == Dottedness::Other {
                return Dottedness::Other;
            }
            dotted_name.0.push_str(DOT);
            dotted_name.0.push_str(attribute.attr.as_str());
            Dottedness::Dotted
        } else {
            Dottedness::Other
        }
    }

    fn imported<'b>(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> Option<ImportedName<'b>> {
        let AnyNodeRef::Alias(alias) = self.nodes.node_at(file, id)? else {
            return None;
        };
        let from = match self.nodes.node_at(file, (file.table).parent_of(id)) {
            Some(AnyNodeRef::StmtImportFrom(statement)) => Some(statement),
            Some(_) | None => None,
        };
        let wildcard = alias.name.as_str() == EVERYTHING;
        names.0.clear();
        if wildcard {
            // `*` binds whatever the module exports: no name is written.
        } else if let Some(asname) = &alias.asname {
            names.0.push_str(asname.as_str());
        } else if from.is_some() {
            names.0.push_str(alias.name.as_str());
        } else {
            names
                .0
                .push_str(alias.name.as_str().split('.').next().unwrap_or_default());
        }
        let split = names.0.len();
        if let Some(statement) = from {
            for _ in 0..statement.level {
                names.0.push_str(DOT);
            }
            if let Some(module) = &statement.module {
                names.0.push_str(module.as_str());
                if !wildcard {
                    names.0.push_str(DOT);
                }
            }
        }
        if !wildcard {
            names.0.push_str(alias.name.as_str());
        }
        let (binding, target) = names.0.split_at_checked(split)?;
        Some(ImportedName {
            binding: (!wildcard).then_some(NameText::from(binding)),
            target: NameText::from(target),
        })
    }

    fn decoration<'b>(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> Option<Decoration<'b>> {
        let AnyNodeRef::Decorator(decorator) = self.nodes.node_at(file, id)? else {
            return None;
        };
        names.0.clear();
        let called = if let Expr::Call(call) = &decorator.expression {
            Some(call)
        } else {
            None
        };
        let target = called.map_or(&decorator.expression, |call| call.func.as_ref());
        let known = self.dotted(target, names) == Dottedness::Dotted;
        if !known {
            names.0.clear();
        }
        let split = names.0.len();
        if let Some(call) = called {
            // The argument list spans its parentheses: the arguments are what is between them.
            let open = Offset::from(call.arguments.start().to_u32().saturating_add(1));
            let close = Offset::from(call.arguments.end().to_u32().saturating_sub(1));
            if close >= open {
                names
                    .0
                    .push_str(<&str>::from(self.nodes.text_between(file, open, close)));
            }
        }
        let (name, arguments) = names.0.split_at_checked(split)?;
        Some(Decoration {
            target: known.then_some(NameText::from(name)),
            arguments: NameText::from(arguments),
        })
    }

    fn base(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> Option<Unresolved> {
        dotted_name.0.clear();
        let named = if matches!(expression, Expr::Starred(_)) {
            return Some(Unresolved::StarBase);
        } else if let Expr::Subscript(subscript) = expression {
            if matches!(&*subscript.slice, Expr::NumberLiteral(_)) {
                Dottedness::Other
            } else {
                self.dotted(&subscript.value, dotted_name)
            }
        } else {
            self.dotted(expression, dotted_name)
        };
        match named {
            Dottedness::Dotted => None,
            Dottedness::Other => {
                dotted_name.0.clear();
                Some(Unresolved::DynamicBase)
            }
        }
    }

    fn passed<'a>(&self, argument: &'a Expr) -> Option<NameText<'a>> {
        let mut current = argument;
        while let Expr::Starred(starred) = current {
            current = &starred.value;
        }
        if let Expr::Name(name) = current {
            Some(NameText::from(name.id.as_str()))
        } else {
            None
        }
    }

    fn parameter_place(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> Option<ParameterPlace> {
        let mut holder = (file.table).parent_of(id);
        if matches!(
            self.nodes.node_at(file, holder),
            Some(AnyNodeRef::ParameterWithDefault(_))
        ) {
            holder = (file.table).parent_of(holder);
        }
        let AnyNodeRef::Parameters(parameters) = self.nodes.node_at(file, holder)? else {
            return None;
        };
        let callable = (file.table).parent_of(holder);
        let is = |parameter: &Parameter| self.nodes.id_of(parameter) == Some(id);
        let mut ordinal = 0_i64;
        for each in &parameters.posonlyargs {
            if is(&each.parameter) {
                return Some(place(
                    ParameterKind::Positional,
                    Refinement(POSITIONAL_ONLY),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        for each in &parameters.args {
            if is(&each.parameter) {
                let kind = ParameterKind::PositionalOrKeyword;
                return Some(place(
                    kind,
                    Refinement(POSITIONAL_OR_KEYWORD),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        if let Some(each) = &parameters.vararg {
            if is(each) {
                let kind = ParameterKind::VariadicPositional;
                return Some(place(
                    kind,
                    Refinement(VAR_POSITIONAL),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        for each in &parameters.kwonlyargs {
            if is(&each.parameter) {
                return Some(place(
                    ParameterKind::KeywordOnly,
                    Refinement(KEYWORD_ONLY),
                    Integer::from(ordinal),
                    callable,
                ));
            }
            ordinal += 1;
        }
        parameters
            .kwarg
            .as_deref()
            .filter(|each| is(each))
            .map(|_| {
                place(
                    ParameterKind::VariadicKeyword,
                    Refinement(VAR_KEYWORD),
                    Integer::from(ordinal),
                    callable,
                )
            })
    }

    fn decorator_ordinal(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> Integer {
        let decorators = match self.nodes.node_at(file, (file.table).parent_of(id)) {
            Some(AnyNodeRef::StmtFunctionDef(function)) => function.decorator_list.as_slice(),
            Some(AnyNodeRef::StmtClassDef(class)) => class.decorator_list.as_slice(),
            Some(_) | None => &[],
        };
        let ordinal = decorators
            .iter()
            .position(|each| self.nodes.id_of(each) == Some(id))
            .unwrap_or(0);
        Integer::from(i64::try_from(ordinal).unwrap_or(i64::MAX))
    }
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeWords
        + crate::domain::node_projection::interface::SemanticNodes
        + crate::domain::node_projection::interface::NodeIdentity
        + crate::domain::node_projection::interface::NodeLookup
        + crate::domain::node_projection::interface::IndexNodes,
> super::interface::WriteNameFacts for NameFactsService<I, N>
{
    fn call_argument_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
    ) {
        /// One row of the relation.
        type Row = <ryo_language::CallArgument as ryo_language::RelationsItem>::Row;
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(CallArgumentWriter.call_argument_rows)
            )));
        for Numbered { id, node } in self
            .nodes
            .semantic_nodes_of_kind(syntax, Kind::Node(Node::Call))
        {
            let AnyNodeRef::ExprCall(call) = node else {
                continue;
            };
            for (position, argument) in call.arguments.iter_source_order().enumerate() {
                let expression = match argument {
                    ArgOrKeyword::Arg(expression) => expression,
                    ArgOrKeyword::Keyword(keyword) => &keyword.value,
                };
                let Some(place) = self.nodes.id_of(expression) else {
                    continue;
                };
                let at = self.nodes.table_id(syntax.tree.segments, place);
                rows.write(Row {
                    call: self.nodes.node_cell(syntax, id),
                    position: Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                    expression: self.nodes.node_cell(syntax, at),
                    passes: self
                        .passed(expression)
                        .map_or(ryo_language::NO_SYMBOL, |name| self.nodes.word(words, name)),
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, at),
                });
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
