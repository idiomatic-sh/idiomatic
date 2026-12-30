//! Worklist state types and per-construct step handlers for Bash lexical-scope binding collection.

use super::super::constants::{
    self, KW_DECLARE_STR, KW_EXPORT_STR, KW_LOCAL_STR, KW_READONLY_STR, KW_TYPESET_STR, OP_EQ_STR,
};
use super::super::schemas;
use super::super::types::{
    BashNode, BashTextSlice, BindingCategory, FlatBashNode, ItemCount, NodeIdx, OperatorLookup,
    OptionalIdx, ScopeAction, ScopeDepth, SliceIdx, SourceText, SymbolName,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, NamespaceId,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

/// Lexical namespace for Bash variables.
pub(in super::super) const NAMESPACE_VAR: NamespaceId = NamespaceId(0);
/// Lexical namespace for Bash shell functions.
pub(in super::super) const NAMESPACE_FUNC: NamespaceId = NamespaceId(1);

/// Pure-data flat-AST Bash walker collecting ordered `ScopeAction`s for `LexicalScopeServicePort`.
pub(super) struct Builder<'ast> {
    /// Flat preorder Bash AST nodes.
    pub(super) nodes: &'ast [FlatBashNode],
    /// Source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length for root span clamping.
    pub(super) source_len: Offset,
    /// Built-in Bash shell variable names.
    pub(super) builtins: FxHashSet<SymbolName<'static>>,
    /// Hoisted shell function names in this script.
    pub(super) known_funcs: FxHashSet<SymbolName<'ast>>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    pub(super) scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    pub(super) synth_scope: ItemCount,
    /// Active lexical scope nesting depth (`0` at script root).
    pub(super) scope_depth: ScopeDepth,
    /// Whether the walker is currently inside an arithmetic context (`$(( ))`, `(( ))`, subscript).
    pub(super) in_arithmetic: Flag,
    /// Ordered pure-data scope and binding actions.
    pub(super) actions: Vec<ScopeAction<'ast>>,
    /// Explicit iterative worklist stack.
    pub(super) stack: Vec<VisitStep<'ast>>,
}

/// Flags scanned from `-g` / `-x` / `-r` options on a Bash declaration command.
#[derive(Clone, Copy)]
pub(super) struct DeclFlags {
    /// `-g` global scope flag.
    pub(super) global: Flag,
    /// `-x` export flag.
    pub(super) export: Flag,
    /// `-r` readonly flag.
    pub(super) readonly: Flag,
}

impl DeclFlags {
    /// Initialize all declaration flags lowered.
    pub(super) const fn new() -> Self {
        Self {
            global: Flag::Lowered,
            export: Flag::Lowered,
            readonly: Flag::Lowered,
        }
    }

    /// Scan one option word (e.g. `-gx`) in a single byte pass to populate `self`.
    pub(super) fn scan_word(&mut self, word: BashTextSlice<'_>) {
        for &byte in word.0.as_bytes() {
            match byte {
                b'g' => self.global = Flag::Raised,
                b'x' => self.export = Flag::Raised,
                b'r' => self.readonly = Flag::Raised,
                _ => {}
            }
        }
    }
}

/// State for `VisitStep::ScanDeclFlags`.
pub(super) struct ScanDeclFlagsArgs<'ast> {
    /// Enclosing `declaration_command` node.
    pub(super) node: BashNode,
    /// Next direct child index.
    pub(super) child: BashNode,
    /// Exclusive subtree end index.
    pub(super) subtree_end: NodeIdx,
    /// Declaration keyword spelling.
    pub(super) keyword: SymbolName<'ast>,
    /// Accumulated option flags.
    pub(super) flags: DeclFlags,
}

/// State for `VisitStep::QueueDeclArgs`.
pub(super) struct QueueDeclArgs {
    /// Enclosing `declaration_command` node.
    pub(super) decl_node: BashNode,
    /// Next direct child index.
    pub(super) child: BashNode,
    /// Exclusive subtree end index.
    pub(super) subtree_end: NodeIdx,
    /// Resolved binding category.
    pub(super) category: BindingCategory,
    /// Resolved scope placement.
    pub(super) placement: DeclPlacement,
    /// Stack base index to reverse upon completion.
    pub(super) base: SliceIdx,
}

