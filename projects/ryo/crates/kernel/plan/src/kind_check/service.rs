//! Syntax kind vocabulary checking over lowered steps.
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::kind_check::constants::KIND_COLUMN;
use crate::kind_check::interface::KindCheckServicePort;
use crate::kind_check::types::{AskedKind, KindTest, KindVerdict};
use crate::lower::constants::PlanPoint;
use crate::lower::errors::UnknownKind;
use instrumentation::Instruments;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PredicateOutcome;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::KindWord;

/// Whether an expression reads the `kind` column of a node relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KindColumnRef {
    /// Reads the `kind` column of a catalog node source.
    Kind,
    /// Any other expression.
    Other,
}

/// Whether an asked kind word matches at least one linked language vocabulary entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VocabularyMatch {
    /// At least one vocabulary entry matched.
    Matched,
    /// No vocabulary entry matched.
    Unmatched,
}

/// Default [`KindCheckServicePort`] implementation backed by injected collaborators and `Instruments`.
#[derive(Debug)]
pub(super) struct KindCheckService<C, M, I> {
    /// `CatalogServicePort` lookup for built-in relation tree readings.
    catalog: C,
    /// Comparison binder for pattern kind checks.
    compare: M,
    /// Measuring adapter for `plan.kind_check`.
    instruments: I,
}

impl<C, M, I> KindCheckService<C, M, I>
where
    C: CatalogServicePort,
    M: CompareServicePort,
    I: Instruments,
{
    /// Construct the kind check service with its collaborators and measuring adapter.
    #[must_use = "Constructing KindCheckService has no effect unless the service is used."]
    pub(super) const fn new(catalog: C, compare: M, instruments: I) -> Self {
        Self {
            catalog,
            compare,
            instruments,
        }
    }

    /// Check every asked kind word in `steps` against `vocabularies`.
    fn check_steps(
        &self,
        steps: &[OperatorCall],
        relations: &[PlanRelation],
        vocabularies: &KindVocabularies,
    ) -> KindVerdict {
        for ask in self.asked_kinds(steps, relations) {
            if self.matches_any_kind(&ask, vocabularies) == VocabularyMatch::Unmatched {
                let languages = vocabularies
                    .0
                    .iter()
                    .map(|vocabulary| vocabulary.language.clone())
                    .collect();
                return KindVerdict::Unknown(UnknownKind {
                    word: ask.word,
                    languages,
                });
            }
        }
        KindVerdict::Known
    }

    /// Collect all kind-column words compared by `steps` in written walk order.
    fn asked_kinds(&self, steps: &[OperatorCall], relations: &[PlanRelation]) -> Vec<AskedKind> {
        let mut found = Vec::new();
        for step in steps {
            let OperatorCall::Select(select) = step else {
                continue;
            };
            let kinded: Vec<&SourceAlias> = select
                .sources
                .iter()
                .filter(|source| {
                    let Some(OperatorCall::Base(input)) = steps.get(usize::from(source.step))
                    else {
                        return false;
                    };
                    let index = usize::try_from(u32::from(*input)).unwrap_or(usize::MAX);
                    let Some(PlanRelation {
                        source: RelationSource::Catalog(relation),
                        ..
                    }) = relations.get(index)
                    else {
                        return false;
                    };
                    self.catalog.tree_reading(*relation) == TreeReading::Nodes
                })
                .map(|source| &source.alias)
                .collect();
            if kinded.is_empty() {
                continue;
            }
            if let RowCondition::Tested(condition) = &select.condition {
                walk_expression(condition.as_ref(), select, &kinded, &mut found);
            }
        }
        found
    }

    /// Test whether `ask` matches at least one kind word in `vocabularies`.
    fn matches_any_kind(
        &self,
        ask: &AskedKind,
        vocabularies: &KindVocabularies,
    ) -> VocabularyMatch {
        let matched = match ask.test {
            KindTest::Exact => vocabularies.0.iter().any(|vocabulary| {
                vocabulary
                    .kinds
                    .iter()
                    .any(|kind| kind.as_ref() == ask.word.as_ref())
            }),
            KindTest::Pattern(function) => {
                let Ok(bound) = self
                    .compare
                    .bind(function, ask.word.as_ref().as_bytes().into())
                else {
                    return VocabularyMatch::Unmatched;
                };
                vocabularies.0.iter().any(|vocabulary| {
                    vocabulary.kinds.iter().any(|kind| {
                        self.compare.holds(&bound, kind.as_ref().as_bytes().into())
                            == PredicateOutcome::Holds
                    })
                })
            }
        };
        if matched {
            VocabularyMatch::Matched
        } else {
            VocabularyMatch::Unmatched
        }
    }
}

