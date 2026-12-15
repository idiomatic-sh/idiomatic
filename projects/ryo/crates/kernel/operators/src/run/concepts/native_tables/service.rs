//! Read a projected relation directly from the current file's native syntax data.
use super::interface::NativeTablesServicePort;
use super::schema::Projection;
use crate::compare::types::{LiteralWord, Scalar};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::concepts::select_execution::service as select_execution;
use crate::operator_catalog::concepts::select_execution::service::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::TreeForm;
use crate::run::concepts::writers::interface::WriterStoreServicePort as _;
use crate::run::types::WorkerStorage;
use crate::run::types::{FieldWords, FileBuffers, NativeExtent, TextCarriage};
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord, Count, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{Element, FieldCode, FileSummary, KindBits, TokenText};

/// A place in the original input, measured in physical lines and bytes.
struct SourcePlace {
    /// Line number beginning at one.
    line: Count,
    /// Byte displacement from the line's start, beginning at zero.
    column: Count,
}

/// CR, LF and CRLF each introduce one physical line.
fn location(
    starts: &mut Vec<Count>,
    source: OpenFileBytes<'_>,
    offset: Offset,
) -> Result<SourcePlace, OperatorFault> {
    let bytes = <&[u8]>::from(source);
    let offset =
        usize::try_from(u32::from(offset)).map_err(|_overflow| OperatorFault::InvalidSpan)?;
    if offset > bytes.len() {
        return Err(OperatorFault::InvalidSpan);
    }
    if starts.is_empty() {
        starts.push(0.into());
        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' || *byte == b'\r' && bytes.get(index + 1) != Some(&b'\n') {
                starts.push((index + 1).into());
            }
        }
    }
    let line = starts.partition_point(|start| usize::from(*start) <= offset);
    let Some(line_idx) = line.checked_sub(1) else {
        return Err(OperatorFault::InvalidSpan);
    };
    let Some(&start) = starts.get(line_idx) else {
        return Err(OperatorFault::InvalidSpan);
    };
    Ok(SourcePlace {
        line: line.into(),
        column: (offset - usize::from(start)).into(),
    })
}

/// Intern one source spelling and return its table word.
fn symbol(resources: &mut impl FileResourcesServicePort, bytes: TextBytes<'_>) -> CellWord {
    u64::from(u32::from(resources.intern_word(bytes))).into()
}

/// Slice sorted tree positions to the visible file extent.
fn cut_positions(slice: &[Position], extent: NativeExtent, limit: Position) -> &[Position] {
    match extent {
        NativeExtent::Whole => slice,
        NativeExtent::Own => {
            let end = slice.partition_point(|pos| *pos < limit);
            slice.get(..end).unwrap_or(slice)
        }
        NativeExtent::Filled => &[],
    }
}

/// Parameters for a kind/field bucket scan over a native syntax tree relation.
#[derive(Clone, Copy)]
pub(crate) struct BucketScan<'a> {
    /// Physical projection descriptor.
    pub projection: Projection<'a>,
    /// Visible tree extent (`Own` or `Whole`).
    pub extent: NativeExtent,
    /// Open file word written into file columns.
    pub file: CellWord,
    /// Source ordinal within the select predicate.
    pub source_ordinal: SourceOrdinal,
    /// Bound select condition to inspect for kind/field literal constraints.
    pub condition: &'a Scalar,
    /// Optional upper bound on total bucket rows when an upstream `Base` is already materialized.
    pub max_bucket_rows: Option<Count>,
}