/// State for `VisitStep::QueueFor`.
pub(super) struct QueueForArgs {
    /// Enclosing `for_statement` node.
    pub(super) for_node: BashNode,
    /// Next direct child index.
    pub(super) child: BashNode,
    /// Exclusive subtree end index.
    pub(super) subtree_end: NodeIdx,
    /// Stack base index to reverse upon completion.
    pub(super) base: SliceIdx,
}

/// State for `VisitStep::QueueExpansion`.
pub(super) struct QueueExpansionArgs {
    /// Enclosing `expansion` node.
    pub(super) exp_node: BashNode,
    /// Next direct child index.
    pub(super) child: BashNode,
    /// Exclusive subtree end index.
    pub(super) subtree_end: NodeIdx,
    /// Whether operator is `=` or `:=`.
    pub(super) is_default_assign: Flag,
    /// Whether the target variable/subscript has already been seen.
    pub(super) saw_target: Flag,
    /// Stack base index to reverse upon completion.
    pub(super) base: SliceIdx,
}

/// One pending work item for single-loop iterative Bash lexical-scope traversal.
pub(super) enum VisitStep<'ast> {
    /// Visit an AST node in Bash execution/lexical order.
    Visit(BashNode),
    /// Push direct children of a node onto the stack in reverse order without an inner loop.
    PushChildren {
        /// Next direct child index.
        child: BashNode,
        /// Exclusive subtree end index.
        subtree_end: NodeIdx,
        /// Stack base index to reverse upon completion.
        base: SliceIdx,
    },
    /// Scan option flag words on a `declaration_command`.
    ScanDeclFlags(ScanDeclFlagsArgs<'ast>),
    /// Queue arguments of a `declaration_command`.
    QueueDeclArgs(QueueDeclArgs),
    /// Queue value words, loop variable, and body of a `for_statement`.
    QueueFor(QueueForArgs),
    /// Queue children of a `${...}` `expansion`.
    QueueExpansion(QueueExpansionArgs),
    /// Pop the active lexical scope frame after a function body finishes.
    PopScope,
    /// Restore `in_arithmetic` flag after leaving an arithmetic context.
    RestoreArith(Flag),
    /// Enter an arithmetic context rooted at `node`.
    EnterArith(BashNode),
    /// Visit an arithmetic expression node.
    ArithVisit(BashNode),
    /// Record an arithmetic assignment target variable after its RHS has been visited.
    ArithAssignVar {
        /// LHS `variable_name` node.
        lhs: BashNode,
        /// Enclosing assignment `binary_expression` node.
        node: BashNode,
        /// Write or read-write access kind.
        access: BindingAccess,
    },
    /// Visit a `variable_assignment` (`name=value` or `arr[idx]=value`).
    Assignment {
        /// Enclosing `variable_assignment` node.
        node: BashNode,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Declare a variable binding at `target_var` anchored to `anchor`.
    DeclareVar {
        /// Bound `variable_name` node.
        target_var: BashNode,
        /// Enclosing declaration anchor node.
        anchor: BashNode,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Record a bare `variable_name` argument of a `declaration_command`.
    DeclVarName {
        /// Bare `variable_name` child node.
        var_node: BashNode,
        /// Enclosing `declaration_command` node.
        decl_node: BashNode,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Record a variable read occurrence at `node`.
    RecordVarRead(BashNode),
}

impl<'ast> Builder<'ast> {
    /// Classify whether `name` is a standard Bash built-in shell variable.
    #[inline]
    pub(super) fn builtin_status(&self, name: SymbolName<'_>) -> BuiltinStatus {
        if self.builtins.contains(&name) {
            BuiltinStatus::Builtin
        } else {
            BuiltinStatus::User
        }
    }

    /// Reverse newly pushed stack entries starting at `base`.
    #[inline]
    pub(super) fn reverse_stack_from(&mut self, base: SliceIdx) {
        if let Some(tail) = self.stack.get_mut(base.0..) {
            tail.reverse();
        }
    }

    /// Queue direct children of `node` via a non-looping `PushChildren` step.
    #[inline]
    pub(super) fn queue_children(&mut self, node: BashNode) {
        let flat = schemas::require_node(self.nodes, node);
        if let Some(first) = node.0.checked_add(1_u32)
            && first < flat.subtree_end.0
        {
            self.stack.push(VisitStep::PushChildren {
                child: BashNode(first),
                subtree_end: flat.subtree_end,
                base: SliceIdx(self.stack.len()),
            });
        }
    }

    /// Advance one declaration-command flag scan step.
    pub(super) fn step_scan_decl_flags(&mut self, mut args: ScanDeclFlagsArgs<'ast>) {
        if args.child.0 < args.subtree_end.0 {
            let cflat = schemas::require_node(self.nodes, args.child);
            if cflat.kind == Node::Word {
                let word = schemas::flat_text(cflat, self.source);
                if word.0.starts_with('-') {
                    args.flags.scan_word(word);
                }
            }
            args.child = BashNode(cflat.subtree_end.0);
            self.stack.push(VisitStep::ScanDeclFlags(args));
            return;
        }
        let in_func = self.scope_depth.0 > 0_usize;
        let (category, placement) =
            if args.keyword.0 == KW_EXPORT_STR || args.flags.export == Flag::Raised {
                (BindingCategory::Export, DeclPlacement::RootOrEnclosing)
            } else if args.keyword.0 == KW_READONLY_STR || args.flags.readonly == Flag::Raised {
                let place = if in_func
                    && args.flags.global == Flag::Lowered
                    && args.keyword.0 != KW_READONLY_STR
                {
                    DeclPlacement::CurrentScope
                } else {
                    DeclPlacement::RootOrEnclosing
                };
                (BindingCategory::Readonly, place)
            } else if args.keyword.0 == KW_LOCAL_STR
                || ((args.keyword.0 == KW_DECLARE_STR || args.keyword.0 == KW_TYPESET_STR)
                    && in_func
                    && args.flags.global == Flag::Lowered)
            {
                (BindingCategory::Local, DeclPlacement::CurrentScope)
            } else {
                (BindingCategory::Variable, DeclPlacement::RootOrEnclosing)
            };
        if let Some(first) = args.node.0.checked_add(1_u32) {
            self.stack.push(VisitStep::QueueDeclArgs(QueueDeclArgs {
                decl_node: args.node,
                child: BashNode(first),
                subtree_end: args.subtree_end,
                category,
                placement,
                base: SliceIdx(self.stack.len()),
            }));
        }
    }

    /// Advance one declaration-command argument queueing step.
    pub(super) fn step_queue_decl_args(&mut self, mut args: QueueDeclArgs) {
        if args.child.0 < args.subtree_end.0 {
            let cflat = schemas::require_node(self.nodes, args.child);
            if cflat.kind == Node::VariableAssignment {
                self.stack.push(VisitStep::Assignment {
                    node: args.child,
                    category: args.category,
                    placement: args.placement,
                });
            } else if cflat.kind == Node::VariableName {
                self.stack.push(VisitStep::DeclVarName {
                    var_node: args.child,
                    decl_node: args.decl_node,
                    category: args.category,
                    placement: args.placement,
                });
            } else {
                self.stack.push(VisitStep::Visit(args.child));
            }
            args.child = BashNode(cflat.subtree_end.0);
            self.stack.push(VisitStep::QueueDeclArgs(args));
        } else {
            self.reverse_stack_from(args.base);
        }
    }

    /// Advance one `for_statement` queueing step.
    pub(super) fn step_queue_for(&mut self, mut args: QueueForArgs) {
        if args.child.0 < args.subtree_end.0 {
            let cflat = schemas::require_node(self.nodes, args.child);
            if cflat.field == Field::Value {
                self.stack.push(VisitStep::Visit(args.child));
            }
            args.child = BashNode(cflat.subtree_end.0);
            self.stack.push(VisitStep::QueueFor(args));
            return;
        }
        if let OptionalIdx::At(var_idx) =
            schemas::first_child_by_field(self.nodes, args.for_node, Field::Variable)
        {
            self.stack.push(VisitStep::DeclareVar {
                target_var: BashNode(var_idx.0),
                anchor: args.for_node,
                category: BindingCategory::Variable,
                placement: DeclPlacement::RootOrEnclosing,
            });
        }
        if let OptionalIdx::At(body_idx) =
            schemas::first_child_by_field(self.nodes, args.for_node, Field::Body)
        {
            self.stack.push(VisitStep::Visit(BashNode(body_idx.0)));
        }
        self.reverse_stack_from(args.base);
    }

    /// Advance one `${...}` expansion queueing step.
    pub(super) fn step_queue_expansion(&mut self, mut args: QueueExpansionArgs) {
        if args.child.0 >= args.subtree_end.0 {
            self.reverse_stack_from(args.base);
            return;
        }
        let cflat = schemas::require_node(self.nodes, args.child);
        if args.saw_target == Flag::Lowered && cflat.kind == Node::VariableName {
            args.saw_target = Flag::Raised;
            if args.is_default_assign == Flag::Raised {
                self.stack.push(VisitStep::DeclareVar {
                    target_var: args.child,
                    anchor: args.exp_node,
                    category: BindingCategory::Variable,
                    placement: DeclPlacement::RootOrEnclosing,
                });
            } else {
                self.stack.push(VisitStep::RecordVarRead(args.child));
            }
        } else if args.saw_target == Flag::Lowered && cflat.kind == Node::Subscript {
            args.saw_target = Flag::Raised;
            if let OptionalIdx::At(arr_var) =
                schemas::first_child_by_field(self.nodes, args.child, Field::Name)
            {
                self.stack
                    .push(VisitStep::RecordVarRead(BashNode(arr_var.0)));
            }
            if let OptionalIdx::At(idx_node) =
                schemas::first_child_by_field(self.nodes, args.child, Field::Index)
            {
                self.stack.push(VisitStep::EnterArith(BashNode(idx_node.0)));
            }
        } else {
            self.stack.push(VisitStep::Visit(args.child));
        }
        args.child = BashNode(cflat.subtree_end.0);
        self.stack.push(VisitStep::QueueExpansion(args));
    }

    /// Process one arithmetic expression node, pushing RHS before LHS assignments.
    pub(super) fn step_arith_visit(&mut self, node: BashNode) {
        let flat = schemas::require_node(self.nodes, node);
        if flat.kind == Node::BinaryExpression
            && let OperatorLookup::Found { start, end, .. } = schemas::operator_lookup(flat)
            && let op_slice = schemas::span_text(start, end, self.source)
            && constants::is_arith_assign_op(op_slice) == Flag::Raised
        {
            if let OptionalIdx::At(lhs_idx) =
                schemas::first_child_by_field(self.nodes, node, Field::Left)
            {
                let lhs = BashNode(lhs_idx.0);
                let lflat = schemas::require_node(self.nodes, lhs);
                if lflat.kind == Node::VariableName {
                    let access = if op_slice.0 == OP_EQ_STR {
                        BindingAccess::Write
                    } else {
                        BindingAccess::ReadWrite
                    };
                    self.stack
                        .push(VisitStep::ArithAssignVar { lhs, node, access });
                } else {
                    self.stack.push(VisitStep::ArithVisit(lhs));
                }
            }
            if let OptionalIdx::At(rhs_idx) =
                schemas::first_child_by_field(self.nodes, node, Field::Right)
            {
                self.stack.push(VisitStep::ArithVisit(BashNode(rhs_idx.0)));
            }
        } else {
            self.queue_children(node);
        }
    }
}
