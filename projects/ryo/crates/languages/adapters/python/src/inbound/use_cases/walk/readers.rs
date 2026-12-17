//! The readers of the `walk` use case, one concept each.

use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::types::{Analysed, Built, PythonFile, PythonWalkFile};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use std::ops::{Deref, DerefMut};
pub(crate) mod brace_format;
#[macro_use]
pub(crate) mod fills;
pub(crate) mod format;
pub(crate) mod format_specification;
pub(crate) mod literal_expression;
pub(crate) mod raw_format;

/// A selected grammar reader bound to the requested row destination.
pub(crate) struct ProjectionReader<'a, R, Out> {
    /// Grammar and worker for this relation.
    pub(crate) reader: R,
    /// Destination borrowed only for this request.
    pub(crate) rows: &'a mut Out,
}

/// Reborrow the walk's model and buffers while a reader uses its indexed file.
pub(crate) struct IndexedGuard<'a> {
    /// Indexed projection for the current request.
    file: PythonFile<'a>,
    /// Model stages shared with subsequent reads.
    built: &'a mut Built,
    /// Analyses shared with subsequent keyed reads.
    analysed: &'a mut Analysed,
}

impl<'a> Deref for IndexedGuard<'a> {
    type Target = PythonFile<'a>;

    fn deref(&self) -> &Self::Target {
        &self.file
    }
}

impl DerefMut for IndexedGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.file
    }
}

impl Drop for IndexedGuard<'_> {
    fn drop(&mut self) {
        // An interrupted reader may have marked unfinished stages as ready.
        if !std::thread::panicking() {
            *self.built = self.file.built;
            *self.analysed = self.file.analysed;
        }
    }
}

impl<'a, N, B, F, L, G: NodeServicePort> From<&'a mut PythonWalkFile<'_, N, B, F, L, G>>
    for IndexedGuard<'a>
{
    fn from(source: &'a mut PythonWalkFile<'_, N, B, F, L, G>) -> Self {
        let index = source
            .typed
            .get_or_init(|| source.nodes.index_ast(source.ast));
        let own = source
            .ast
            .segments
            .first()
            .map_or(index.nodes.len(), |segment| {
                usize::try_from(u32::from(segment.first)).unwrap_or(usize::MAX)
            });
        let file = PythonFile {
            syntax: SyntaxFile {
                table: source.table,
                nodes: index.nodes.get(..own).unwrap_or_default(),
                tree: TypedTree {
                    segments: &source.ast.segments,
                    parents: &source.ast.parents,
                    ends: &source.ast.ends,
                    nodes: &index.nodes,
                    annotations: source.ast.annotations,
                    declarations: source.ast.declarations,
                },
                text: source.text,
                file: source.file_id,
                completeness: source.ast.completeness,
            },
            target: source.target,
            model: source.model,
            built: source.built,
            analysed: source.analysed,
            buffers: source.buffers,
        };
        Self {
            file,
            built: &mut source.built,
            analysed: &mut source.analysed,
        }
    }
}

/// Bind each format parser and sink before reading the shared index. Whole-file
/// parsers enumerate every row even for keyed probes. A keyed reader receives
/// the requested demand and reports the extent it actually wrote.
macro_rules! project {
    (@read whole $method:ident, $reader:expr,$file:ident,$words:ident,$demand:ident) => {{
        $reader.$method(&mut IndexedGuard::from($file), $words);
        Fill::Written(FillExtent::Whole)
    }};
    (@read keyed $method:ident, $reader:expr,$file:ident,$words:ident,$demand:ident) => {
        $reader.$method(&mut IndexedGuard::from($file),$words,$demand)
    };
    (|$worker:ident,$file:ident| $parser:expr; $($method:ident:$row:ident => $mode:ident $read:ident;)*) => {
        $(
            fn $method(&self, $file:&mut Self::File<'_>,words:&mut Dictionary,_demand:&Demand,
                rows:&mut impl Rows<<$row as RelationsItem>::Row>)->Fill {
                let $worker=self;
                let mut reader=ProjectionReader {reader:$parser,rows};
                project!(@read $mode $read,reader,$file,words,_demand)
            }
        )*
    };
}

/// Generates absent filler methods returning `Fill::Absent`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                &self,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

/// Relations Python does not fill in `Fillers` (manifest/filesystem are answered elsewhere).
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            attribute_path: AttributePath => NoSuchConstruct;
            directive: Directive => NoSuchConstruct;
            document_link: DocumentLink => NoSuchConstruct;
            entry: Entry => NotAKeyedDocument;
            file_package: FilePackage => NotYetRead;
            filesystem_executable: FilesystemExecutable => NotYetRead;
            filesystem_file: FilesystemFile => NotYetRead;
            filesystem_line: FilesystemLine => NotYetRead;
            filesystem_line_count: FilesystemLineCount => NotYetRead;
            filesystem_read_failure: FilesystemReadFailure => NotYetRead;
            flow_block: FlowBlock => NotYetRead;
            flow_edge: FlowEdge => NotYetRead;
            flow_member: FlowMember => NotYetRead;
            flow_step: FlowStep => NotYetRead;
            impl_block: ImplBlock => NoSuchConstruct;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            mapping: Mapping => NotAKeyedDocument;
            module_identity: ModuleIdentity => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            pattern_child: PatternChild => NotYetRead;
            pattern_parse: PatternParse => NotYetRead;
            pattern_syntax: PatternSyntax => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            sequence_element: SequenceElement => NotAKeyedDocument;
            source_dependency: SourceDependency => NotYetRead;
            type_bound: TypeBound => NoSuchConstruct;
            visibility: Visibility => NoSuchConstruct;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}