/// Collect the matching ordered tree position slices for a kind or field bucket scan.
fn bucket_slices<'a, S, P>(
    inputs: &'a P,
    resources: &mut impl FileResourcesServicePort,
    form: TreeForm,
    extent: NativeExtent,
    required: &[LiteralWord],
) -> Result<Option<Vec<&'a [Position]>>, OperatorFault>
where
    S: Tables,
    P: PlanInputsServicePort<S>,
{
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => FileSummary::from(tree).own_end,
        NativeExtent::Whole => Position::from(
            u32::try_from(usize::from(FileSummary::from(tree).elements))
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ),
        NativeExtent::Filled => return Ok(None),
    };
    let mut slices = Vec::new();
    match form {
        TreeForm::Elements => {
            let kind_words = inputs.kind_words();
            if inputs
                .tree_reader()
                .kinds(tree)
                .any(|code| usize::from(u16::from(code)) >= kind_words.len())
            {
                return Err(OperatorFault::Unbound);
            }
            for (code, word) in kind_words.iter().enumerate() {
                let target = LiteralWord(u64::from(*word));
                if required.binary_search(&target).is_ok()
                    && let Ok(code) = u16::try_from(code)
                {
                    let slice = cut_positions(&tree[KindBits::from(code)], extent, limit);
                    if !slice.is_empty() {
                        slices.push(slice);
                    }
                }
            }
        }
        TreeForm::Edges => {
            if let TextLookup::Found(empty_id) = resources.find_word([].as_slice().into()) {
                let empty_word = LiteralWord(u64::from(u32::from(empty_id)));
                if required.binary_search(&empty_word).is_ok() {
                    return Ok(None);
                }
            }
            let field_words = match inputs.field_words() {
                FieldWords::Fixed(words) | FieldWords::File(words) => words,
            };
            for (code, word) in field_words.iter().enumerate() {
                let target = LiteralWord(u64::from(*word));
                if required.binary_search(&target).is_ok()
                    && let Ok(code) = u16::try_from(code)
                {
                    let slice = cut_positions(&tree[FieldCode::from(code)], extent, limit);
                    if !slice.is_empty() {
                        slices.push(slice);
                    }
                }
            }
        }
        TreeForm::Places | TreeForm::TokenLinks => return Ok(None),
    }
    Ok(Some(slices))
}

/// Bucket-materialized table paired with the logical column already filtered by the tree bucket index.
pub(crate) struct BucketedTable<T> {
    /// Temporary table holding only the matching bucket rows.
    pub table: T,
    /// Logical column whose positive literal constraints are already satisfied.
    pub column: ColumnNumber,
}

/// Outcome of scanning a native syntax tree kind/field bucket.
pub(crate) enum BucketMaterialize<T> {
    /// At least one matching tree position was materialized into a bucketed table.
    Matched(BucketedTable<T>),
    /// Bucket scan succeeded with zero matching positions (no table allocated).
    Empty,
    /// Predicate or budget was ineligible for bucket scanning; fall back to standard input.
    Declined,
}

/// Validate that a native [`Projection`] matches the physical width of its [`TreeForm`].
pub(crate) fn validate_projection(projection: Projection<'_>) -> Result<Count, OperatorFault> {
    let width = projection.shape.as_ref().len();
    let physical_width = match projection.form {
        TreeForm::Elements | TreeForm::Edges => 5_u32,
        TreeForm::Places => 9_u32,
        TreeForm::TokenLinks => return Err(OperatorFault::WrongOperation),
    };
    let valid = if projection.columns.is_empty() {
        u32::try_from(width).is_ok_and(|requested| requested <= physical_width)
    } else {
        projection.columns.len() == width
            && projection
                .columns
                .iter()
                .all(|ordinal| u32::from(*ordinal) < physical_width)
    };
    if !valid {
        return Err(OperatorFault::ShapeMismatch);
    }
    Ok(width.into())
}

