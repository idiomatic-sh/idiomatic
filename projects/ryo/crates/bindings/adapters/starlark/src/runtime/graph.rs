//! Library AST parsing, import validation, and iterative topological ordering.

use crate::constants;
use crate::errors;
use crate::types::{LibIndex, ParsedLibrary, PlannedLibraries};
use ryo_bindings::{BindingError, BindingModule, BindingModulePath, BindingSourceText};
use starlark::syntax::{AstModule, Dialect};
use std::collections::BTreeMap;

/// Return the canonical Starlark dialect used to parse prelude, library, and entry modules.
pub(crate) const fn starlark_dialect() -> Dialect {
    let mut dialect = Dialect::Standard;
    dialect.enable_top_level_stmt = true;
    dialect
}

/// Parse one Starlark source text into an `AstModule`, mapping syntax faults to `BindingError::Evaluation`.
pub(crate) fn parse_ast(
    path: &BindingModulePath,
    source: &BindingSourceText,
) -> Result<AstModule, BindingError> {
    let dialect = starlark_dialect();
    match AstModule::parse(path.0.as_ref(), String::from(source.0.as_ref()), &dialect) {
        Ok(ast) => Ok(ast),
        Err(err) => Err(errors::evaluation(&err.to_string())),
    }
}

/// Three-state visit marker for iterative cycle-detecting topological sort.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitState {
    /// Library has not yet been entered.
    Unvisited,
    /// Library is currently on the active DFS path.
    Visiting,
    /// Library and all of its transitive imports have been ordered.
    Visited,
}

/// Explicit DFS stack frame for iterative topological ordering.
enum DfsFrame {
    /// Enter library and schedule its dependencies.
    Enter(LibIndex),
    /// Mark library complete and append it to topological output.
    Exit(LibIndex),
}

/// Parse one library module and resolve every `load(...)` target against the declared library index.
fn parse_one_library(
    lib: &BindingModule,
    index: &BTreeMap<BindingModulePath, LibIndex>,
) -> Result<ParsedLibrary, BindingError> {
    let ast = parse_ast(&lib.path, &lib.source)?;
    let deps = ast
        .loads()
        .iter()
        .map(
            |load| match index.get(&BindingModulePath(Box::from(load.module_id))) {
                Some(&dep_idx) => Ok(dep_idx),
                None => Err(errors::unknown_import(load.module_id)),
            },
        )
        .collect::<Result<Vec<LibIndex>, BindingError>>()?;
    Ok(ParsedLibrary {
        path: BindingModulePath(Box::from(lib.path.0.as_ref())),
        ast,
        deps,
    })
}

/// Parse all library modules and compute a deterministic topological evaluation order.
pub(crate) fn plan_libraries(
    libraries: &[BindingModule],
) -> Result<PlannedLibraries, BindingError> {
    let index: BTreeMap<BindingModulePath, LibIndex> = libraries
        .iter()
        .enumerate()
        .map(|(idx, lib)| {
            (
                BindingModulePath(Box::from(lib.path.0.as_ref())),
                LibIndex(idx),
            )
        })
        .collect();
    let parsed = libraries
        .iter()
        .map(|lib| parse_one_library(lib, &index))
        .collect::<Result<Vec<ParsedLibrary>, BindingError>>()?;
    let count = parsed.len();
    let mut state = vec![VisitState::Unvisited; count];
    let mut order = Vec::with_capacity(count);
    let mut work = Vec::with_capacity(count.saturating_mul(2));
    work.extend((0..count).rev().map(|idx| DfsFrame::Enter(LibIndex(idx))));
    while let Some(frame) = work.pop() {
        match frame {
            DfsFrame::Enter(idx) => {
                let Some(current) = state.get(idx.0).copied() else {
                    return Err(errors::evaluation(constants::ERR_LIBRARY_INDEX));
                };
                match current {
                    VisitState::Visited => {}
                    VisitState::Visiting => return Err(BindingError::CyclicImport),
                    VisitState::Unvisited => {
                        if let Some(slot) = state.get_mut(idx.0) {
                            *slot = VisitState::Visiting;
                        }
                        work.push(DfsFrame::Exit(idx));
                        if let Some(lib) = parsed.get(idx.0) {
                            work.extend(lib.deps.iter().rev().copied().map(DfsFrame::Enter));
                        }
                    }
                }
            }
            DfsFrame::Exit(idx) => {
                if let Some(slot) = state.get_mut(idx.0)
                    && *slot == VisitState::Visiting
                {
                    *slot = VisitState::Visited;
                    order.push(idx);
                }
            }
        }
    }
    Ok(PlannedLibraries { parsed, order })
}
