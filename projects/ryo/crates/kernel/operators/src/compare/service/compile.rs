//! Zero-fallback Stage-2 program compiler coordinator, relation interner, and clause hoist table.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompareProgram, CompiledCycleSpec, CompiledSubquery, CycleId, RelationId, SubqueryId,
};
use super::compile_clause::compile_clause;
use super::compile_expr::compile_expr;
use crate::direct_match::schema::RuleOrdinal;
use ryo_plan::compare_plan::types::{CompareExpr, ComparePlan};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Program-wide relation interner assigning dense validated `RelationId`s.
pub(super) struct RelationInterner {
    /// Ordered unique relation names indexed by `RelationId`.
    names: Vec<Box<str>>,
    /// Lookup from relation name to `RelationId`.
    by_name: BTreeMap<Box<str>, RelationId>,
}

impl RelationInterner {
    /// Construct an empty relation interner.
    fn new() -> Self {
        Self {
            names: Vec::new(),
            by_name: BTreeMap::new(),
        }
    }

    /// Intern `name` and return its dense `RelationId`.
    pub(super) fn intern(&mut self, name: &str) -> RelationId {
        if let Some(&id) = self.by_name.get(name) {
            return id;
        }
        let id = RelationId(self.names.len());
        let boxed: Box<str> = Box::from(name);
        self.names.push(boxed.clone());
        self.by_name.extend([(boxed, id)]);
        id
    }
}

/// Clause-scoped table hoisting every nested subquery and cycle check upfront in topological post-order.
pub(super) struct ClauseHoist<'a> {
    /// Program-wide relation interner.
    relations: &'a mut RelationInterner,
    /// Hoisted antijoins, semijoins, and group-counts in topological post-order.
    pub(super) subqueries: Vec<CompiledSubquery>,
    /// Hoisted Tarjan SCC cycle specs from every reachable predicate in the clause.
    pub(super) cycles: Vec<CompiledCycleSpec>,
}

impl<'a> ClauseHoist<'a> {
    /// Create a fresh clause hoist table backed by `relations`.
    pub(super) const fn new(relations: &'a mut RelationInterner) -> Self {
        Self {
            relations,
            subqueries: Vec::new(),
            cycles: Vec::new(),
        }
    }

    /// Intern one relation name into the program-wide table.
    pub(super) fn intern_relation(&mut self, name: &str) -> RelationId {
        self.relations.intern(name)
    }

    /// Register one compiled subquery and return its `SubqueryId`.
    pub(super) fn push_subquery(&mut self, spec: CompiledSubquery) -> SubqueryId {
        let id = SubqueryId(self.subqueries.len());
        self.subqueries.push(spec);
        id
    }

    /// Compile and register one `ComparePredicate::Cyclic` spec, rejecting tuple vertices.
    pub(super) fn compile_cycle(
        &mut self,
        edge_relation: &str,
        src_column: Count,
        dst_column: Count,
        from_expr: &CompareExpr,
        to_expr: &CompareExpr,
    ) -> Result<CycleId, CompareCompileError> {
        if matches!(from_expr, CompareExpr::Tuple(_)) || matches!(to_expr, CompareExpr::Tuple(_)) {
            return Err(CompareCompileError::UnsupportedTupleConversion);
        }
        let rel_id = self.relations.intern(edge_relation);
        let spec = CompiledCycleSpec {
            edge_relation: rel_id,
            src_column,
            dst_column,
            from_expr: compile_expr(from_expr)?,
            to_expr: compile_expr(to_expr)?,
        };
        let id = CycleId(self.cycles.len());
        self.cycles.push(spec);
        Ok(id)
    }
}

/// Compile a slice of per-rule `ComparePlan`s into one `CompareProgram`, rejecting unbounded joins.
pub(super) fn compile_compare_plans(
    plans: &[ComparePlan],
) -> Result<CompareProgram, CompareCompileError> {
    let total_clauses: usize = plans.iter().map(|plan| plan.clauses.len()).sum();
    let mut relations = RelationInterner::new();
    let mut clauses = Vec::with_capacity(total_clauses);
    for (rule_idx, clause) in plans
        .iter()
        .enumerate()
        .flat_map(|(idx, plan)| plan.clauses.iter().map(move |clause| (idx, clause)))
    {
        clauses.push(compile_clause(
            RuleOrdinal(rule_idx),
            clause,
            &mut relations,
        )?);
    }
    Ok(CompareProgram {
        relations: relations.names.into_boxed_slice(),
        clauses: clauses.into_boxed_slice(),
    })
}