/// Materialize only the matching kind or field buckets of a native tree relation when `condition`
/// constrains `syntax-tree.kind` or `syntax-child.field` to a finite set of literal spellings.
pub(crate) fn materialize_bucket<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputsServicePort<S>,
    resources: &mut impl FileResourcesServicePort,
    scan: BucketScan<'_>,
) -> Result<BucketMaterialize<S::Table>, OperatorFault>
where
    S: Tables,
{
    let BucketScan {
        projection,
        extent,
        file,
        source_ordinal,
        condition,
        max_bucket_rows,
    } = scan;
    if select_execution::has_fallible(condition) == Fallibility::Fallible {
        return Ok(BucketMaterialize::Declined);
    }
    let target_physical: ColumnNumber = match projection.form {
        TreeForm::Elements => 1_u32.into(),
        TreeForm::Edges => 3_u32.into(),
        TreeForm::Places | TreeForm::TokenLinks => return Ok(BucketMaterialize::Declined),
    };
    let width = projection.shape.as_ref().len();
    let logical_column = if projection.columns.is_empty() {
        let idx = usize::try_from(u32::from(target_physical)).unwrap_or(usize::MAX);
        (idx < width).then_some(target_physical)
    } else if let Some(pos) = projection
        .columns
        .iter()
        .position(|&col| col == target_physical)
        && let Ok(col) = u32::try_from(pos)
    {
        Some(ColumnNumber::from(col))
    } else {
        None
    };
    let Some(logical_column) = logical_column else {
        return Ok(BucketMaterialize::Declined);
    };
    let mut conjuncts = Vec::new();
    select_execution::flatten_conjuncts(condition, &mut conjuncts);
    let Some(required) =
        select_execution::required_column_words(&conjuncts, source_ordinal, logical_column)
    else {
        return Ok(BucketMaterialize::Declined);
    };
    let Some(slices) = bucket_slices(inputs, resources, projection.form, extent, &required)? else {
        return Ok(BucketMaterialize::Declined);
    };
    if let Some(budget) = max_bucket_rows {
        let total: usize = slices.iter().map(|slice| slice.len()).sum();
        if total >= usize::from(budget) {
            return Ok(BucketMaterialize::Declined);
        }
    }
    let table = match slices.as_slice() {
        [] => {
            let _width = validate_projection(projection)?;
            return Ok(BucketMaterialize::Empty);
        }
        [only] => project(
            buffers,
            inputs,
            resources,
            projection,
            file,
            only.iter().copied().map(Ok),
        )?,
        many => {
            let total: usize = many.iter().map(|slice| slice.len()).sum();
            let mut merged = Vec::with_capacity(total);
            for slice in many {
                merged.extend_from_slice(slice);
            }
            merged.sort_unstable();
            merged.dedup();
            project(
                buffers,
                inputs,
                resources,
                projection,
                file,
                merged.into_iter().map(Ok),
            )?
        }
    };
    Ok(BucketMaterialize::Matched(BucketedTable {
        table,
        column: logical_column,
    }))
}

/// Read and measure the worker’s native relation projections.
pub(super) struct NativeTablesService<'a, I> {
    /// Observer shared with the execution that opened this service.
    instruments: &'a I,
}
impl<'a, I: Instruments> NativeTablesService<'a, I> {
    /// Report projection results to the current execution.
    pub(super) fn new(instruments: &'a I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> NativeTablesServicePort for NativeTablesService<'_, I> {
    fn materialize<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
        projection: Projection<'_>,
        extent: NativeExtent,
        file: CellWord,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables,
    {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::materialize)).into(),
            || {
                let tree = inputs.tree();
                let limit = match extent {
                    NativeExtent::Own => {
                        usize::try_from(u32::from(FileSummary::from(tree).own_end))
                            .map_err(|_cause| OperatorFault::ShapeMismatch)?
                    }
                    NativeExtent::Whole => usize::from(FileSummary::from(tree).elements),
                    NativeExtent::Filled => return Err(OperatorFault::WrongOperation),
                };
                project(
                    buffers,
                    inputs,
                    resources,
                    projection,
                    file,
                    (0..limit).map(|id| {
                        u32::try_from(id)
                            .map(Position::from)
                            .map_err(|_overflow| OperatorFault::ShapeMismatch)
                    }),
                )
            },
        )
    }
}

/// Write projected rows in the position order selected by the full reader or by an index.
pub(crate) fn project<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputsServicePort<S>,
    resources: &mut impl FileResourcesServicePort,
    projection: Projection<'_>,
    file: CellWord,
    positions: impl ExactSizeIterator<Item = Result<Position, OperatorFault>>,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let Projection {
        writer,
        shape,
        form,
        columns,
    } = projection;
    let width = usize::from(validate_projection(projection)?);
    let tree = inputs.tree();
    let mut out = buffers.store.temporary_writer(
        &mut buffers.scratch,
        writer,
        shape,
        positions.len().into(),
    )?;
    let mut fields = std::iter::repeat_with(|| TableFillServicePort::take(&mut out))
        .take(width)
        .collect::<Vec<_>>();
    let written = positions.into_iter().try_for_each(|number| {
        let at = number?;
        if form == TreeForm::Edges && (u32::from(at) == 0 || Element::from((tree, at)).parent == at)
        {
            return Ok(());
        }
        // Implied nodes and decoded properties belong to the tree but have no location.
        // Exclude them even when the projection never reads a coordinate.
        if form == TreeForm::Places && Element::from((tree, at)).span == ByteSpan::NO_SPAN {
            return Ok(());
        }
        if fields.is_empty() {
            out.row(&[]);
        }
        for (ordinal, field) in fields.iter_mut().enumerate() {
            let physical = match columns.get(ordinal) {
                Some(column) => *column,
                None => u32::try_from(ordinal)
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)?
                    .into(),
            };
            let word = native_word(
                &mut buffers.scratch,
                inputs,
                resources,
                form,
                at,
                physical,
                file,
            )?;
            field.push(word);
        }
        Ok(())
    });
    for mut field in fields {
        if written.is_err() {
            field.clear();
        }
        TableFillServicePort::column(&mut out, field);
    }
    let table = out.finish();
    if let Err(fault) = written {
        buffers.store.release(table);
        return Err(fault);
    }
    buffers.scratch.temporaries.push(table.clone());
    Ok(table)
}

