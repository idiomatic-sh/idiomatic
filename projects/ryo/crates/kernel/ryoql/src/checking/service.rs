//! Validate module declarations, imports, identities and cycles before expanding calls.
use super::interface::CheckingServicePort;
use crate::checking::types::FragmentChecks;
use crate::checking::types::ImportAlias;
use crate::checking::types::ImportIndex;
use crate::checking::types::RefusedImport;
use crate::checking::types::{ImportGraph, ImportIndexes};
use crate::linking::errors::LinkFault;
use crate::linking::errors::LinkingError;
use crate::linking::types::ImportTarget;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::operation_shapes::constants as operation_shapes_constants;
use crate::program::types::FragmentProgram;
use crate::program::types::FragmentPrograms;
use crate::program::types::ImportDeclaration;
use crate::program::types::LetStep;
use crate::program::types::RelationSignature;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use instrumentation::Instruments;
use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Validate fragment declarations, target modules and import cycles.
#[derive(Debug)]
pub(super) struct CheckingService<I> {
    /// Instruments supplied by the checker.
    instruments: I,
}
impl<I: Instruments> CheckingService<I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// The checks of a catalog's fragments, in the order a link makes them: each fragment's step names, signature and
    /// aliases, stopping at the first refused; then each fragment's import targets against the bundle's modules; then the
    /// import cycles among the fragments.
    fn check_fragments(
        &self,
        bundle: &RyoQlQuery,
        fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
        mut resolved: BTreeMap<QuerySourceId, Vec<ImportTarget>>,
    ) -> FragmentChecks {
        if fragments.is_empty() && resolved.is_empty() {
            return FragmentChecks::default();
        }
        let point = concat!(module_path!(), stringify!(::fragments_checked)).into();
        self.instruments.measure(point, || {
            let mut checks = FragmentChecks::default();
            for (id, fragment) in fragments {
                let indexed = validate_step_names(id, &fragment.steps)
                    .and_then(|()| validate_fragment_signature(id, fragment))
                    .and_then(|()| {
                        imports_for(
                            id,
                            &fragment.imports,
                            resolved.remove(id).unwrap_or_default(),
                        )
                    });
                match indexed {
                    Ok(indexed) => {
                        let _first = checks.imports.insert(id.clone(), indexed);
                    }
                    Err(refused) => {
                        checks.refused = Some(refused);
                        return checks;
                    }
                }
            }
            if !resolved.is_empty() {
                // A graph entry without a declaring fragment has no trustworthy source or span.
                checks.refused = Some(
                    LinkFailure::from(LinkRefusal {
                        source_id: &bundle.root.id,
                        span: QuerySpan {
                            start: 0_usize.into(),
                            end: 0_usize.into(),
                        },
                        trace: &[],
                        message: LinkFault::ExtraResolution,
                    })
                    .0,
                );
                return checks;
            }
            for (id, aliases) in &checks.imports {
                let one = BTreeMap::from([(id.clone(), aliases.clone())]);
                if let Err(refused) = validate_import_targets(bundle, &one) {
                    checks.target = Some(RefusedImport {
                        source: id.clone(),
                        error: refused,
                    });
                    break;
                }
            }
            let (mut colors, mut path) = (BTreeSet::new(), Vec::new());
            for source in fragments.keys() {
                if let Err(cycle) = visit(source, &checks.imports, &mut colors, &mut path) {
                    checks.cycle = Some(cycle);
                    break;
                }
            }
            checks
        })
    }
    /// Validate the root against previously checked fragments.
    fn validate_root(
        resolved: Vec<ImportTarget>,
        bundle: &RyoQlQuery,
        root: &WrittenProgram,
        checks: &FragmentChecks,
    ) -> Result<ImportIndex, LinkingError> {
        let root_id = bundle.root.id.clone();
        validate_step_names(&root_id, &root.steps)?;
        let root_imports = imports_for(&root_id, &root.imports, resolved)?;
        if let Some(refused) = &checks.refused {
            return Err(refused.clone());
        }
        let own = BTreeMap::from([(root_id.clone(), root_imports.clone())]);
        let own_target = validate_import_targets(bundle, &own);
        match (&checks.target, own_target) {
            (Some(target), Err(_)) if target.source < root_id => {
                return Err(target.error.clone());
            }
            (_, Err(target_error)) => return Err(target_error),
            (Some(target), Ok(())) => return Err(target.error.clone()),
            (None, Ok(())) => {}
        }
        reject_root_cycles(&root_id, &root_imports, &checks.imports)?;
        if let Some(cycle) = &checks.cycle {
            return Err(cycle.clone());
        }
        Ok(root_imports)
    }
}

