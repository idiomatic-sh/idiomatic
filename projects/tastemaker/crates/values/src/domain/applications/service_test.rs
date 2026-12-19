//! The `applications` service's cases, on values alone: which files are settled again.

use crate::cases::{Case, CaseName, Expect, Word, run};

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// A file with a template's contract, whose rule findings are what they were, when it is settled again.
    ReusableWithAContract,
}

type Input = Question;
/// What the row said, empty when it said what was expected.
type Value = String;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("a_placed_file_requires_matching_contract_inputs_as_well_as_rule_findings"),
    word: Word::Succeeds,
    input: || Question::ReusableWithAContract,
    expect: Expect::Value(String::new()),
}];

/// A file `a.toml` with the same findings as when it was last settled, and a file `b.toml` likewise: only `a.toml` has a template.
fn reusable_with_a_contract() -> Value {
    use super::service::{reusable_paths, track_contracts};
    use crate::domain::applications::types::{Judged, Plan};
    use crate::domain::contracts::types::{
        Contract, RenderedContent, RowKey, RowNode, SyntaxKind, TemplateIdentity, WrittenValue,
    };
    use crate::domain::definitions::types::Exactness;
    use crate::domain::findings::types::Fingerprint;
    use crate::domain::paths::types::RepoPath;
    use std::collections::BTreeMap;
    let (placed, loose) = (RepoPath("a.toml".into()), RepoPath("b.toml".into()));
    let plan = Plan {
        contracts: vec![Contract {
            target: placed.clone(),
            rendered: RepoPath("rendered/a.toml".into()),
            text: RenderedContent("key = 1\n".into()),
            identity: TemplateIdentity("p/t".into()),
            exact: Exactness::Contains,
        }],
        ..Plan::default()
    };
    let had: BTreeMap<RepoPath, Fingerprint> = [
        (placed.clone(), Fingerprint(1)),
        (loose.clone(), Fingerprint(2)),
    ]
    .into_iter()
    .collect();
    // The template's rows are answered, so the comparison reads rows alone and no text of the target.
    let row = |syntax| crate::domain::contracts::types::DataRow {
        syntax,
        id: RowNode::default(),
        owner: RowNode::default(),
        key: RowKey::default(),
        kind: SyntaxKind::default(),
        text: WrittenValue::default(),
        span: crate::domain::contracts::types::RowPlace::Unplaced,
    };
    let judged = Judged {
        data: [
            (
                RepoPath("rendered/a.toml".into()),
                vec![row(crate::domain::contracts::types::Syntax::Entries)],
            ),
            (placed.clone(), Vec::new()),
        ]
        .into_iter()
        .collect(),
        ..Judged::default()
    };
    let reusable = reusable_paths(&plan, &judged, &had, &had, &[]);
    let tracked = |current: &Judged| {
        let mut incoming = had.clone();
        track_contracts(&plan, current, &mut incoming);
        incoming
    };
    let original = tracked(&judged);
    assert_ne!(original[&placed], had[&placed]);
    assert_eq!(original[&loose], had[&loose]);
    for path in [&placed, &plan.contracts[0].rendered] {
        let mut changed = judged.clone();
        changed
            .data
            .entry(path.clone())
            .or_default()
            .push(row(crate::domain::contracts::types::Syntax::Mappings));
        assert_ne!(tracked(&changed)[&placed], original[&placed]);
        let mut missing = judged.clone();
        assert!(missing.unread.insert(path.clone()));
        assert_ne!(tracked(&missing)[&placed], original[&placed]);
        let mut dropped = judged.clone();
        assert!(dropped.dropped.insert(path.clone()));
        assert_ne!(tracked(&dropped)[&placed], original[&placed]);
    }
    let mut other = judged.clone();
    assert!(other.unread.insert(loose.clone()));
    assert_eq!(tracked(&other), original);
    if reusable.contains(&loose) && !reusable.contains(&placed) {
        String::new()
    } else {
        format!("reusable: {reusable:?}")
    }
}

fn subject(question: Input) -> Value {
    match question {
        Question::ReusableWithAContract => reusable_with_a_contract(),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
