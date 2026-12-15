//! The `terminal_facts` service: a fold over the parser's own statements. How a function's body ends is a fold of how
//! each of its statements ends; a statement's ending is read from its own clauses, and a function or a class defined inside
//! ends nothing of the body around it, so each statement of a file is read once.

use super::interface::{StatementFlow, TerminalFacts};
use super::types::{AlternativeCoverage, Ending};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::terminal_flow::constants::{
    CONDITIONAL_RETURN, IMPLICIT, RAISE, RETURN_OR_RAISE,
};
use crate::domain::terminal_flow::interface::TerminalFlow as _;
use crate::domain::terminal_flow::service::TerminalFlowService;
use crate::domain::{nodes::types::Node, syntax::types::Kind};

use crate::domain::terminal_flow::types::{Breaks, TerminalOutcome, WildcardPattern};
use ruff_python_ast::{ExceptHandler, Pattern, Stmt, StmtFunctionDef, StmtTry};
use ryo_language::NameText;

/// Whether a pattern takes every subject: a capture, a wildcard, or alternatives that each do.
fn takes_all(pattern: &Pattern) -> WildcardPattern {
    WildcardPattern(if let Pattern::MatchAs(named) = pattern {
        named
            .pattern
            .as_deref()
            .is_none_or(|inner| takes_all(inner).0)
    } else if let Pattern::MatchOr(either) = pattern {
        !either.patterns.is_empty() && either.patterns.iter().all(|each| takes_all(each).0)
    } else {
        false
    })
}

/// Whether the body of a loop always leaves it by a `break` of its own, before any `return` or `raise`.
fn always_breaks(statements: &[Stmt]) -> Breaks {
    Breaks(
        statements
            .iter()
            .find(|statement| {
                matches!(statement, Stmt::Break(_) | Stmt::Return(_) | Stmt::Raise(_))
            })
            .is_some_and(|first| matches!(first, Stmt::Break(_))),
    )
}

