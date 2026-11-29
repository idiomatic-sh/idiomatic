"""Generate moves.tsv and tests.tsv for domain/{table,tree,symbols,relations} (bead ryo-fmx3.1.13.23.4.111)."""
import subprocess, sys, os
sys.path.insert(0, os.path.dirname(__file__))
from items import items, REPO

OUT = '/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/domain'
DRAFT = 'DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet'
T, M, B133 = '2a207464c', 'f4ae3bd802', 'f0219b3b3'
SPIKE = 'd98af47df8'   # claude/spike-table-port, variant C contract
SPIKE_CNT = '98fd2fdee9'  # claude/spike-table-port, crossing counters
PARKED = 'b4210de05c'
TB = 'crates/ryo/crates/domain/idiomatic-sh-ryo-table'
TR = 'crates/ryo/crates/domain/idiomatic-sh-ryo-tree'
SY = 'crates/ryo/crates/domain/idiomatic-sh-ryo-symbols'
RE = 'crates/ryo/crates/domain/idiomatic-sh-ryo-relations'
RS = 'crates/ryo/crates/relations/src/domain'
LG = 'crates/ryo/crates/language/src/domain'
XS = 'crates/ryo/crates/executor/src'
VS = 'crates/ryo/crates/values/src/domain'

def git(*a):
    return subprocess.run(['git', '-C', REPO, *a], capture_output=True, text=True, check=True).stdout

_cache = {}
def its(rev, path):
    k = (rev, path)
    if k not in _cache:
        _cache[k] = items(rev, path)
    return _cache[k]

def rng(rev, path, first, last=None):
    """line range from the item whose head contains `first` to the item whose head contains `last`."""
    lst = its(rev, path)
    def find(word):
        for s, e, h in lst:
            if word in h:
                return s, e
        raise SystemExit(f'not found: {word} in {rev}:{path}')
    s, e = find(first)
    if last:
        _, e = find(last)
    return f'{s}-{e}'

def nlines(rev, path):
    return len(git('show', f'{rev}:{path}').rstrip('\n').split('\n'))

MOVES_HEAD = ['source_rev', 'source_path', 'source_lines', 'destination_path', 'change', 'note']
TESTS_HEAD = ['source_rev', 'source_path', 'test_name', 'destination_path', 'fate', 'what_it_proves']

def write(crate, name, head, rows):
    path = f'{OUT}/{crate}/{name}'
    with open(path, 'w') as f:
        f.write(DRAFT + '\n')
        f.write('\t'.join(head) + '\n')
        for r in rows:
            assert len(r) == len(head), r
            f.write('\t'.join(str(x) for x in r) + '\n')
    return len(rows)

def new(dest, note):
    return ['-', '-', '', dest, 'rewritten', 'new (no source): ' + note]

