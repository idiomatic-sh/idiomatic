//! Engine relation filling, host table loading, and named relation reads.

use super::interface::HostTables;
use super::schema::{catalog_shape, check_column_extent, count_lines, named_shape};
use super::types::{
    EngineFillResult, EngineRelationKind, ExtentBounds, NamedReadResult, WordTranslationCache,
};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::constants::WRONG_NAMED_TABLE_COUNT;
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::{ExecutablePermission, FileRead, HostSource, InputReadFailure};
use ryo_language::{
    FactSource, FileProject, FileRelation, FileRows, NamedRequest, Symbols, WalkError, WalkRequest,
};
use ryo_operators::FileBuffers;
use ryo_relations::{Catalog, FileId, LanguageName, Missing, Relation, RelationName};
use ryo_symbols::{Dictionary, Intern as _, TextBytes};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, ReservedWords, RowCount, StoredRead as _, TableFill,
    TableWrite as _, Tables,
};
use ryo_tree::FileTree;

use std::collections::BTreeMap;

/// Writes an empty engine table together with a catalog [`PartialRead`].
fn empty_with_partial<S>(
    buffers: &mut FileBuffers<S>,
    prepared: &S::Prepared,
    relation: Relation,
    reason: &InputReadFailure,
) -> EngineFillResult<S::Table>
where
    S: Tables,
{
    let writer = ryo_operators::run::service::write(buffers, prepared, RowCount::from(0_usize));
    let partial = PartialRead::catalog(
        relation,
        PartialCause::from(reason.as_ref().to_owned()),
        Missing::Any,
    );
    EngineFillResult {
        table: writer.finish(),
        partial: Some(partial),
    }
}

/// Synthesizes one built-in engine filesystem relation for the visited file.
#[expect(
    clippy::too_many_arguments,
    reason = "Engine relation synthesis needs catalog, relation identity, file state, buffers, and run dictionary."
)]
pub(crate) fn fill_engine_relation<S, Cat>(
    catalog: &Cat,
    kind: EngineRelationKind,
    relation: Relation,
    file_id: FileId,
    read: FileRead<'_>,
    executable: Result<ExecutablePermission, &InputReadFailure>,
    buffers: &mut FileBuffers<S>,
    run_words: &mut Dictionary,
) -> EngineFillResult<S::Table>
where
    S: Tables,
    Cat: Catalog,
{
    let shape = catalog_shape(catalog, relation);
    let prepared = ryo_operators::run::service::prepare(buffers, &shape);
    let file_word = CellWord::from(u64::from(u32::from(file_id)));
    match kind {
        EngineRelationKind::File => match read {
            FileRead::Available { .. } | FileRead::Unreadable(_) => {
                let mut writer =
                    ryo_operators::run::service::write(buffers, &prepared, RowCount::from(1_usize));
                writer.row(&[file_word]);
                EngineFillResult {
                    table: writer.finish(),
                    partial: None,
                }
            }
            FileRead::Missing(reason) => empty_with_partial(buffers, &prepared, relation, reason),
        },
        EngineRelationKind::Executable => match executable {
            Ok(perm) => {
                let flag = u64::from(perm == ExecutablePermission::Executable);
                let mut writer =
                    ryo_operators::run::service::write(buffers, &prepared, RowCount::from(1_usize));
                writer.row(&[file_word, CellWord::from(flag)]);
                EngineFillResult {
                    table: writer.finish(),
                    partial: None,
                }
            }
            Err(failure) => empty_with_partial(buffers, &prepared, relation, failure),
        },
        EngineRelationKind::LineCount => match read {
            FileRead::Available { bytes, .. } => {
                let lines = u64::try_from(usize::from(count_lines(bytes))).unwrap_or(u64::MAX);
                let mut writer =
                    ryo_operators::run::service::write(buffers, &prepared, RowCount::from(1_usize));
                writer.row(&[file_word, CellWord::from(lines)]);
                EngineFillResult {
                    table: writer.finish(),
                    partial: None,
                }
            }
            FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                empty_with_partial(buffers, &prepared, relation, reason)
            }
        },
        EngineRelationKind::ReadFailure => match read {
            FileRead::Available { .. } => {
                let writer =
                    ryo_operators::run::service::write(buffers, &prepared, RowCount::from(0_usize));
                EngineFillResult {
                    table: writer.finish(),
                    partial: None,
                }
            }
            FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                let sym = run_words.intern(TextBytes::from(reason.as_ref().as_bytes()));
                let mut writer =
                    ryo_operators::run::service::write(buffers, &prepared, RowCount::from(1_usize));
                writer.row(&[
                    file_word,
                    CellWord::from(u64::from(u32::from(sym))),
                    CellWord::from(0_u64),
                ]);
                EngineFillResult {
                    table: writer.finish(),
                    partial: None,
                }
            }
        },
    }
}