impl<I: Instruments> CheckingServicePort for CheckingService<I> {
    fn fragments_checked(
        &self,
        bundle: &RyoQlQuery,
        root: &WrittenProgram,
        fragments: &FragmentPrograms,
        imports: ImportGraph,
    ) -> Result<ImportIndexes, LinkingError> {
        let checks = self.check_fragments(bundle, &fragments.0, imports.fragments);
        let root = Self::validate_root(imports.root, bundle, root, &checks)?;
        Ok(ImportIndexes {
            root,
            fragments: checks.imports,
        })
    }
}

/// Index exactly the declarations in this document and reject duplicate aliases.
fn imports_for(
    source: &QuerySourceId,
    imports: &[ImportDeclaration],
    targets: Vec<ImportTarget>,
) -> Result<ImportIndex, LinkingError> {
    let mut indexed = ImportIndex::default();
    let mut targets = targets.into_iter();
    for import in imports {
        let Some(target) = targets.next().filter(|target| target.span == import.span) else {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: import.span,
                trace: &[],
                message: LinkFault::MissingResolution,
            })
            .0);
        };
        if indexed
            .0
            .insert(ImportAlias(import.alias.as_ref().into()), target)
            .is_some()
        {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: import.span,
                trace: &[],
                message: LinkFault::DuplicateImportAlias,
            })
            .0);
        }
    }
    if let Some(extra) = targets.next() {
        return Err(LinkFailure::from(LinkRefusal {
            source_id: source,
            span: extra.span,
            trace: &[],
            message: LinkFault::ExtraResolution,
        })
        .0);
    }
    Ok(indexed)
}

/// Rejects repeated step names within one source module.
fn validate_step_names(source: &QuerySourceId, steps: &[LetStep]) -> Result<(), LinkingError> {
    let mut names = BTreeSet::new();
    for step in steps {
        if !names.insert(step.name.0.as_ref()) {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: step.span,
                trace: &[],
                message: format!(
                    "step `{}` is declared more than once in this source",
                    step.name.0
                ),
            })
            .0);
        }
    }
    Ok(())
}

/// Checks a fragment's input, parameter, and output signature for valid unique names.
fn validate_fragment_signature(
    source: &QuerySourceId,
    fragment: &FragmentProgram,
) -> Result<(), LinkingError> {
    let mut names = BTreeSet::new();
    for input in &fragment.inputs {
        if !names.insert(input.name.as_ref()) {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: input.span,
                trace: &[],
                message: format!(
                    "fragment input `{}` is declared more than once",
                    input.name.as_ref()
                ),
            })
            .0);
        }
        validate_relation_signature(source, &input.relation)?;
    }
    for parameter in &fragment.parameters {
        if !names.insert(parameter.parameter.as_ref()) {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: parameter.span,
                trace: &[],
                message: format!(
                    "fragment parameter `{}` is declared more than once",
                    parameter.parameter.as_ref()
                ),
            })
            .0);
        }
        if operation_shapes_constants::fragment_scalar_kind_named(parameter.kind.as_ref()).is_none()
        {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: parameter.span,
                trace: &[],
                message: format!(
                    "unsupported fragment parameter type `{}`",
                    parameter.kind.as_ref()
                ),
            })
            .0);
        }
    }
    validate_relation_signature(source, &fragment.output)
}