/// The `terminal_facts` concept's implementation.
#[derive(Debug)]
pub(crate) struct TerminalFactsService<I, G, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Syntax node access selected by the provider.
    nodes: G,
    /// Kit selected by the provider.
    instruments: I,
}
impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: NodeServicePort,
> TerminalFactsService<I, G, Voc>
{
    /// Bind one writer to the linked provider.
    #[must_use = "returns the bound writer"]
    pub(crate) const fn new(spelling: Voc, nodes: G, instruments: I) -> Self {
        Self {
            spelling,
            nodes,
            instruments,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: NodeServicePort,
> TerminalFacts for TerminalFactsService<I, G, Voc>
{
    type Flow<'i>
        = TerminalFlowService<'i, I>
    where
        Self: 'i;

    fn flow(&self) -> Self::Flow<'_> {
        TerminalFlowService::new(&self.instruments)
    }

    fn outcome(&self, function: &StmtFunctionDef) -> NameText<'static> {
        NameText::from(match self.flow().run_ending(&function.body).terminal {
            TerminalOutcome::None | TerminalOutcome::Implicit => IMPLICIT,
            TerminalOutcome::Raise => RAISE,
            TerminalOutcome::Return | TerminalOutcome::RaiseOrReturn => RETURN_OR_RAISE,
            TerminalOutcome::ConditionalReturn => CONDITIONAL_RETURN,
        })
    }

    fn rows(
        &self,
        file: &crate::domain::node::types::SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        memo: &mut crate::domain::model_names::types::FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionTerminalRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TerminalFactsService.rows)
            )));
        for kind in [Node::FunctionDef, Node::AsyncFunctionDef] {
            for Numbered { id, node } in self.nodes.nodes_of_kind(file, Kind::Node(kind)) {
                let ruff_python_ast::AnyNodeRef::StmtFunctionDef(function) = node else {
                    continue;
                };
                rows.write(ryo_language::FunctionTerminalRow {
                    id: self.nodes.node_cell(file, id),
                    outcome: self
                        .spelling
                        .fixed_word(words, memo, self.outcome(function)),
                    file: file.file,
                    span: self.nodes.span_at(file, id),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}

impl<I: ryo_language::Instruments> StatementFlow for TerminalFlowService<'_, I> {
    /// How a run of statements ends: the sequence of its statements' outcomes, implicit when none ends it, and whether a `break`
    /// leaves the loop around it before a `return` or a `raise` stands in its way.
    fn run_ending(&self, statements: &[Stmt]) -> Ending {
        let mut terminal = TerminalOutcome::None;
        let mut breaks = Breaks(false);
        let mut returned_or_raised = false;
        for statement in statements {
            let each = self.ending(statement);
            terminal = self.and_then(terminal, each.terminal);
            // A later return or raise cannot cancel a break that was already reachable.
            returned_or_raised |= matches!(statement, Stmt::Return(_) | Stmt::Raise(_));
            breaks.0 |= !returned_or_raised && each.breaks.0;
        }
        Ending {
            terminal: if terminal == TerminalOutcome::None {
                TerminalOutcome::Implicit
            } else {
                terminal
            },
            breaks,
        }
    }

    /// What alternatives end as: their joined outcome when one of them always runs, a conditional return when one of them returns,
    /// nothing otherwise.
    fn settled(&self, coverage: AlternativeCoverage, joined: TerminalOutcome) -> TerminalOutcome {
        if coverage == AlternativeCoverage::Exhaustive {
            joined
        } else if self.has_return(joined).0 {
            TerminalOutcome::ConditionalReturn
        } else {
            TerminalOutcome::None
        }
    }

    /// How a `try` statement ends.
    fn try_ending(&self, statement: &StmtTry) -> Ending {
        let body = self.run_ending(&statement.body);
        let mut handlers = TerminalOutcome::None;
        let mut breaks = body.breaks.0;
        for ExceptHandler::ExceptHandler(handler) in &statement.handlers {
            let each = self.run_ending(&handler.body);
            handlers = self.branch(handlers, each.terminal);
            breaks |= each.breaks.0;
        }
        let orelse = self.run_ending(&statement.orelse);
        let finally = self.run_ending(&statement.finalbody);
        let mut terminal = TerminalOutcome::None;
        if self.has_return(body.terminal).0 {
            terminal = self.and_then(terminal, TerminalOutcome::ConditionalReturn);
        }
        terminal = self.and_then(terminal, finally.terminal);
        if statement.orelse.is_empty() {
            if self.has_return(handlers).0 {
                terminal = self.and_then(terminal, TerminalOutcome::ConditionalReturn);
            }
        } else {
            terminal = self.and_then(terminal, self.branch(handlers, orelse.terminal));
        }
        Ending {
            terminal,
            breaks: Breaks(breaks || orelse.breaks.0 || finally.breaks.0),
        }
    }

    /// How a loop with this body and this `else` ends.
    fn loop_ending(&self, body: &[Stmt], orelse: &[Stmt]) -> Ending {
        if always_breaks(body).0 {
            return Ending::default();
        }
        let inside = self.run_ending(body);
        let after = self.run_ending(orelse);
        let terminal = if inside.breaks.0 {
            inside.terminal
        } else {
            self.and_then(inside.terminal, after.terminal)
        };
        Ending {
            terminal,
            breaks: Breaks(!self.has_return(inside.terminal).0 && after.breaks.0),
        }
    }

    /// How one statement ends. A definition ends nothing of the body it stands in.
    fn ending(&self, statement: &Stmt) -> Ending {
        match statement {
            Stmt::Break(_) => Ending {
                terminal: TerminalOutcome::None,
                breaks: Breaks(true),
            },
            Stmt::Return(_) => Ending {
                terminal: TerminalOutcome::RaiseOrReturn,
                breaks: Breaks(false),
            },
            Stmt::Raise(_) => Ending {
                terminal: TerminalOutcome::Raise,
                breaks: Breaks(false),
            },
            Stmt::If(conditional) => {
                let first = self.run_ending(&conditional.body);
                let (mut joined, mut breaks) = (first.terminal, first.breaks.0);
                let mut coverage = AlternativeCoverage::Partial;
                for clause in &conditional.elif_else_clauses {
                    let each = self.run_ending(&clause.body);
                    if clause.test.is_none() {
                        coverage = AlternativeCoverage::Exhaustive;
                    }
                    joined = self.branch(joined, each.terminal);
                    breaks |= each.breaks.0;
                }
                Ending {
                    terminal: self.settled(coverage, joined),
                    breaks: Breaks(breaks),
                }
            }
            Stmt::Match(matching) => {
                let (mut joined, mut breaks) = (TerminalOutcome::None, false);
                let mut coverage = AlternativeCoverage::Partial;
                for case in &matching.cases {
                    let each = self.run_ending(&case.body);
                    joined = self.branch(joined, each.terminal);
                    if case.guard.is_none() && takes_all(&case.pattern).0 {
                        coverage = AlternativeCoverage::Exhaustive;
                    }
                    breaks |= each.breaks.0;
                }
                Ending {
                    terminal: self.settled(coverage, joined),
                    breaks: Breaks(breaks),
                }
            }
            Stmt::For(looping) => self.loop_ending(&looping.body, &looping.orelse),
            Stmt::While(looping) => self.loop_ending(&looping.body, &looping.orelse),
            Stmt::With(with) => self.run_ending(&with.body),
            Stmt::Try(attempt) => self.try_ending(attempt),
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Delete(_)
            | Stmt::TypeAlias(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::AnnAssign(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => Ending::default(),
        }
    }
}
