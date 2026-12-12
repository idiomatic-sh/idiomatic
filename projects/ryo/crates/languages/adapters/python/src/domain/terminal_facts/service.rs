//! The `terminal_facts` service: free functions over the parser's own statements. How a function's body ends is a fold of how
//! each of its statements ends; a statement's ending is read from its own clauses, and a function or a class defined inside
//! ends nothing of the body around it, so each statement of a file is read once.

use super::interface::TerminalFacts;
use super::types::{AlternativeCoverage, Ending};
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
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

/// How a run of statements ends: the sequence of its statements' outcomes, implicit when none ends it, and whether a `break`
/// leaves the loop around it before a `return` or a `raise` stands in its way.
fn run_ending(statements: &[Stmt]) -> Ending {
    let mut terminal = TerminalOutcome::None;
    let mut breaks = Breaks(false);
    let mut returned_or_raised = false;
    for statement in statements {
        let each = ending(statement);
        terminal = TerminalFlowService.and_then(terminal, each.terminal);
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

/// What alternatives end as: their joined outcome when one of them always runs, a conditional return when one of them returns,
/// nothing otherwise.
fn settled(coverage: AlternativeCoverage, joined: TerminalOutcome) -> TerminalOutcome {
    if coverage == AlternativeCoverage::Exhaustive {
        joined
    } else if TerminalFlowService.has_return(joined).0 {
        TerminalOutcome::ConditionalReturn
    } else {
        TerminalOutcome::None
    }
}

/// How a `try` statement ends.
fn try_ending(statement: &StmtTry) -> Ending {
    let body = run_ending(&statement.body);
    let mut handlers = TerminalOutcome::None;
    let mut breaks = body.breaks.0;
    for ExceptHandler::ExceptHandler(handler) in &statement.handlers {
        let each = run_ending(&handler.body);
        handlers = TerminalFlowService.branch(handlers, each.terminal);
        breaks |= each.breaks.0;
    }
    let orelse = run_ending(&statement.orelse);
    let finally = run_ending(&statement.finalbody);
    let mut terminal = TerminalOutcome::None;
    if TerminalFlowService.has_return(body.terminal).0 {
        terminal = TerminalFlowService.and_then(terminal, TerminalOutcome::ConditionalReturn);
    }
    terminal = TerminalFlowService.and_then(terminal, finally.terminal);
    if statement.orelse.is_empty() {
        if TerminalFlowService.has_return(handlers).0 {
            terminal = TerminalFlowService.and_then(terminal, TerminalOutcome::ConditionalReturn);
        }
    } else {
        terminal = TerminalFlowService.and_then(
            terminal,
            TerminalFlowService.branch(handlers, orelse.terminal),
        );
    }
    Ending {
        terminal,
        breaks: Breaks(breaks || orelse.breaks.0 || finally.breaks.0),
    }
}

/// How a loop with this body and this `else` ends.
fn loop_ending(body: &[Stmt], orelse: &[Stmt]) -> Ending {
    if always_breaks(body).0 {
        return Ending::default();
    }
    let inside = run_ending(body);
    let after = run_ending(orelse);
    let terminal = if inside.breaks.0 {
        inside.terminal
    } else {
        TerminalFlowService.and_then(inside.terminal, after.terminal)
    };
    Ending {
        terminal,
        breaks: Breaks(!TerminalFlowService.has_return(inside.terminal).0 && after.breaks.0),
    }
}

/// How one statement ends. A definition ends nothing of the body it stands in.
fn ending(statement: &Stmt) -> Ending {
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
            let first = run_ending(&conditional.body);
            let (mut joined, mut breaks) = (first.terminal, first.breaks.0);
            let mut coverage = AlternativeCoverage::Partial;
            for clause in &conditional.elif_else_clauses {
                let each = run_ending(&clause.body);
                if clause.test.is_none() {
                    coverage = AlternativeCoverage::Exhaustive;
                }
                joined = TerminalFlowService.branch(joined, each.terminal);
                breaks |= each.breaks.0;
            }
            Ending {
                terminal: settled(coverage, joined),
                breaks: Breaks(breaks),
            }
        }
        Stmt::Match(matching) => {
            let (mut joined, mut breaks) = (TerminalOutcome::None, false);
            let mut coverage = AlternativeCoverage::Partial;
            for case in &matching.cases {
                let each = run_ending(&case.body);
                joined = TerminalFlowService.branch(joined, each.terminal);
                if case.guard.is_none() && takes_all(&case.pattern).0 {
                    coverage = AlternativeCoverage::Exhaustive;
                }
                breaks |= each.breaks.0;
            }
            Ending {
                terminal: settled(coverage, joined),
                breaks: Breaks(breaks),
            }
        }
        Stmt::For(looping) => loop_ending(&looping.body, &looping.orelse),
        Stmt::While(looping) => loop_ending(&looping.body, &looping.orelse),
        Stmt::With(with) => run_ending(&with.body),
        Stmt::Try(attempt) => try_ending(attempt),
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

/// The `terminal_facts` concept's implementation.
#[derive(Debug)]
pub(crate) struct TerminalFactsService<I> {
    /// Kit selected by the provider.
    instruments: I,
}
impl<I> TerminalFactsService<I> {
    /// Bind one writer to the linked provider.
    #[must_use = "returns the bound writer"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> TerminalFacts for TerminalFactsService<I> {
    fn outcome(&self, function: &StmtFunctionDef) -> NameText<'static> {
        NameText::from(match run_ending(&function.body).terminal {
            TerminalOutcome::None | TerminalOutcome::Implicit => IMPLICIT,
            TerminalOutcome::Raise => RAISE,
            TerminalOutcome::Return | TerminalOutcome::RaiseOrReturn => RETURN_OR_RAISE,
            TerminalOutcome::ConditionalReturn => CONDITIONAL_RETURN,
        })
    }

    fn rows(
        &self,
        file: &crate::domain::node::types::SyntaxFile<'_>,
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
            for Numbered { id, node } in NodeService.nodes_of_kind(file, Kind::Node(kind)) {
                let ruff_python_ast::AnyNodeRef::StmtFunctionDef(function) = node else {
                    continue;
                };
                rows.write(ryo_language::FunctionTerminalRow {
                    id: NodeService.node_cell(file, id),
                    outcome: ModelNamesService.fixed_word(words, memo, self.outcome(function)),
                    file: file.file,
                    span: NodeService.span_at(file, id),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