/// Checks that relation signature columns use supported kinds and unique names.
fn validate_relation_signature(
    source: &QuerySourceId,
    signature: &RelationSignature,
) -> Result<(), LinkingError> {
    let mut names = BTreeSet::new();
    for column in &signature.columns {
        if operation_shapes_constants::relation_cell_kind_named(column.kind.as_ref()).is_none() {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: column.span,
                trace: &[],
                message: format!("unknown relation cell type `{}`", column.kind.as_ref()),
            })
            .0);
        }
        if !names.insert(column.name.as_ref()) {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: column.span,
                trace: &[],
                message: format!(
                    "relation column `{}` is declared more than once",
                    column.name.as_ref()
                ),
            })
            .0);
        }
    }
    Ok(())
}

/// Rejects imports whose target module is absent from the immutable bundle.
fn validate_import_targets(
    bundle: &RyoQlQuery,
    imports: &BTreeMap<QuerySourceId, ImportIndex>,
) -> Result<(), LinkingError> {
    for (source, aliases) in imports {
        for import in aliases.0.values() {
            let target = import.target.clone()?;
            if !bundle.modules.index.modules.contains_key(&target) {
                return Err(LinkFailure::from(LinkRefusal {
                    source_id: source,
                    span: import.span,
                    trace: &[QueryTraceSite {
                        source_id: source.clone(),
                        target_id: target.clone(),
                        span: import.span,
                    }],
                    message: format!(
                        "query module `{}` was not supplied in the bundle",
                        target.as_ref()
                    ),
                })
                .0);
            }
        }
    }
    Ok(())
}

/// Walks the imports from `source`, refusing an import that reaches a module the walk is in.
fn visit(
    source: &QuerySourceId,
    imports: &BTreeMap<QuerySourceId, ImportIndex>,
    colors: &mut BTreeSet<QuerySourceId>,
    path: &mut Vec<QueryTraceSite>,
) -> Result<(), LinkingError> {
    let _new_color = colors.insert(source.clone());
    for import in imports
        .get(source)
        .into_iter()
        .flat_map(|index| index.0.values())
    {
        let target = import.target.clone()?;
        let edge = QueryTraceSite {
            source_id: source.clone(),
            target_id: target.clone(),
            span: import.span,
        };
        if colors.contains(&target) {
            let mut trace = path.clone();
            trace.push(edge);
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: import.span,
                trace: &trace,
                message: format!("query module import cycle reaches `{}`", target.as_ref()),
            })
            .0);
        }
        path.push(edge);
        visit(&target, imports, colors, path)?;
        let _edge = path.pop();
    }
    let _removed_color = colors.remove(source);
    Ok(())
}

/// Rejects an import cycle a root reaches, before expansion begins: the walk from the root, over its own imports and then
/// the fragments'.
fn reject_root_cycles(
    root: &QuerySourceId,
    own: &ImportIndex,
    fragments: &BTreeMap<QuerySourceId, ImportIndex>,
) -> Result<(), LinkingError> {
    let mut colors = BTreeSet::from([root.clone()]);
    let mut path = Vec::new();
    for import in own.0.values() {
        let target = import.target.clone()?;
        let edge = QueryTraceSite {
            source_id: root.clone(),
            target_id: target.clone(),
            span: import.span,
        };
        if colors.contains(&target) {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: root,
                span: import.span,
                trace: &[edge],
                message: format!("query module import cycle reaches `{}`", target.as_ref()),
            })
            .0);
        }
        path.push(edge);
        visit(&target, fragments, &mut colors, &mut path)?;
        let _edge = path.pop();
    }
    Ok(())
}

impl Borrow<str> for ImportAlias {
    fn borrow(&self) -> &str {
        &self.0
    }
}