# ------------------------------------------------------------------ table
def table():
    m = []
    tp = f'{XS}/finish/table_port.rs'
    rt = f'{RS}/relations/types.rs'
    m += [
        [SPIKE, tp, rng(SPIKE, tp, 'pub trait TablePort', 'pub trait TableWrite'), f'{TB}/src/tables/interface.rs', 'from-branch:claude/spike-table-port',
         'variant C traits, rewritten to api.txt: TablePort -> Tables; TableRead::Column -> Cursor; column_into removed (NOCOPY); Writer gains + TableFill; Packed, pack, lend added (SYS S3); TableFill { take, column(Vec<CellWord>) } added (SYS S1); no default bodies'],
        [SPIKE, tp, rng(SPIKE, tp, 'pub struct RowNumber'), f'{TB}/src/tables/types.rs', 'from-branch:claude/spike-table-port', 'RowNumber(pub u32), as variant C (main RowIndex renamed and narrowed, spike F2)'],
        [SPIKE, tp, rng(SPIKE, tp, 'pub struct ColumnName'), f'{TB}/src/tables/types.rs', 'from-branch:claude/spike-table-port', 'ColumnName(pub Box<str>)'],
        [SPIKE, tp, rng(SPIKE, tp, 'pub struct Shape'), f'{TB}/src/tables/shape/value.rs', 'from-branch:claude/spike-table-port',
         'Shape becomes a value: field private, Vec<ShapeColumn> (was Vec<(ColumnName, CellKind)>), From<Vec<ShapeColumn>>, columns()'],
        [T, f'{XS}/finish.rs', '273-278', f'{TB}/src/tables/shape/value.rs', 'rewritten', 'Table::col(&self, name) -> Result<usize, Refusal> becomes the private Shape::column_number(&self, NameText) -> Result<ColumnNumber, TableError> (ADV; SURFACE private)'],
        [T, f'{VS}/rows/types.rs', rng(T, f'{VS}/rows/types.rs', 'RowCount'), f'{TB}/src/tables/types.rs', 'path-only', 'RowCount(pub usize)'],
        [T, f'{VS}/rows/errors.rs', '', f'{TB}/src/tables/errors.rs', 'signature', 'RowsError -> TableError; the one variant NoSuchColumn { index: u32 } -> NoSuchColumn { name: ColumnName }; private (SURFACE)'],
        [T, f'{VS}/plan_parts/types.rs', rng(T, f'{VS}/plan_parts/types.rs', 'pub struct ColumnIndex'), f'{TB}/src/tables/types.rs', 'signature', 'ColumnIndex(pub u32) renamed ColumnNumber; its From<ColumnIndex> for usize (56-64) is not on api.txt and is not carried'],
        [T, rt, rng(T, rt, 'pub struct Offset'), f'{TB}/src/tables/types.rs', 'path-only', 'Offset(pub u32)'],
        [T, rt, rng(T, rt, 'pub struct Position'), f'{TB}/src/tables/types.rs', 'path-only', 'Position(pub u32); its From<Position> for usize (31-39) is not on api.txt and is not carried'],
        [T, rt, rng(T, rt, 'pub struct Half'), f'{TB}/src/tables/types.rs', 'path-only', 'Half(pub u32), relations decision 5'],
        [T, rt, rng(T, rt, 'pub struct Count'), f'{TB}/src/tables/types.rs', 'path-only', 'Count(pub usize)'],
        [T, rt, rng(T, rt, 'pub struct Span'), f'{TB}/src/tables/types.rs', 'signature', 'Span { start, end } renamed ByteSpan'],
        [T, rt, rng(T, rt, 'pub enum CellKind'), f'{TB}/src/tables/types.rs', 'path-only', 'CellKind, six variants'],
        [T, f'{RS}/terms/types.rs', rng(T, f'{RS}/terms/types.rs', 'pub struct NameText'), f'{TB}/src/tables/types.rs', 'path-only', 'NameText<a>(pub &a str) (review B2)'],
        [T, f'{LG}/facts/types.rs', rng(T, f'{LG}/facts/types.rs', 'pub struct CellWord'), f'{TB}/src/tables/types.rs', 'path-only', 'CellWord(pub u64)'],
        new(f'{TB}/src/tables/types.rs', 'ShapeColumn { pub name: ColumnName, pub kind: CellKind } (TM no-bare-tuples)'),
        new(f'{TB}/src/store_factory/interface.rs', 'StoreFactory: Sync { type Store: Tables; fn worker(&self, WorkerShare) -> Self::Store } (DI 28 Nov); the share it divides is the tip\'s PoolBudget::for_workers (finish.rs:170-184), which stays the store\'s'),
        new(f'{TB}/src/store_factory/types.rs', 'WorkerShare(pub Count)'),
        new(f'{TB}/src/lib.rs', 'mod lines (tables, store_factory) and the flat pub use of every api.txt root name; doc from README.md'),
        new(f'{TB}/src/tables.rs', 'pub mod interface; pub mod types; mod errors (private: TableError); pub mod shape; #[cfg(feature = "fixtures")] pub mod fixtures;'),
        new(f'{TB}/src/tables/shape.rs', 'pub mod value; #[cfg(test)] mod value_test;'),
        new(f'{TB}/src/store_factory.rs', 'pub mod interface; pub mod types;'),
        new(f'{TB}/src/tables/fixtures.rs', 'pub mod contract; pub mod allocations; pub mod crossings; pub mod store; and the reference store over one Vec<CellWord> per column (sheet 5t)'),
        [M, f'{VS}/rows/service_test.rs', '', f'{TB}/src/tables/shape/value_test.rs', 'restored-main', 'deleted between main and the tip; a_column_past_the_row_is_refused restated as a Shape::column_number refusal (sheet 6d)'],
        [M, f'{VS}/rows/service_test.rs', '16-22', f'{TB}/src/tables/fixtures/contract.rs', 'restored-main', 'the_cell_at_a_column_is_the_value_there restated against TableRead::cell'],
        [T, f'{XS}/finish/fact_view.rs', '176-214', f'{TB}/src/tables/fixtures/contract.rs', 'rewritten', 'file_columns_match_owned_cells_in_the_executor_namespace restated: lent and owned readers answer the same cell and cursor at; reserved_cells_are_not_file_dictionary_offsets stays with the store'],
        [M, 'crates/ryo/crates/operators/tests/allocation.rs', '', f'{TB}/tests/allocations.rs', 'restored-main', 'operators deleted at the tip; restated as the binary that declares CountingAllocator and runs the contract cases over CountingStore (sheet 6d, 6e)'],
        [M, 'crates/ryo/crates/operators/src/domain/distinct_rows/service_test.rs', '', f'{TB}/src/tables/fixtures/contract.rs', 'restored-main', 'its two rows restated against Tables::distinct (first of equal rows kept, in order; the same table back when none repeats)'],
        new(f'{TB}/src/tables/fixtures/contract.rs', 'the cases every store runs: cell, column/at, kind, matching, row, column, gather, append, finish, distinct, release, pack, lend, and the six NOCOPY cases of sheet 6e'),
        [SPIKE_CNT, f'{XS}/finish/table_store.rs', '13-32', f'{TB}/src/tables/fixtures/crossings.rs', 'from-branch:claude/spike-table-port', 'the CROSSED counters, renamed per sheet 6e (Crossings: set-level, per cell, per column, gathered_cells); copied_cells and the column_into counters dropped'],
        new(f'{TB}/src/tables/fixtures/allocations.rs', 'CountingAllocator (GlobalAlloc over System, one atomic) and AllocationCount::during (sheet 6e)'),
        new(f'{TB}/src/tables/fixtures/store.rs', 'CountingStore: implements Tables and StoreFactory, counts into Crossings, sizes columns at write/take (sheet 6e)'),
        new(f'{TB}/Cargo.toml', 'package idiomatic-sh-ryo-table, library ryo_table; no Ryo dependency; feature fixtures = [] (test-only)'),
        new(f'{TB}/README.md', 'the sheet\'s Owns sentence'),
        [T, 'crates/ryo/crates/values/LICENSE', '', f'{TB}/LICENSE', 'path-only', 'the crate licence, as every crate'],
        # left behind
        [T, f'{VS}/rows/types.rs', rng(T, f'{VS}/rows/types.rs', 'RowIndex'), '-', 'left-behind', 'RowIndex(pub usize): RowNumber(pub u32) comes from variant C'],
        [T, f'{VS}/rows/types.rs', rng(T, f'{VS}/rows/types.rs', 'pub struct Table'), '-', 'left-behind', 'Table { kinds, cells, count }: replaced by Tables::Table, opaque; kinds/cells are layout'],
        [T, f'{VS}/rows/service.rs', rng(T, f'{VS}/rows/service.rs', 'column_in'), '-', 'left-behind', 'column_in: a generic slice helper, not a table call (api.txt NO LONGER PUBLIC)'],
        [T, f'{VS}/rows/service.rs', rng(T, f'{VS}/rows/service.rs', 'push_row'), '-', 'left-behind', 'push_row: TableWrite::row, implemented by outbound/store'],
        [T, f'{VS}/rows.rs', '', '-', 'left-behind', 'module file of values::rows, which leaves values whole'],
        [T, f'{XS}/finish.rs', '100-292', '-', 'left-behind', 'Ty, ty_of, V, Ty2, NULL, NULL_V, Names, Tys, Table, the pools, PoolBudget, CLASSES, take_col, Drop for Table, impl Table: the layout and its pool, outbound/store\'s work order'],
        [T, f'{XS}/finish.rs', rng(T, f'{XS}/finish.rs', 'pub fn distinct'), '-', 'left-behind', 'finish::distinct: Tables::distinct, implemented by outbound/store'],
        [T, f'{XS}/finish/fact_view.rs', '1-175', '-', 'left-behind', 'the lent/owned column cursor and its one-pass translation (gain 39): the store\'s, behind TableRead::column'],
        [T, f'{XS}/finish/recycle.rs', rng(T, f'{XS}/finish/recycle.rs', 'pub fn rc'), '-', 'left-behind', 'recycle::rc, the pooled table handle (row 37): the store\'s, behind Table: Clone'],
    ]
    t = []
    c = f'{TB}/src/tables/fixtures/contract.rs'
    t += [
        [M, f'{VS}/rows/service_test.rs', 'the_cell_at_a_column_is_the_value_there', c, 'restated', 'TableRead::cell answers the word at a row and column (no Result)'],
        [M, f'{VS}/rows/service_test.rs', 'a_column_past_the_row_is_refused', f'{TB}/src/tables/shape/value_test.rs', 'restated', 'Shape::column_number refuses a name the shape lacks with TableError::NoSuchColumn { name }'],
        [T, f'{XS}/finish/fact_view.rs', 'file_columns_match_owned_cells_in_the_executor_namespace', c, 'restated', 'a lent reader and an owned reader answer the same cell and the same cursor at for every row'],
        [M, 'crates/ryo/crates/operators/tests/allocation.rs', 'allocation::operators::allocations_do_not_grow_with_rows_or_the_graph', f'{TB}/tests/allocations.rs', 'restated', 'write + release allocate per set, not per row (gain 37), alone in its process'],
        [M, 'crates/ryo/crates/operators/src/domain/distinct_rows/service_test.rs', 'a_repeated_row_is_kept_once_the_first_in_place', c, 'restated', 'Tables::distinct keeps the first of equal rows, in order (one, two and wider columns)'],
        [M, 'crates/ryo/crates/operators/src/domain/distinct_rows/service_test.rs', 'rows_without_repeats_are_kept_as_they_are', c, 'restated', 'Tables::distinct gives the same table back when no row repeats'],
        ['-', '-', 'a_reader_and_a_cursor_are_copy', c, 'new', 'S::Reader and its Cursor are Copy (const assertion); a compile_fail doctest: a reader holding a Vec fails E0204'],
        ['-', '-', 'reading_n_cells_allocates_nothing', c, 'new', 'read, column, at and cell over N = 1,000 and 100,000 rows make 0 allocations (NOCOPY)'],
        ['-', '-', 'a_cloned_table_shares_its_cells', c, 'new', 'Table clone makes 0 allocations at N = 100,000; release of either leaves the other readable'],
        ['-', '-', 'a_fill_reuses_its_spare', c, 'new', 'a second fill of the same shape (take, push N, column) makes 0 allocations (rows 24, 25, 37)'],
        ['-', '-', 'set_calls_allocate_per_set_not_per_cell', c, 'new', 'write + gather + finish + distinct + release allocate the same at N = 1,000 as at 100,000'],
        ['-', '-', 'crossings_count_each_call_once', c, 'new', 'CountingStore counts a scripted sequence exactly, split fact and owned (the counter execute and project rely on)'],
        ['-', '-', 'contract_cases_on_the_fixture_store', f'{TB}/tests/allocations.rs', 'new', 'the binary that declares CountingAllocator and runs every contract case over CountingStore'],
        ['-', '-', 'gather_appends_rows_by_cursor', c, 'new', 'gather adds rows.len() rows of the named columns, reading from by one cursor per column (sheet 6d MISSING)'],
        ['-', '-', 'append_adds_every_row_of_a_reader', c, 'new', 'append adds from.rows() rows, read by cursor, never by cell (sheet 6d MISSING)'],
        ['-', '-', 'matching_lists_the_rows_of_one_key', c, 'new', 'matching writes the rows whose column holds the key into the caller\'s Vec<RowNumber>, in row order (sheet 6d MISSING)'],
        ['-', '-', 'a_packed_table_reads_as_its_table', c, 'new', 'pack then lend answers the same cells; Packed is Send + Sync + static (SYS S3)'],
        ['-', '-', 'the_layout_cannot_be_reached', f'{TB}/src/tables/interface.rs', 'new', 'compile_fail doctest: no column vector of a store table is nameable through the contract (sheet 6d MISSING)'],
        ['-', '-', 'store contract: every case of fixtures/contract.rs over ryo_store::Stores', 'crates/ryo/crates/outbound/idiomatic-sh-ryo-store/tests/', 'new', 'the port\'s adapter passes the same cases (store sheet 6); run by the store\'s builder, listed here as the contract a port\'s adapter must pass'],
    ]
    return m, t

