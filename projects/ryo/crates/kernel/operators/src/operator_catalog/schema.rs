//! The closed operator vocabulary shared by names, calls, dispatch and instrumentation.
use crate::operator_catalog::types::{OperatorCall, OperatorName};

/// Static ordered slice of query-language operator identities.
pub(crate) type OperatorList = &'static [OperatorName];

/// Apply one consumer to the complete typed collection in its declared order.
macro_rules! collection {
    ($apply:ident) => {
        $apply! {
            Antijoin(AntijoinArguments) => antijoin, "antijoin";
            AsOf(AsOfArguments) => as_of, "as-of";
            Axis(AxisArguments) => axis, "axis";
            Base(RelationInput) => base, "base";
            Capture(CaptureArguments) => capture, "capture";
            Closure(EdgeArguments) => closure, "closure";
            Cycles(CyclesArguments) => cycles, "cycles";
            Difference(SetArguments) => difference, "difference";
            Extend(ExtendArguments) => extend, "extend";
            FitsRendered(FitsRenderedArguments) => fits_rendered, "fits-rendered";
            Follow(EdgeArguments) => follow, "follow";
            GroupCount(GroupCountArguments) => group_count, "group-count";
            GroupDigest(GroupDigestArguments) => group_digest, "group-digest";
            GroupMax(GroupOrderArguments) => group_max, "group-max";
            GroupMin(GroupOrderArguments) => group_min, "group-min";
            GroupOrdinal(GroupOrdinalArguments) => group_ordinal, "group-ordinal";
            Intersection(SetArguments) => intersection, "intersection";
            Order(OrderArguments) => order, "order";
            OrderedDfs(OrderedDfsArguments) => ordered_dfs, "ordered-dfs";
            OrderedMatch(OrderedMatchArguments) => ordered_match, "ordered-match";
            Prefixes(PrefixesArguments) => prefixes, "prefixes";
            Project(ProjectArguments) => project, "project";
            Rank(RankArguments) => rank, "rank";
            RenderSyntax(RenderSyntaxArguments) => render_syntax, "render-syntax";
            Replace(ReplaceArguments) => replace, "replace";
            Rows(SharedRows) => rows, "rows";
            Select(SelectArguments) => select, "select";
            SourceMatches(SourceMatchesArguments) => source_matches, "source-matches";
            SpanBetween(SpanBetweenArguments) => span_between, "span-between";
            SpanBounds(SpanBoundsArguments) => span_bounds, "span-bounds";
            SubtreeClass(SubtreeClassArguments) => subtree_class, "subtree-class";
            Union(UnionArguments) => union, "union";
            Words(WordsArguments) => words, "words";
            Worklist(WorklistArguments) => worklist, "worklist";
        }
    };
}

pub(crate) use collection;

/// Declare the argument variants from the item collection.
macro_rules! call_types {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        /// A lowered operator and its typed arguments.
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub enum OperatorCall { $( #[doc = $word] $variant($arguments), )+ }
    };
}

/// The call tag is fixed by the typed vocabulary, independently of the selected execution policy.
macro_rules! call_tag {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        impl From<&OperatorCall> for OperatorName {
            fn from(call: &OperatorCall) -> Self {
                match call { $(OperatorCall::$variant(_) => Self::$variant,)+ }
            }
        }
    };
}
collection!(call_tag);