impl<C, M, I> KindCheckServicePort for KindCheckService<C, M, I>
where
    C: CatalogServicePort + Send + Sync,
    M: CompareServicePort + Send + Sync,
    I: Instruments,
{
    fn check(
        &self,
        steps: &[OperatorCall],
        relations: &[PlanRelation],
        vocabularies: &KindVocabularies,
    ) -> KindVerdict {
        let start = self.instruments.enter(PlanPoint::KindCheck.into());
        let verdict = self.check_steps(steps, relations, vocabularies);
        self.instruments.leave(start, &[]);
        verdict
    }
}

/// Classify whether `expr` reads the `kind` column of one of the catalog node sources.
fn classify_kind_ref(
    expr: &PlanExpression,
    select: &SelectArguments,
    kinded: &[&SourceAlias],
) -> KindColumnRef {
    let PlanExpression::Column(read) = expr else {
        return KindColumnRef::Other;
    };
    if read.column.as_ref() != KIND_COLUMN {
        return KindColumnRef::Other;
    }
    let matched = match &read.alias {
        alias @ SourceAlias::Written(_) => kinded.contains(&alias),
        SourceAlias::Unwritten => select.sources.len() == 1,
    };
    if matched {
        KindColumnRef::Kind
    } else {
        KindColumnRef::Other
    }
}

/// Extract literal kind words from a constant expression or list.
fn collect_texts(expr: &PlanExpression, out: &mut Vec<KindWord>) {
    match expr {
        PlanExpression::Literal(constant) => collect_constant_texts(constant, out),
        PlanExpression::List(items) => {
            for item in items {
                collect_texts(item, out);
            }
        }
        PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_)
        | PlanExpression::Or(_) => {}
    }
}

/// Extract literal kind words from a constant or nested constant list.
fn collect_constant_texts(constant: &PlanConstant, out: &mut Vec<KindWord>) {
    match constant {
        PlanConstant::Text(text) => out.push(KindWord::from(text.as_ref().to_owned())),
        PlanConstant::List(items) => {
            for item in items {
                collect_constant_texts(item, out);
            }
        }
        PlanConstant::Number(_) | PlanConstant::Map(_) | PlanConstant::Absent => {}
    }
}

/// Append all text literals in `value` under `test`.
fn push_asks(test: KindTest, value: &PlanExpression, found: &mut Vec<AskedKind>) {
    let mut words = Vec::new();
    collect_texts(value, &mut words);
    found.extend(words.into_iter().map(|word| AskedKind { test, word }));
}

/// Walk a select condition collecting asked kind comparisons in evaluation order.
fn walk_expression(
    expr: &PlanExpression,
    select: &SelectArguments,
    kinded: &[&SourceAlias],
    found: &mut Vec<AskedKind>,
) {
    match expr {
        PlanExpression::Compare(comparison) => {
            if !matches!(
                comparison.comparator,
                Comparator::Equal | Comparator::NotEqual
            ) {
                return;
            }
            match (
                classify_kind_ref(&comparison.left, select, kinded),
                classify_kind_ref(&comparison.right, select, kinded),
            ) {
                (KindColumnRef::Kind, _) => push_asks(KindTest::Exact, &comparison.right, found),
                (KindColumnRef::Other, KindColumnRef::Kind) => {
                    push_asks(KindTest::Exact, &comparison.left, found);
                }
                (KindColumnRef::Other, KindColumnRef::Other) => {}
            }
        }
        PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
            if classify_kind_ref(&pair.left, select, kinded) == KindColumnRef::Kind {
                push_asks(KindTest::Exact, &pair.right, found);
            }
        }
        PlanExpression::Call(call) => {
            if !matches!(
                call.function,
                Function::GlobAny | Function::StartsWith | Function::EndsWith | Function::Matches
            ) {
                return;
            }
            if let [value, pattern] = call.arguments.as_slice()
                && classify_kind_ref(value, select, kinded) == KindColumnRef::Kind
            {
                push_asks(KindTest::Pattern(call.function), pattern, found);
            }
        }
        PlanExpression::And(pair) | PlanExpression::Or(pair) => {
            walk_expression(&pair.left, select, kinded, found);
            walk_expression(&pair.right, select, kinded, found);
        }
        PlanExpression::Not(inner) => walk_expression(inner, select, kinded, found),
        PlanExpression::Column(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(_)
        | PlanExpression::List(_) => {}
    }
}