# ------------------------------------------------------------------ tree
def tree():
    m = []
    nt = f'{LG}/node_table/types.rs'
    ns = f'{LG}/node_table/service.rs'
    rt = f'{RS}/relations/types.rs'
    rc = f'{RS}/relations/constants.rs'
    fv = f'{TR}/src/tree_read/file_tree/value.rs'
    wv = f'{TR}/src/tree_write/file_tree_writer/value.rs'
    rty = f'{TR}/src/tree_read/types.rs'
    rco = f'{TR}/src/tree_read/constants.rs'
    rsv = f'{TR}/src/tree_read/service.rs'
    wsv = f'{TR}/src/tree_write/service.rs'
    kp = f'{TR}/src/tree_read/kinds_present/value.rs'
    m += [
        [T, nt, '1-11', rty, 'rewritten', 'imports: table words from ryo_table, tree words local'],
        [T, nt, rng(T, nt, 'pub struct NodeTable('), fv, 'signature', 'NodeTable renamed FileTree; its compile_fail,E0603 doctest kept'],
        [T, nt, rng(T, nt, 'struct NodeTableEngine'), fv, 'path-only', 'private layout of FileTree'],
        [T, nt, rng(T, nt, 'pub struct KindSet'), rty, 'path-only', 'KindSet(pub [u64; 4])'],
        [T, nt, rng(T, nt, 'struct ChildRange', 'struct EmbeddedSegment'), fv, 'path-only', 'private layout of FileTree'],
        [T, nt, rng(T, nt, 'pub enum Implied'), rty, 'path-only', 'Implied'],
        [T, nt, rng(T, nt, 'pub struct FieldCode'), rty, 'path-only', 'FieldCode(pub u16) (main FieldId renamed; relations FieldId is left behind)'],
        [T, nt, rng(T, nt, 'pub struct KindsPresent', 'pub struct PresenceWord'), kp, 'signature', 'KindsPresent a value, field private; PresenceWord private (api.txt NO LONGER PUBLIC)'],
        [T, nt, rng(T, nt, 'pub struct EmbeddedRoot', 'pub struct EmbeddedText'), rty, 'path-only', 'EmbeddedRoot, EmbeddedText (fields as api.txt)'],
        [T, nt, rng(T, nt, 'pub struct NodeTableBuilder'), wv, 'signature', 'NodeTableBuilder renamed FileTreeWriter'],
        [T, nt, rng(T, nt, 'struct BuilderState', 'struct LogicalText'), wv, 'path-only', 'private state of FileTreeWriter (BuilderState, PendingToken, BuilderSegment, Finish, ChildPlace, LogicalText)'],
        [T, nt, rng(T, nt, 'pub struct EmbeddedSpan'), rty, 'path-only', 'EmbeddedSpan'],
        [T, nt, rng(T, nt, 'pub struct ByteSpan'), '-', 'left-behind', 'a second ByteSpan: the same concept as ryo_table::ByteSpan, which every caller names'],
        [T, nt, rng(T, nt, 'pub struct ElementSets'), '-', 'left-behind', 'ElementSets has no line on any drafted listing and no caller in the nine languages (only the SDK re-export): not built; recorded for the sheet'],
        [T, f'{LG}/node_table/constants.rs', '', rco, 'path-only', 'PRESENCE_BITS, PENDING, pub(crate)'],
        [T, ns, '1-22', rsv, 'rewritten', 'imports'],
        [T, ns, rng(T, ns, 'fn id_after'), wsv, 'path-only', 'private helper of the writer'],
        [T, ns, rng(T, ns, 'pub fn builder'), fv, 'signature', 'builder(table, kinds) -> FileTree::writer(&mut self, Count) -> FileTreeWriter'],
        [T, ns, rng(T, ns, 'pub fn structured'), fv, 'signature', 'structured -> FileTree::structured_writer(&mut self, Count, &[KindSet])'],
        [T, ns, rng(T, ns, 'fn in_set', 'fn placed'), wsv, 'path-only', 'private helpers of the writer: in_set, structure_of, mapped, numbered, listed, presence, placed'],
        [T, ns, rng(T, ns, 'pub fn enter_node', 'pub fn embed'), wsv, 'signature', 'impl TreeWrite for FileTreeWriter: enter_node, enter_implied_node, enter_unlocated_node, leave_node, token, decoded_token, node_property, node_property_fmt, diagnose, diagnose_with_metadata, set_syntax_acceptance, embed; builder: &mut NodeTableBuilder becomes &mut self; private helpers leave_open, close_segment, pend, logical_text kept beside'],
        [T, ns, rng(T, ns, 'pub fn finished'), wv, 'signature', 'finished(builder) -> FileTreeWriter::finished(&mut self) -> &FileTree'],
        [T, ns, rng(T, ns, 'pub fn classify_written_fields'), wv, 'signature', 'FileTreeWriter::classify_written_fields, private (SURFACE)'],
        [T, ns, rng(T, ns, 'pub fn kind_of', 'pub fn field_of'), rsv, 'signature', 'impl TreeRead for FileTree: kind_of, parent_of, span_of, field_of; table: &NodeTable becomes &self'],
        [T, ns, rng(T, ns, 'pub fn ordinal_of'), fv, 'signature', 'FileTree::ordinal_of, private (SURFACE)'],
        [T, ns, rng(T, ns, 'pub fn subtree_end_of', 'pub fn ids_of_field'), rsv, 'signature', 'TreeRead: subtree_end_of, children_of, ids_of_kind, ids_of_field'],
        [T, ns, rng(T, ns, 'pub fn kind_codes'), fv, 'signature', 'FileTree::kind_codes -> &[KindBits] (was &[u16]), private (SURFACE)'],
        [T, ns, rng(T, ns, 'pub fn field_codes', 'pub fn parent_ids'), fv, 'signature', 'field_codes, parent_ids: private'],
        [T, ns, rng(T, ns, 'pub fn starts', 'pub fn ends'), rsv, 'rewritten', 'raw columns private; TreeRead::starting_at/ending_at(Offset) -> &[Position] answer from the probes built once per file version'],
        [T, f'{XS}/finish.rs', '1059-1068', fv, 'rewritten', 'the executor\'s by_start/by_end probes (FileVersion) built inside FileTree, once per file version (row 22); the line probe stays with execute'],
        [T, ns, rng(T, ns, 'pub fn kinds_present', 'pub fn element_count'), rsv, 'signature', 'TreeRead: kinds_present, node_count, element_count'],
        [T, ns, rng(T, ns, 'fn text_of'), rsv, 'path-only', 'private helper'],
        [T, ns, rng(T, ns, 'pub fn decoded_of', 'pub fn property_of'), rsv, 'signature', 'decoded_of -> TokenText { Decoded, AsWritten }; property_of -> PropertyText { Recorded, Unrecorded } (no Option)'],
        [T, ns, rng(T, ns, 'pub fn implied_of', 'pub fn own_end'), rsv, 'signature', 'TreeRead: implied_of, acceptance_of, syntax_error_count, own_end'],
        [T, ns, rng(T, ns, 'pub fn is_token'), rsv, 'signature', 'is_token -> bool becomes form_of -> ElementForm { Node, Token }'],
        [T, ns, rng(T, ns, 'pub fn embedded_segments'), rsv, 'signature', 'TreeRead::embedded_segments'],
        [T, ns, rng(T, ns, 'pub fn classify_fields'), wv, 'path-only', 'private (no caller outside the module)'],
        [T, f'{LG}/facts/service.rs', rng(T, f'{LG}/facts/service.rs', 'pub fn syntax_error_rows'), rsv, 'rewritten', 'TreeRead::diagnostics reads the tree\'s diagnostics column as syntax_error_rows does today; syntax_error_rows itself stays in outbound/language'],
        [T, f'{LG}/node_table/service_test.rs', '', f'{TR}/src/tree_read/service_test.rs', 'signature', 'the case table over FileTree/FileTreeWriter; names change, rows unchanged'],
        [T, f'{XS}/finish/file_version.rs', '126-149', f'{TR}/src/tree_read/service_test.rs', 'rewritten', 'parent_probe_includes_each_attached_root_and_concrete_child, restated over FileTree with starting_at/ending_at'],
        [M, 'crates/ryo/crates/language/tests/allocation.rs', '', f'{TR}/src/tree_read/file_tree/value_test.rs', 'restored-main', 'restated: a second file written into the same FileTree allocates nothing beyond the parser\'s own'],
        [T, f'{LG}/diagnostics/types.rs', rng(T, f'{LG}/diagnostics/types.rs', 'struct Diagnostics'), fv, 'path-only', 'private layout of FileTree'],
        [T, f'{LG}/diagnostics/types.rs', rng(T, f'{LG}/diagnostics/types.rs', 'pub struct DiagnosticCode', 'pub struct DiagnosticMetadata'), rty, 'path-only', 'DiagnosticCode, DiagnosticPhase, TreeImpact, DiagnosticMetadata'],
        [T, f'{LG}/diagnostics/types.rs', rng(T, f'{LG}/diagnostics/types.rs', "pub struct Diagnostic<"), rty, 'signature', 'Diagnostic<a> { start, end, message: NameText<a>, metadata: DiagnosticMetadata } as api.txt (the tip has message: ByteSlice and code/phase/impact flat)'],
        [T, f'{LG}/elements/types.rs', rng(T, f'{LG}/elements/types.rs', 'pub enum SyntaxAcceptance'), rty, 'path-only', 'SyntaxAcceptance'],
        [T, f'{LG}/elements/types.rs', rng(T, f'{LG}/elements/types.rs', 'struct OpenNode'), wv, 'path-only', 'private state of the writer'],
        [T, f'{LG}/elements/types.rs', rng(T, f'{LG}/elements/types.rs', 'struct DecodedProperty'), fv, 'path-only', 'private layout of FileTree'],
        [T, rt, rng(T, rt, 'pub struct Extent'), rty, 'path-only', 'Extent'],
        [T, rt, rng(T, rt, 'pub struct KindBits', 'pub struct Flags'), rty, 'path-only', 'KindBits (#[repr(transparent)]), Flags'],
        [T, rt, rng(T, rt, 'pub struct FieldId'), '-', 'left-behind', 'FieldId: the same concept as FieldCode (node_table), which is kept'],
        [T, rt, rng(T, rt, 'pub struct PropertyId'), rty, 'path-only', 'PropertyId'],
        [T, rt, rng(T, rt, 'pub enum NodeColumn'), rty, 'path-only', 'NodeColumn (operators decision 5)'],
        [T, f'{RS}/elements/types.rs', '5-62', rty, 'path-only', 'ExpansionId, ElementOrigin (four variants), EmbeddedMapping, EmbeddedSource, Expanded'],
        [T, rc, rng(T, rc, 'pub const TOKEN'), rco, 'path-only', 'TOKEN'],
        [T, rc, rng(T, rc, 'pub const NO_FIELD'), rco, 'signature', 'NO_FIELD: FieldCode (was FieldId)'],
        [T, rc, rng(T, rc, 'pub const IMPLIED'), rco, 'path-only', 'IMPLIED'],
        [T, f'{RS}/relations/service.rs', rng(T, f'{RS}/relations/service.rs', 'pub const KIND_LIMIT'), rco, 'signature', 'KIND_LIMIT: Count (was usize)'],
        [T, f'{RS}/terms/types.rs', rng(T, f'{RS}/terms/types.rs', 'pub struct ChildOrdinal'), rty, 'path-only', 'ChildOrdinal'],
        new(rty, 'ElementForm { Node, Token }, TokenText<a> { Decoded(NameText<a>), AsWritten }, PropertyText<a> { Recorded(NameText<a>), Unrecorded }'),
        new(f'{TR}/src/tree_read/interface.rs', 'pub trait TreeRead, 22 reads, no default bodies'),
        new(f'{TR}/src/tree_write/interface.rs', 'pub trait TreeWrite, 12 writes, no default bodies'),
        new(f'{TR}/src/tree_write/fixtures.rs', 'a recording TreeWrite (fixtures feature)'),
        new(f'{TR}/src/tree_write/service_test.rs', 'form_of answers as is_token did'),
        new(f'{TR}/src/tree_read/kinds_present/value_test.rs', 'KindsPresent cases'),
        new(f'{TR}/src/tree_write/file_tree_writer/value_test.rs', 'FileTreeWriter: Send + Sync assertion, finished'),
        new(f'{TR}/src/lib.rs', 'mod tree_read; mod tree_write; the 35 flat pub use lines of api.txt'),
        new(f'{TR}/src/tree_read.rs', 'mod lines: interface, service, types, constants, file_tree, kinds_present; #[cfg(test)] mod service_test'),
        new(f'{TR}/src/tree_read/file_tree.rs', 'pub mod value; #[cfg(test)] mod value_test;'),
        new(f'{TR}/src/tree_read/kinds_present.rs', 'pub mod value; #[cfg(test)] mod value_test;'),
        new(f'{TR}/src/tree_write.rs', 'mod lines: interface, service, file_tree_writer; #[cfg(feature = "fixtures")] pub mod fixtures; #[cfg(test)] mod service_test'),
        new(f'{TR}/src/tree_write/file_tree_writer.rs', 'pub mod value; #[cfg(test)] mod value_test;'),
        new(f'{TR}/Cargo.toml', 'package idiomatic-sh-ryo-tree, library ryo_tree; depends on idiomatic-sh-ryo-table only; feature fixtures = []; dev: dhat'),
        new(f'{TR}/README.md', 'the sheet\'s Owns sentence'),
        [T, 'crates/ryo/crates/language/LICENSE', '', f'{TR}/LICENSE', 'path-only', 'the crate licence'],
        [T, f'{LG}/node_table.rs', '', '-', 'left-behind', 'module file of language::node_table, which leaves the language whole'],
    ]
    t = []
    st = f'{TR}/src/tree_read/service_test.rs'
    for line in git('show', f'{T}:{LG}/node_table/service_test.rs').split('\n'):
        if 'CaseName("' in line:
            n = line.split('CaseName("')[1].split('"')[0]
            t.append([T, f'{LG}/node_table/service_test.rs', n, st, 'carried', 'a case row of the tree over FileTree/FileTreeWriter'])
    t += [
        [T, f'{XS}/finish/file_version.rs', 'parent_probe_includes_each_attached_root_and_concrete_child', st, 'restated', 'the parent probe and starting_at/ending_at are indexes of the tree'],
        [M, 'crates/ryo/crates/language/tests/allocation.rs', 'allocation::language::reading_allocates_as_the_parser_library_does', f'{TR}/src/tree_read/file_tree/value_test.rs', 'restated', 'a second file written into the same FileTree allocates nothing beyond the parser\'s own (dhat, alone in its process)'],
        [T, nt, 'NodeTable compile_fail,E0603 doctest', fv, 'carried', 'the engine behind FileTree cannot be reached'],
        [T, ns, 'the doc examples of the 42 functions', f'{TR}/src/', 'restated', 'one example per method, renamed to the trait or value call'],
        ['-', '-', 'file_tree_and_writer_are_send_and_sync', fv, 'new', 'FileTree and FileTreeWriter are Send + Sync (const fn bound; sheet 6 MISSING)'],
        ['-', '-', 'form_of_answers_as_is_token_did', f'{TR}/src/tree_write/service_test.rs', 'restated', 'two nodes then one token of one kind answer Node, Node, Token'],
        ['-', '-', 'a_recorded_walk_replays_its_calls', f'{TR}/src/tree_write/service_test.rs', 'new', 'the recording TreeWrite fixture records each call in order (the fixture a walk\'s test uses)'],
    ]
    return m, t