/// Decode one requested physical column at a validated tree position. Reading token text can intern
/// a spelling, so callers retain the original position and requested-column order.
fn native_word<S>(
    buffers: &mut WorkerStorage<S::Table, S::Prepared>,
    inputs: &impl PlanInputsServicePort<S>,
    resources: &mut impl FileResourcesServicePort,
    form: TreeForm,
    at: Position,
    physical: ColumnNumber,
    file: CellWord,
) -> Result<CellWord, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let span = || Element::from((tree, at)).span;
    let physical = u32::from(physical);
    Ok(match (form, physical) {
        (TreeForm::Elements | TreeForm::Places, 0) | (TreeForm::Edges, 1) => {
            u64::from(u32::from(at)).into()
        }
        (TreeForm::Elements, 1) => {
            let Some(&word) = inputs
                .kind_words()
                .get(usize::from(u16::from(Element::from((tree, at)).kind)))
            else {
                return Err(OperatorFault::Unbound);
            };
            word
        }
        (TreeForm::Elements, 2) => {
            let kind = usize::from(u16::from(Element::from((tree, at)).kind));
            if inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries) {
                match inputs.tree_reader().decoded_of(tree, at) {
                    TokenText::Decoded(text) => {
                        symbol(resources, <&str>::from(text).as_bytes().into())
                    }
                    TokenText::AsWritten => {
                        let range = span();
                        let Some(bytes) = <&[u8]>::from(resources.source()).get(
                            usize::try_from(u32::from(range.start))
                                .map_err(|_overflow| OperatorFault::InvalidSpan)?
                                ..usize::try_from(u32::from(range.end))
                                    .map_err(|_overflow| OperatorFault::InvalidSpan)?,
                        ) else {
                            return Err(OperatorFault::InvalidSpan);
                        };
                        buffers.spelling.0.clear();
                        buffers.spelling.0.extend_from_slice(bytes);
                        symbol(resources, buffers.spelling.0.as_slice().into())
                    }
                }
            } else {
                symbol(resources, [].as_slice().into())
            }
        }
        (TreeForm::Elements, 3) | (TreeForm::Edges, 4) | (TreeForm::Places, 1) => file,
        (TreeForm::Elements, 4) | (TreeForm::Places, 2) => {
            let range = span();
            ((u64::from(u32::from(range.start)) << u32::BITS) | u64::from(u32::from(range.end)))
                .into()
        }
        (TreeForm::Edges, 0) => u64::from(u32::from(Element::from((tree, at)).parent)).into(),
        (TreeForm::Edges, 2) => u64::from(u32::from(Element::from((tree, at)).ordinal)).into(),
        (TreeForm::Edges, 3) => {
            let fields = match inputs.field_words() {
                FieldWords::Fixed(words) | FieldWords::File(words) => words,
            };
            fields
                .get(usize::from(u16::from(Element::from((tree, at)).field)))
                .copied()
                .unwrap_or_else(|| symbol(resources, [].as_slice().into()))
        }
        (TreeForm::Places, 3 | 4 | 7 | 8) => {
            let range = span();
            let offset = if matches!(physical, 3 | 7) {
                range.start
            } else {
                range.end
            };
            let place = location(&mut buffers.lines, resources.source(), offset)?;
            u64::try_from(usize::from(if physical < 7 {
                place.line
            } else {
                place.column
            }))
            .map_err(|_cause| OperatorFault::InvalidSpan)?
            .into()
        }
        (TreeForm::Places, 5 | 6) => {
            let range = span();
            u64::from(u32::from(if physical == 5 {
                range.start
            } else {
                range.end
            }))
            .into()
        }
        _ => return Err(OperatorFault::ShapeMismatch),
    })
}