/// Fills only the [`HostSource`] tables referenced by this worker job, retaining per-source
/// refusals for dependent bindings without aborting unrelated bindings.
pub(crate) fn fill_job_host_tables<S, H>(
    referenced: &[HostSource],
    suppliers: &[H],
    buffers: &mut FileBuffers<S>,
    words: &mut Dictionary,
) -> BTreeMap<HostSource, Result<S::Table, FileRefusal>>
where
    S: Tables,
    H: HostTables,
{
    let mut results: BTreeMap<HostSource, Result<S::Table, FileRefusal>> = BTreeMap::new();
    for &source in referenced {
        if results.contains_key(&source) {
            continue;
        }
        let supplier_idx = usize::from(source.supplier);
        let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
        let result = match suppliers.get(supplier_idx) {
            Some(host) => match host.shapes().get(table_idx) {
                Some(shape) => {
                    let prepared = ryo_operators::run::service::prepare(buffers, shape);
                    let mut filler = ryo_operators::run::service::write_filled(buffers, &prepared);
                    match host.fill(source.table, words, &mut filler) {
                        Ok(()) => match ryo_operators::run::service::filled(buffers, filler) {
                            Ok(validated) => {
                                Ok(ryo_operators::run::service::bound(buffers, &validated))
                            }
                            Err(table_err) => Err(FileRefusal::Table(table_err)),
                        },
                        Err(refusal) => Err(refusal),
                    }
                }
                None => Err(FileRefusal::Operator(
                    ryo_operators::OperatorFault::MissingInput,
                )),
            },
            None => Err(FileRefusal::Operator(
                ryo_operators::OperatorFault::MissingInput,
            )),
        };
        let _old = results.insert(source, result);
    }
    results
}

/// Dispatches `FactSource::named` over typed fillers without naming any erased domain sink.
fn invoke_named_fill<F, W>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    fillers: &mut [W],
) -> Vec<Result<FileRows, WalkError>>
where
    F: FactSource + ?Sized,
    W: TableFill,
{
    fn with_sinks<S, R>(
        cap: Count,
        call: impl FnOnce(&mut [S]) -> R,
        build: impl FnOnce(&mut Vec<S>),
    ) -> R {
        let mut refs = Vec::with_capacity(usize::from(cap));
        build(&mut refs);
        call(&mut refs)
    }

    with_sinks(
        Count::from(fillers.len()),
        |sinks| facts.named(request, sinks),
        |sinks| {
            for filler in fillers.iter_mut() {
                sinks.push(filler);
            }
        },
    )
}

/// Read-only parameters for [`read_named_tables`].
pub(crate) struct NamedReadContext<'a> {
    /// Producing language name for provider diagnostics.
    pub language: &'a LanguageName,
    /// Surviving unique named schemas in name order.
    pub schemas: &'a [&'a FileRelation],
    /// Finished file syntax tree.
    pub tree: &'a FileTree,
    /// Original walk request for this file.
    pub walk: WalkRequest<'a>,
    /// Read-only project observation view.
    pub observe: &'a dyn FileProject,
    /// File extent bounds for cell validation.
    pub bounds: ExtentBounds,
}