# ------------------------------------------------------------------ symbols
def symbols():
    ft = f'{LG}/facts/types.rs'
    fs = f'{LG}/facts/service.rs'
    fz = f'{SY}/src/lookup/frozen_dictionary/value.rs'
    dv = f'{SY}/src/intern/dictionary/value.rs'
    ls = f'{SY}/src/lookup/service.rs'
    isv = f'{SY}/src/intern/service.rs'
    m = [
        [T, ft, rng(T, ft, 'pub struct BaseWords', 'struct BaseSet'), fz, 'signature', 'BaseWords(Arc<BaseSet>) renamed FrozenDictionary (Send + Sync, Clone shares, Default empty); BaseSet private'],
        [T, ft, rng(T, ft, 'pub struct FileWords', 'struct WordsEngine'), dv, 'signature', 'FileWords renamed Dictionary (a frozen base plus additions, Send); WordsEngine private'],
        [T, ft, rng(T, ft, 'struct WordSet', 'impl std::borrow::Borrow<str> for InternedText'), fz, 'path-only', 'WordSet, InternedText: private layout, pub(crate), read by both values'],
        [T, fs, rng(T, fs, 'fn added'), isv, 'path-only', 'private helper of intern'],
        [T, fs, rng(T, fs, 'pub fn base_words'), dv, 'rewritten', 'interning the fixed names then Dictionary::freeze; the fixed-name check (CheckedNames) stays in outbound/language'],
        [T, fs, rng(T, fs, 'pub fn file_words'), fz, 'signature', 'file_words(&BaseWords) -> FrozenDictionary::layer(&self) -> Dictionary'],
        [T, fs, rng(T, fs, 'pub fn clear_words'), dv, 'signature', 'clear_words -> Dictionary::clear(&mut self)'],
        [T, fs, rng(T, fs, 'pub fn base_count'), dv, 'rewritten', 'base_count -> Dictionary::base(&self) -> &FrozenDictionary (private), read as base().count()'],
        [T, fs, rng(T, fs, 'pub fn base_changed'), fz, 'signature', 'base_changed(words, &mut Option<BaseWords>) -> bool becomes FrozenDictionary::same(&self, &FrozenDictionary) -> BodyMatch (private); the caller keeps the previous base'],
        [T, fs, rng(T, fs, 'pub fn words_end'), ls, 'signature', 'words_end -> Lookup::count(&self) -> TextCount'],
        [T, fs, rng(T, fs, 'pub fn text('), ls, 'signature', 'text(words, CellWord) -> NameText becomes Lookup::text(&self, TextId) -> TextBytes; a foreign id panics (not the empty text)'],
        [T, fs, rng(T, fs, 'pub fn intern('), isv, 'signature', 'intern(words, NameText) -> CellWord becomes Intern::intern(&mut self, TextBytes) -> TextId'],
        [T, f'{XS}/finish.rs', '360-369', isv, 'rewritten', 'Run::sym: one hash, at most two probes (frozen, own)'],
        [T, f'{XS}/finish.rs', '379-381', ls, 'rewritten', 'Run::text: panics on an id the dictionary did not give'],
        [T, f'{XS}/reader.rs', '33-41', isv, 'rewritten', 'the hand pushes of the absent word and each unresolved name, outside the hash index, become Intern::reserve (text reads back, intern never finds it)'],
        [PARKED, 'crates/ryo/crates/engine/benches/vec/finish.rs', rng(PARKED, 'crates/ryo/crates/engine/benches/vec/finish.rs', 'struct Texts', 'impl std::ops::Index<usize> for Texts'), dv, f'from-branch:{PARKED}', 'Texts: one byte buffer plus offsets and a HashTable<u32>, the private layout of both values (parked many-workers work, 24 Nov, no branch)'],
        [PARKED, 'crates/ryo/crates/engine/benches/vec/finish.rs', '457-464', ls, f'from-branch:{PARKED}', 'word_hash and lookup_word -> Lookup::find(&self, TextBytes) -> TextLookup { Found(TextId), Missing } (no Option)'],
        new(f'{SY}/src/lookup/types.rs', 'TextId(pub u32), TextBytes<a>(pub &a [u8]) (main ByteSlice), TextCount(pub u32), TextLookup { Found(TextId), Missing }, BodyMatch { Shared, Separate } (private)'),
        new(f'{SY}/src/lookup/interface.rs', 'pub trait Lookup { count, find, text }, not sealed, no default bodies'),
        new(f'{SY}/src/intern/interface.rs', 'pub trait Intern: Lookup { intern, reserve }'),
        new(f'{SY}/src/lib.rs', 'mod lookup; mod intern; the flat pub use of api.txt\'s nine root names (BodyMatch not re-exported publicly)'),
        new(f'{SY}/src/lookup.rs', 'pub mod interface; pub mod service; pub mod types; pub mod frozen_dictionary; #[cfg(test)] mod service_test;'),
        new(f'{SY}/src/lookup/frozen_dictionary.rs', 'pub mod value; #[cfg(test)] mod value_test;'),
        new(f'{SY}/src/intern.rs', 'pub mod interface; pub mod service; pub mod dictionary; #[cfg(test)] mod service_test;'),
        new(f'{SY}/src/intern/dictionary.rs', 'pub mod value; #[cfg(test)] mod value_test;'),
        [T, f'{LG}/facts/service_test.rs', '', f'{SY}/src/intern/service_test.rs', 'rewritten', 'the six rows not about fixed words, restated against Dictionary/FrozenDictionary (see tests.tsv); the four fixed-word rows stay in outbound/language'],
        new(f'{SY}/src/lookup/service_test.rs', 'the Lookup cases, run against both values'),
        new(f'{SY}/src/lookup/frozen_dictionary/value_test.rs', 'same: Shared for clones, Separate for equal freezes; Send + Sync assertion'),
        new(f'{SY}/src/intern/dictionary/value_test.rs', 'clear voids own ids; freeze keeps reserved words reserved; Send assertion'),
        new(f'{SY}/Cargo.toml', 'package idiomatic-sh-ryo-symbols, library ryo_symbols; no Ryo dependency; outside: hashbrown, rustc-hash'),
        new(f'{SY}/README.md', 'the sheet\'s Owns sentence'),
        [T, 'crates/ryo/crates/language/LICENSE', '', f'{SY}/LICENSE', 'path-only', 'the crate licence'],
        # left behind (the concept's code on the tip that does not come here)
        [T, f'{XS}/finish.rs', rng(T, f'{XS}/finish.rs', 'pub struct Run'), '-', 'left-behind', 'Run\'s dictionary fields texts, ids become Dictionary\'s private layout; lower_symbols -> domain/operators; kind_sym, field_sym, link_sym, base_word_sym (gone, decision 3 made), public_word_ids, empty, absent_word, unresolved_words -> application/execute; paths -> the crate that numbers files; answer_words -> decision 5'],
        [T, f'{XS}/finish.rs', '357-359', '-', 'left-behind', 'Run::links: three intern calls by application/execute'],
        [T, f'{XS}/finish.rs', '370-378', '-', 'left-behind', 'Run::lower_symbol: the lower function\'s cache, domain/operators'],
        [T, f'{XS}/finish/population.rs', '12-35', '-', 'left-behind', 'SharedWords, share_words, install: replaced by FrozenDictionary::layer without the copy (decision 2)'],
        [T, f'{XS}/finish/answer.rs', '16-22', '-', 'left-behind', 'answer::Words: replaced by a FrozenDictionary of only the texts kept answers name (decision 5)'],
        [T, f'{XS}/finish/answer.rs', '268-291', '-', 'left-behind', 'Words::symbol, Words::path: Lookup::text on that dictionary; paths are not this dictionary'],
        [T, f'{XS}/reader.rs', '29-60', '-', 'left-behind', 'public_words (apart from its two reserve pushes) and symbol: application/execute\'s per-file to run translation'],
    ]
    t = []
    rows = {'a_base_text_keeps_its_base_code': ('restated', isv, 'a base text keeps its frozen id in every layer'),
            'a_file_text_is_coded_after_the_base_words_once': ('restated', isv, 'a new text gets one id, at or above base().count(), once'),
            'a_file_word_reads_back_as_its_text': ('restated', f'{SY}/src/lookup/service_test.rs', 'Lookup::text gives back the interned bytes'),
            'the_last_file_words_are_forgotten': ('restated', f'{SY}/src/intern/dictionary/value_test.rs', 'clear voids every id at or above base().count()'),
            'word_zero_is_the_empty_text': ('restated', isv, 'id zero is the empty text'),
            'the_base_texts_follow_the_fixed_names': ('restated', isv, 'texts interned before freeze keep their order below the frozen count')}
    for line in git('show', f'{T}:{LG}/facts/service_test.rs').split('\n'):
        if 'CaseName("' in line:
            n = line.split('CaseName("')[1].split('"')[0]
            if n in rows:
                fate, dest, what = rows[n]
                t.append([T, f'{LG}/facts/service_test.rs', n, dest, fate, what])
    t += [
        [T, f'{XS}/pair_checks.rs', 'absent_symbol_matches_the_empty_literal_and_keeps_its_identity', isv, 'restated', 'reserve(b"") differs from intern(b"") and reads back the same text'],
        ['-', '-', 'numbers_below_the_frozen_count_are_the_same_in_every_layer', isv, 'new', 'two layers over one frozen dictionary agree below its count (row 13; sheet 6 MISSING)'],
        ['-', '-', 'a_reserved_word_stays_reserved_across_freeze_and_layer', f'{SY}/src/intern/dictionary/value_test.rs', 'new', 'the 67fc9724bc bug: reserve survives freeze then layer (sheet 6 MISSING)'],
        ['-', '-', 'two_layers_give_one_id_to_different_own_texts', isv, 'new', 'the scope of TextId: an own id is the layer\'s only (adversarial A1)'],
        ['-', '-', 'clear_gives_a_voided_id_to_another_text', f'{SY}/src/intern/dictionary/value_test.rs', 'new', 'no cache by TextId may sit on a cleared layer (adversarial A3)'],
        ['-', '-', 'same_is_shared_for_clones_and_separate_for_equal_freezes', f'{SY}/src/lookup/frozen_dictionary/value_test.rs', 'new', 'FrozenDictionary::same answers BodyMatch by identity, not content (adversarial A8)'],
        ['-', '-', 'text_of_a_foreign_id_panics', f'{SY}/src/lookup/service_test.rs', 'new', '#[should_panic]: a wrong dictionary is never hidden behind the empty text'],
        ['-', '-', 'find_never_adds', f'{SY}/src/lookup/service_test.rs', 'new', 'find answers Missing for an unknown text and count is unchanged; Found(id) for a held one'],
        ['-', '-', 'frozen_is_send_and_sync_dictionary_is_send', f'{SY}/src/lookup/frozen_dictionary/value_test.rs', 'new', 'compile-time assertions (sheet 6 MISSING)'],
        ['-', '-', 'the_layout_cannot_be_reached', fz, 'new', 'compile_fail doctest (precedent BaseWords compile_fail,E0603; sheet 6 MISSING)'],
    ]
    return m, t

# ------------------------------------------------------------------ relations
def relations():
    rt = f'{RS}/relations/types.rs'
    rc = f'{RS}/relations/constants.rs'
    rsv = f'{RS}/relations/service.rs'
    cs = f'{RS}/catalog/service.rs'
    ct = f'{RS}/catalog/types.rs'
    tt = f'{RS}/terms/types.rs'
    ts = f'{RS}/terms/service.rs'
    D = lambda p: f'{RE}/src/{p}'
    m = []
    def r(path, a, b, dest, change, note):
        m.append([T, path, rng(T, path, a, b), dest, change, note])
    # relations/types.rs
    m.append([T, rt, '1-7', D('cells/types.rs'), 'rewritten', 'imports; each concept file imports what it names'])
    r(rt, 'pub struct Integer', 'impl std::fmt::Display for Integer', D('cells/types.rs'), 'path-only', 'Integer')
    r(rt, 'pub struct Extent', None, '-', 'left-behind', 'to domain/tree (its moves.tsv)')
    r(rt, 'pub struct Offset', 'impl From<Position> for usize', '-', 'left-behind', 'Offset, Position to domain/table (its moves.tsv)')
    r(rt, 'pub struct KindBits', 'pub struct Flags', '-', 'left-behind', 'to domain/tree')
    r(rt, 'pub struct Bits', None, '-', 'left-behind', 'Bits: the same concept as ryo_table::CellWord, which replaces it everywhere')
    r(rt, 'pub struct Half', 'pub struct Count', '-', 'left-behind', 'to domain/table')
    r(rt, 'pub struct Bytes', None, '-', 'left-behind', 'to outbound/language (decision 5)')
    r(rt, 'pub struct Words', None, '-', 'left-behind', 'no caller at the tip; its concept is the store\'s private packed form (decision 5)')
    r(rt, 'pub struct NameNote', None, '-', 'left-behind', 'to outbound/language (decision 5)')
    r(rt, 'pub struct TextHash', 'pub struct WorkerNumber', D('cells/types.rs'), 'path-only', 'TextHash, WorkerNumber (review B2: stay here)')
    r(rt, 'pub const CROSS_FILE', None, D('cells/constants.rs'), 'path-only', 'CROSS_FILE, private (SURFACE)')
    r(rt, 'pub enum Origin', 'pub struct PlaceNumber', D('cells/types.rs'), 'path-only', 'Origin, PlaceNumber')
    r(rt, 'pub const CROSS_PLACE', None, D('cells/constants.rs'), 'signature', 'CROSS_PLACE: PlaceNumber (was u32), private (SURFACE)')
    r(rt, 'pub struct NamePlace', 'impl std::hash::Hash for Name', D('cells/types.rs'), 'path-only', 'NamePlace, Name and its impls (the cross-file name stays with the typed cells, decision 2 made)')
    r(rt, 'pub struct FileId', 'pub struct NodeId', D('cells/types.rs'), 'path-only', 'FileId, NodeId')
    r(rt, 'pub struct Span', None, '-', 'left-behind', 'to domain/table as ByteSpan')
    r(rt, 'pub enum Value', 'const _: ()', D('cells/types.rs'), 'path-only', 'Value (variant Span(ByteSpan)) and its sixteen-byte assertion')
    r(rt, 'pub enum Class', None, D('catalog/types.rs'), 'path-only', 'Class')
    r(rt, 'pub enum CellKind', None, '-', 'left-behind', 'to domain/table')
    r(rt, 'macro_rules! catalog_types', 'crate::each_relation!(catalog_types)', D('catalog/types.rs'), 'signature', 'Relation and Column expansions here; the RowWriter bundle of the same macro moves to row_writer/interface.rs (next row)')
    r(rt, 'macro_rules! catalog_types', None, D('row_writer/interface.rs'), 'rewritten', 'the RowWriter bundle (macro-generated trait and blanket impl) as its own expansion in the contract concept row_writer/')
    r(rt, 'pub trait Rows<Row>', None, D('row_writer/interface.rs'), 'path-only', 'Rows<Row>, the handle of RowWriter')
    r(rt, 'pub enum Missing', 'pub struct RowKind', D('row_writer/types.rs'), 'path-only', 'Missing, RowKind')
    r(rt, 'pub enum Provenance', None, D('catalog/types.rs'), 'path-only', 'Provenance')
    r(rt, 'pub enum Flag', None, D('cells/types.rs'), 'path-only', 'Flag')
    r(rt, 'pub enum Optionality', None, D('terms/types.rs'), 'path-only', 'Optionality')
    r(rt, 'pub enum RelationDeclaring', 'pub enum ColumnKeyness', D('catalog/types.rs'), 'path-only', 'RelationDeclaring (user restored, decision 4), ColumnKeyness')
    r(rt, 'pub struct ReportText', None, D('row_writer/types.rs'), 'path-only', 'ReportText')
    r(rt, 'pub struct FactColumn', 'pub struct ColumnsView', '-', 'left-behind', 'FactColumn, ColumnsView: layout, replaced by ryo_table::Tables::Reader (table api.txt NO LONGER PUBLIC)')
    r(rt, 'pub struct FieldId', 'pub struct PropertyId', '-', 'left-behind', 'FieldId (folded into ryo_tree::FieldCode), PropertyId: to domain/tree')
    r(rt, 'pub enum Locatedness', None, D('cells/types.rs'), 'path-only', 'Locatedness')
    r(rt, 'pub enum FactForm', None, D('catalog/types.rs'), 'signature', 'FactForm::NodeTable(NodeExtent) and Filled { key: FilledKey, size: RelationSize } (no Option, 5f)')
    r(rt, 'pub enum FilledKey', None, D('catalog/types.rs'), 'path-only', 'FilledKey; doc reworded "which column identifies a row" (decision 2)')
    r(rt, 'pub enum NodeColumn', None, '-', 'left-behind', 'to domain/tree')
    r(rt, 'pub enum NodeExtent', 'pub enum RelationSize', D('catalog/types.rs'), 'path-only', 'NodeExtent, RelationSize')
    # relations/constants.rs
    r(rc, 'pub fn kind_name', None, D('description/service.rs'), 'signature', 'Description::kind_name(&self, CellKind) -> NameRef<static>')
    r(rc, 'PACKAGE_DEPENDENCY', 'pub const LOWERED', D('catalog/constants.rs'), 'signature', 'the column and relation words as NameRef<static> (TM 5t); pub ones private (SURFACE)')
    r(rc, 'impl std::fmt::Display for Flag', None, D('cells/types.rs'), 'path-only', 'Display for Flag, beside Flag')
    r(rc, 'pub const DIAGNOSTIC_BASE', None, D('cells/constants.rs'), 'signature', 'DIAGNOSTIC_BASE: ryo_tree::ChildOrdinal (was u32), private (SURFACE)')
    r(rc, 'pub const TOKEN', None, '-', 'left-behind', 'to domain/tree')
    r(rc, 'pub const NO_SYMBOL', None, D('terms/constants.rs'), 'path-only', 'NO_SYMBOL')
    r(rc, 'pub const NO_FILE', None, D('cells/constants.rs'), 'path-only', 'NO_FILE')
    r(rc, 'pub const BOOLEAN', 'pub const IMPORT', D('catalog/constants.rs'), 'signature', 'BOOLEAN .. IMPORT as NameRef<static>; private (SURFACE)')
    r(rc, 'pub const NO_FIELD', None, '-', 'left-behind', 'to domain/tree')
    r(rc, 'pub const NO_SPAN', None, D('cells/constants.rs'), 'signature', 'NO_SPAN: ryo_table::ByteSpan')
    r(rc, 'pub const IMPLIED', None, '-', 'left-behind', 'to domain/tree')
    r(rc, 'pub const UNLOCATED', None, D('row_writer/constants.rs'), 'signature', 'UNLOCATED: ReportText<static>')
    # relations/service.rs
    m.append([T, rsv, '1-33', D('catalog/service.rs'), 'rewritten', 'imports'])
    r(rsv, 'macro_rules! catalog_lookups', None, D('catalog/service.rs'), 'signature', 'Catalog methods on CatalogService: name, columns (now &static [Column], a private per-item slice, adv), column_name, kind, kinds, relation_of; ALL private')
    r(rsv, 'macro_rules! catalog_lookups', None, D('description/service.rs'), 'signature', 'Description methods on DescriptionService: summary, folder_of, class_of, provenance_of (its const form private), promise_of (was optional_capability -> Option, 5f)')
    r(rsv, 'macro_rules! capability {', None, D('description/service.rs'), 'path-only', 'capability!')
    r(rsv, 'macro_rules! capability_lookups', 'crate::each_relation!(@declared crate::optional_relations, capability_lookups)', '-', 'left-behind', 'the tip\'s empty capability_lookups: replaced by main\'s body (next row)')
    m.append([M, rsv, rng(M, rsv, 'macro_rules! capability_lookups', 'crate::each_relation!(@declared crate::optional_relations, capability_lookups)'), D('description/service.rs'), 'restored-main', 'capability_relation(OptionalCapability) -> Relation, deleted at 070d4a1275 (decision 4); a Description method, its const form private'])
    m.append([M, rsv, rng(M, rsv, 'pub fn is_declaring'), D('description/service.rs'), 'restored-main', 'is_declaring(Relation) -> RelationDeclaring, deleted at 070d4a1275 (decision 4); a Description method'])
    r(rsv, 'pub fn all()', 'pub fn column_named', D('catalog/service.rs'), 'signature', 'Catalog::all, relation_named -> RelationLookup, kind_column -> KindColumn, column_named -> ColumnLookup (no Option, 5f)')
    r(rsv, 'pub fn node_id', 'pub fn diagnostic_id', D('cells/service.rs'), 'signature', 'Cells methods on CellsService: node_id, node_file, node_position, diagnostic_id (ChildOrdinal from ryo_tree)')
    r(rsv, 'pub const KIND_LIMIT', None, '-', 'left-behind', 'to domain/tree as Count')
    r(rsv, 'pub const fn number_of', None, D('catalog/service.rs'), 'signature', 'Catalog::number_of -> ryo_table::Count; its const form private')
    r(rsv, 'pub fn to_bits', 'pub fn location', D('cells/service.rs'), 'signature', 'Cells::to_bits -> CellWord, from_bits(CellKind, CellWord), location(ByteSpan); #[inline], per cell')
    r(rsv, 'pub fn vocabulary_of', None, D('description/service.rs'), 'signature', 'Description::vocabulary_of')
    r(rsv, 'pub fn is_key', None, D('catalog/service.rs'), 'rewritten', 'Catalog::is_key derived from FORM: Key iff Filled(Unique(column)) or a NodeTable(Own) column mapping to NodeColumn::Id; never from KEYS (decision 2, adv)')
    # catalog
    r(cs, 'macro_rules! each_relation', 'macro_rules! kept_relations', D('catalog/service.rs'), 'path-only', 'each_relation! (#[macro_export], public); relation_names!, optional_relations!, baseline_relations!, kept_relations! private (SURFACE: expand the crate\'s own collection)')
    r(cs, 'macro_rules! declared_lookups', 'crate::each_relation!(declared_lookups)', D('catalog/service.rs'), 'signature', 'Catalog::scope_of, fact_form (answers extent and size), key_columns; node_extent and relation_size removed (answered by fact_form, 5f); needs_notes goes to Description (next row)')
    r(cs, 'macro_rules! declared_lookups', 'crate::each_relation!(declared_lookups)', D('description/service.rs'), 'signature', 'Description::needs_notes')
    r(cs, 'pub fn effective_extent', 'pub fn covers_own_tree_for', D('catalog/service.rs'), 'signature', 'effective_extent(NodeExtent, Expansions) total; covers_own_tree_for(Relation, Expansions) -> TreeCoverage (TM 5t)')
    r(ct, 'pub enum RowScope', 'pub enum RelationNotes', D('catalog/types.rs'), 'path-only', 'RowScope, RelationNotes')
    r(ct, 'macro_rules! capability_enum', 'crate::each_relation!(@declared crate::optional_relations, capability_enum)', D('catalog/types.rs'), 'path-only', 'OptionalCapability')
    r(ct, 'macro_rules! relation_row', None, D('catalog/service.rs'), 'signature', 'relation_row! (private, SURFACE; so are the 80 declaration macros it generates): words through CellsService::to_bits into [CellWord; N]; columns as a static slice; NODE_COLUMNS as TreeColumn; FORM carries extent and size (EXTENT, SIZE consts removed)')
    # terms, answers, labels, kinds
    r(tt, 'pub enum WordBlock', 'pub struct ReasonName', D('terms/types.rs'), 'path-only', 'WordBlock, Vocabulary, UnknownReason, UnknownName, ReasonName')
    r(tt, 'pub trait Term', None, D('terms/interface.rs'), 'path-only', 'Term, the handle of Terms')
    r(tt, 'pub enum Wordness', 'pub struct Symbol', D('terms/types.rs'), 'path-only', 'Wordness, Symbol (the per-file number, review B2)')
    r(tt, 'pub struct ChildOrdinal', None, '-', 'left-behind', 'to domain/tree')
    r(tt, 'pub struct NameText', None, '-', 'left-behind', 'to domain/table (review B2)')
    m.append([T, ts, '', D('terms/service.rs'), 'signature', 'TermsService implements Terms: term_symbol, is_term, declared_terms -> impl Iterator<Item = DeclaredTerm>, words_of, owner_of, unknown_symbol (const forms private); term_text + unknown_reason become symbol_meaning(Symbol) -> SymbolMeaning, #[inline] (5f)'])
    m.append([T, f'{RS}/terms/constants.rs', '', D('terms/constants.rs'), 'path-only', 'private term constants (NameText from ryo_table)'])
    m.append([T, f'{RS}/answers/types.rs', '', D('terms/types.rs'), 'path-only', 'AbsenceCause'])
    m.append([T, f'{RS}/answers/service.rs', rng(T, f'{RS}/answers/service.rs', 'pub fn reason_name'), D('terms/service.rs'), 'signature', 'Terms::reason_name'])
    m.append([T, f'{RS}/answers/constants.rs', '', D('terms/constants.rs'), 'path-only', 'the reason names, private'])
    for k in ['declaration_kind', 'dependency_kind', 'dependency_origin', 'mapping_kind', 'parameter_kind', 'value_kind']:
        m.append([T, f'{RS}/{k}/types.rs', '', D('terms/types.rs'), 'path-only', 'the closed vocabulary ' + k])
    m.append([T, f'{RS}/labels/types.rs', '', D('catalog/types.rs'), 'path-only', 'Holds, Folder, NameRef and their impls'])
    m.append([T, f'{RS}/elements/types.rs', '', '-', 'left-behind', 'to domain/tree'])
    m.append([T, f'{RS}/kinds/service.rs', '', '-', 'left-behind', 'kinds! to outbound/language (decision 5)'])
    m.append([T, f'{RS}/kinds/service_test.rs', '', '-', 'left-behind', 'leaves with kinds! (sheet 6)'])
    m.append([T, f'{RS}/relations/fixtures.rs', '', '-', 'left-behind', 'its three wrappers (kinds, node_id, to_bits) are Catalog/Cells methods now; the fixtures feature holds row_writer/fixtures.rs instead'])
    # collection
    cr = f'{RS}/relations/collections/relations'
    m.append([T, f'{cr}.rs', '', D('catalog/collections/relations.rs'), 'path-only', 'one mod line per item'])
    m.append([T, f'{cr}/interface.rs', '', D('catalog/collections/relations/interface.rs'), 'signature', 'RelationsItem (sealed): Words: AsRef<[CellWord]>, columns() -> &static [Column], NODE_COLUMNS: &static [TreeColumn<Self::Column>], FORM carries extent/size (EXTENT, SIZE removed), kinds from ryo_table'])
    names = sorted(x.rsplit('/', 1)[1] for x in git('ls-tree', '-d', '--name-only', T, cr + '/').split())
    for n in names:
        m.append([T, f'{cr}/{n}.rs', '', D(f'catalog/collections/relations/{n}.rs'), 'path-only', 'module file of the item'])
        m.append([T, f'{cr}/{n}/item.rs', '', D(f'catalog/collections/relations/{n}/item.rs'), 'path-only', 'the item\'s relation_row! call; its clauses unchanged'])
        m.append([T, f'{cr}/{n}/item_test.rs', '', D(f'catalog/collections/relations/{n}/item_test.rs'), 'signature', 'compares [CellWord; N] (was [Bits; N])'])
        m.append([T, f'{cr}/{n}/constants.rs', '', D(f'catalog/collections/relations/{n}/constants.rs'), 'signature', 'name, summary, column_name pub(crate) (no caller outside); doc examples restated to the Catalog methods'])
    # shared names (review B1)
    m.append([T, f'{VS}/descriptions/types.rs', rng(T, f'{VS}/descriptions/types.rs', 'pub struct LanguageName', 'pub struct KindVocabularies'), D('catalog/types.rs'), 'path-only', 'LanguageName, RelationName, KindWord, FieldWord, FixedName, KindVocabulary, KindVocabularies (review B1); values keeps the rest of the file'])
    m.append([T, f'{VS}/hosted/types.rs', rng(T, f'{VS}/hosted/types.rs', 'pub struct HostedRelation', 'pub struct HostedColumn'), D('catalog/types.rs'), 'rewritten', 'HostedRelation { name: HostRelationName, columns: Vec<HostedColumn { name: HostColumnName, kind: HostKind }> }: values\' compiler-side form and the SDK\'s HostDeclaration folded into one (sheet 5b)'])
    m.append([T, f'{VS}/hosted/types.rs', rng(T, f'{VS}/hosted/types.rs', 'pub struct HostColumnName', 'pub enum HostKind'), D('catalog/types.rs'), 'path-only', 'HostColumnName, HostKind'])
    m.append([T, 'crates/ryo/crates/sdk/src/domain/host/types.rs', rng(T, 'crates/ryo/crates/sdk/src/domain/host/types.rs', 'pub struct HostRelationName', 'impl std::fmt::Display for HostRelationName'), D('catalog/types.rs'), 'path-only', 'HostRelationName and its Display; the SDK names ryo_relations\' (one definition)'])
    m.append([T, f'{VS}/hosted/service.rs', rng(T, f'{VS}/hosted/service.rs', 'pub fn kind_of'), D('catalog/service.rs'), 'signature', 'kind_of(HostKind) -> CellKind becomes Catalog::host_cell_kind'])
    # new files
    for p, note in [('catalog/interface.rs', 'pub trait Catalog, 18 methods (domain-interfaces.md section 0)'),
                    ('description/interface.rs', 'pub trait Description, 10 methods'),
                    ('terms/interface.rs', 'pub trait Terms, 8 methods (beside the handle Term)'),
                    ('cells/interface.rs', 'pub trait Cells, 7 methods'),
                    ('catalog/types.rs', 'new types: ColumnLookup, RelationLookup, KindColumn, RelationPromise, Expansions, TreeCoverage, TreeColumn<C> (5f, TM 5t)'),
                    ('terms/types.rs', 'new types: SymbolMeaning, DeclaredTerm (5f, TM 5t)'),
                    ('cells/service.rs', 'CellsService (Clone + Copy + Default, no field)'),
                    ('description/service.rs', 'DescriptionService (Clone + Copy + Default, no field)'),
                    ('row_writer/fixtures.rs', 'a sink keeping rows in a list (fixtures feature)'),
                    ('row_writer/fixtures/contract.rs', 'the cases every RowWriter runs (outbound/language\'s filler writer among them)'),
                    ('lib.rs', 'concept mod lines; the flat pub use of the listing; 80 pub use catalog::collections::relations::<module>::item as <module>'),
                    ('catalog.rs', 'mod lines'), ('catalog/collections.rs', 'pub mod relations;'),
                    ('description.rs', 'mod lines'), ('terms.rs', 'mod lines'), ('cells.rs', 'mod lines'),
                    ('row_writer.rs', 'mod lines; #[cfg(feature = "fixtures")] pub mod fixtures;'),
                    ('cells/service_test.rs', 'values_survive_their_bits (from the relations service test) and the cell cases'),
                    ]:
        m.append(new(D(p), note))
    # tests moved by file
    m.append([T, f'{RS}/relations/service_test.rs', '', D('catalog/service_test.rs'), 'rewritten', 'its eight rows split by concept: catalog six, description one, cells one (tests.tsv)'])
    m.append([M, f'{RS}/relations/service_test.rs', '114-119', D('description/service_test.rs'), 'restored-main', 'the capability round-trip row and its function optional_promises_are_closed (main service_test.rs:174), decision 4'])
    m.append([T, f'{RS}/catalog/service_test.rs', '', D('catalog/service_test.rs'), 'signature', 'the 14 rows, calls through CatalogService'])
    m.append([T, f'{RS}/terms/service_test.rs', '', D('terms/service_test.rs'), 'signature', 'the 8 rows, calls through TermsService'])
    m.append([T, f'{RS}/answers/service_test.rs', '', D('terms/service_test.rs'), 'signature', 'the answers row joins the terms cases'])
    m.append([T, 'crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs', '', f'{RE}/tests/ui/fail_relation_defined_by_a_language.rs', 'path-only', 'the seal\'s compile-fail test, beside the trait it proves'])
    m.append([T, 'crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.stderr', '', f'{RE}/tests/ui/fail_relation_defined_by_a_language.stderr', 'rewritten', 're-recorded for the new paths'])
    m.append([T, 'crates/ryo/crates/relations/src/cases.rs', '', f'{RE}/src/cases.rs', 'path-only', 'the case harness every carried test names (crate::cases); cfg(test, fixtures) as today'])
    m.append([T, 'crates/ryo/crates/relations/Cargo.toml', '', f'{RE}/Cargo.toml', 'signature', 'depends on idiomatic-sh-ryo-table and idiomatic-sh-ryo-tree, and strum, nothing else'])
    m.append([T, 'crates/ryo/crates/relations/README.md', '', f'{RE}/README.md', 'path-only', ''])
    m.append([T, 'crates/ryo/crates/relations/LICENSE', '', f'{RE}/LICENSE', 'path-only', ''])
    m.append([T, 'crates/ryo/crates/relations/src/lib.rs', '', '-', 'left-behind', 'replaced by the new lib.rs (pub mod domain gone)'])
    for p in ['domain.rs', 'domain/relations.rs', 'domain/relations/collections.rs', 'domain/catalog.rs', 'domain/terms.rs', 'domain/answers.rs', 'domain/elements.rs', 'domain/kinds.rs', 'domain/labels.rs',
              'domain/declaration_kind.rs', 'domain/dependency_kind.rs', 'domain/dependency_origin.rs', 'domain/mapping_kind.rs', 'domain/parameter_kind.rs', 'domain/value_kind.rs']:
        m.append([T, f'crates/ryo/crates/relations/src/{p}', '', '-', 'left-behind', 'module file of the nu-hex domain/ folder, replaced by the concept module files (no-hex-folders)'])
    # tests
    t = []
    def cases(rev, path, dest, fate, what, pick=None):
        for line in git('show', f'{rev}:{path}').split('\n'):
            if 'CaseName("' in line:
                n = line.split('CaseName("')[1].split('"')[0]
                d = pick(n) if pick else dest
                t.append([rev, path, n, d, fate, what(n) if callable(what) else what])
    def rel_dest(n):
        return {'a_column_has_its_vocabulary_and_its_keyness': D('description/service_test.rs'),
                'values_survive_their_bits': D('cells/service_test.rs')}.get(n, D('catalog/service_test.rs'))
    cases(T, f'{RS}/relations/service_test.rs', None, 'carried', 'a catalog row over the four services', rel_dest)
    t.append([M, f'{RS}/relations/service_test.rs', 'optional capability identities round trip without weakening baseline', D('description/service_test.rs'), 'restated', 'restored from main: capability_relation and promise_of are inverse over the optional set (decision 4)'])
    cases(T, f'{RS}/catalog/service_test.rs', D('catalog/service_test.rs'), 'carried', 'what each relation declares (form, extent, size, keys, scope, notes)')
    cases(T, f'{RS}/terms/service_test.rs', D('terms/service_test.rs'), 'carried', 'a Symbol cell\'s meaning through symbol_meaning')
    cases(T, f'{RS}/answers/service_test.rs', D('terms/service_test.rs'), 'carried', 'every absence reason has its own name')
    for n in names:
        p = f'{cr}/{n}/item_test.rs'
        for line in git('show', f'{T}:{p}').split('\n'):
            if 'CaseName("' in line:
                cn = line.split('CaseName("')[1].split('"')[0]
                t.append([T, p, f'{n}: {cn}', D(f'catalog/collections/relations/{n}/item_test.rs'), 'restated', 'words(row) of the relation, compared as [CellWord; N]'])
    t += [
        [T, 'crates/ryo/crates/language/tests/ui/fail_relation_defined_by_a_language.rs', 'fail_relation_defined_by_a_language', f'{RE}/tests/ui/', 'carried', 'RelationsItem is sealed: a language cannot define a relation'],
        [T, 'crates/ryo/crates/relations/src', 'the doctests (about 34)', f'{RE}/src/', 'restated', 'each doc example calls the concept method; those naming moved types name ryo_table/ryo_tree'],
        ['-', '-', 'is_key_equals_the_thirteen_columns_it_replaces', D('catalog/service_test.rs'), 'new', 'the derived is_key equals the tip\'s hand list of 13 (sheet 6 MISSING)'],
        ['-', '-', 'a_keys_only_column_is_plain', D('catalog/service_test.rs'), 'new', 'scope Child and token_link Source are promised a keyed fill but are Plain (adv)'],
        ['-', '-', 'columns_answer_a_static_slice', D('catalog/service_test.rs'), 'new', 'columns(relation) allocates nothing (counting allocator over all 80) (adv)'],
        ['-', '-', 'every_form_names_its_one_extra_fact', D('catalog/service_test.rs'), 'new', 'four node tables with an extent, 76 filled relations with a size (5f)'],
        ['-', '-', 'symbol_meaning_names_every_corner', D('terms/service_test.rs'), 'new', 'Name, Word, Unknown, Unassigned each from one Symbol (5f)'],
        ['-', '-', 'row_writer contract cases (row_writer/fixtures/contract.rs)', D('row_writer/fixtures/contract.rs'), 'new', 'a writer keeps each row in order and refuses nothing the catalog declares; run by the fixture sink here and by outbound/language\'s filler writer (the contract a port\'s adapter must pass)'],
    ]
    return m, t

if __name__ == '__main__':
    out = {}
    for name, fn in [('table', table), ('tree', tree), ('symbols', symbols), ('relations', relations)]:
        mv, ts = fn()
        a = write(name, 'moves.tsv', MOVES_HEAD, mv)
        b = write(name, 'tests.tsv', TESTS_HEAD, ts)
        lb = sum(1 for r in mv if r[4] == 'left-behind')
        print(f'{name}\tmoves={a}\tleft-behind={lb}\ttests={b}\t' + ' '.join(f'{k}={sum(1 for r in ts if r[4]==k)}' for k in ['carried', 'restated', 'restored-main', 'new']))