/// Validates one named relation filler against `ctx.bounds`, binding words on its first symbol column.
#[expect(
    clippy::too_many_arguments,
    reason = "Named validation bridges schema, filler, provider context, named/run dictionaries, cache, and buffers."
)]
fn finish_named_schema<S>(
    schema: &FileRelation,
    rel_name: RelationName,
    filler: S::Filler,
    ctx: &NamedReadContext<'_>,
    named_words: &Dictionary,
    run_words: &mut Dictionary,
    reserved: &ReservedWords,
    named_cache: &mut WordTranslationCache,
    buffers: &mut FileBuffers<S>,
) -> Result<S::Table, FileRefusal>
where
    S: Tables,
{
    let validated = ryo_operators::run::service::filled(buffers, filler).map_err(|table_err| {
        FileRefusal::Fill {
            relation: rel_name.clone(),
            error: table_err,
        }
    })?;
    let mut words_bound = false;
    for (idx, col) in schema.columns.iter().enumerate() {
        let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let (nonempty, fault) = {
            let raw_reader = ryo_operators::run::service::raw(buffers, &validated);
            let nonempty = usize::from(raw_reader.rows()) > 0_usize;
            let fault = check_column_extent(col.kind, col.name, &raw_reader, col_num, ctx.bounds);
            (nonempty, fault)
        };
        if col.kind == CellKind::Symbol && nonempty && !words_bound {
            let map = named_cache.snapshot(named_words, run_words, reserved);
            ryo_operators::run::service::bind_words(buffers, &validated, || map);
            words_bound = true;
        }
        if let Some(found) = fault {
            return Err(FileRefusal::Provider {
                language: ctx.language.clone(),
                relation: rel_name,
                fault: found,
            });
        }
    }
    Ok(ryo_operators::run::service::bound(buffers, &validated))
}

/// Reads all surviving language-declared named relations once in name order, retaining separate
/// results, errors, and partials per schema.
#[expect(
    clippy::too_many_arguments,
    reason = "Named relation read bridges provider, named dictionary, run dictionary, cache, and buffers."
)]
pub(crate) fn read_named_tables<S, F>(
    facts: &mut F,
    ctx: &NamedReadContext<'_>,
    named_words: &mut Dictionary,
    symbols: &mut Symbols,
    run_words: &mut Dictionary,
    reserved: &ReservedWords,
    named_cache: &mut WordTranslationCache,
    buffers: &mut FileBuffers<S>,
) -> NamedReadResult<S::Table>
where
    S: Tables,
    F: FactSource + ?Sized,
{
    let mut out = NamedReadResult::default();
    if ctx.schemas.is_empty() {
        return out;
    }
    let mut fillers = Vec::with_capacity(ctx.schemas.len());
    for schema in ctx.schemas {
        let shape = named_shape(schema);
        let prepared = ryo_operators::run::service::prepare(buffers, &shape);
        fillers.push(ryo_operators::run::service::write_filled(
            buffers, &prepared,
        ));
    }
    let request = NamedRequest {
        tree: ctx.tree,
        relations: ctx.schemas,
        request: ctx.walk,
        project: ctx.observe,
        words: named_words,
        symbols,
    };
    let answers = invoke_named_fill(facts, request, &mut fillers);
    if answers.len() != ctx.schemas.len() {
        for schema in ctx.schemas {
            let rel_name = RelationName::from(<&str>::from(schema.name).to_owned());
            let _old = out.errors.insert(
                rel_name.clone(),
                FileRefusal::Relation {
                    relation: rel_name,
                    cause: PartialCause::from(WRONG_NAMED_TABLE_COUNT.to_owned()),
                },
            );
        }
        return out;
    }
    for ((schema, filler), answer) in ctx.schemas.iter().zip(fillers).zip(answers) {
        let rel_name = RelationName::from(<&str>::from(schema.name).to_owned());
        let rows_status = match answer {
            Ok(status) => status,
            Err(err) => {
                let _old = out.errors.insert(
                    rel_name.clone(),
                    FileRefusal::Relation {
                        relation: rel_name,
                        cause: PartialCause::from(err.to_string()),
                    },
                );
                continue;
            }
        };
        if let FileRows::Partial(message) = rows_status {
            let _old = out.partials.insert(
                rel_name.clone(),
                PartialRead::named(
                    rel_name.clone(),
                    PartialCause::from(message.as_ref().to_owned()),
                    Missing::Any,
                ),
            );
        }
        match finish_named_schema(
            schema,
            rel_name.clone(),
            filler,
            ctx,
            named_words,
            run_words,
            reserved,
            named_cache,
            buffers,
        ) {
            Ok(table) => {
                let _old_table = out.tables.insert(rel_name, table);
            }
            Err(refusal) => {
                let _old_err = out.errors.insert(rel_name, refusal);
            }
        }
    }
    out
}
