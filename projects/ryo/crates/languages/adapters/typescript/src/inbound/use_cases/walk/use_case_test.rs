//! Unit tests for the `walk` use case over fake ports.

use super::fixtures::fake_walk;
use super::use_case::TypeScriptScratch;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::walk::interface::WalkUseCase as _;
use ryo_language::{
    ByteSlice, Count, FactSource, FieldRequest, FileFacts, FileId, FileTree, FileVisit,
    LanguageNaming, NoteRequest, ProjectUse, Recognition, RelationNeeds, SourcePath, WalkError,
    WalkRequest, writer,
};

/// Case inputs exercised against the `walk` use case.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Checks `recognizes` on `path`.
    Recognizes(&'static str),
    /// Checks `uses_project` returns `ProjectUse::Ignores`.
    UsesProject,
    /// Attempts to walk an unowned path, expecting `WalkError::Declined`.
    WalkDeclined(&'static str),
}

/// Case input.
type Input = Given;
/// Case outcome on success.
type Value = Recognition;
/// Case error on refusal.
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("typescript_extension_is_recognized"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/index.ts"),
        expect: Expect::Value(Recognition::Reads),
    },
    Case {
        name: CaseName("tsx_extension_is_recognized"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/App.tsx"),
        expect: Expect::Value(Recognition::Reads),
    },
    Case {
        name: CaseName("javascript_extension_is_recognized"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/legacy.js"),
        expect: Expect::Value(Recognition::Reads),
    },
    Case {
        name: CaseName("unowned_extension_is_declined"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/main.rs"),
        expect: Expect::Value(Recognition::Declines),
    },
    Case {
        name: CaseName("typescript_walk_ignores_project"),
        word: Word::Succeeds,
        input: || Given::UsesProject,
        expect: Expect::Value(Recognition::Reads),
    },
    Case {
        name: CaseName("walking_unowned_extension_is_refused"),
        word: Word::Refuses,
        input: || Given::WalkDeclined("src/main.rs"),
        expect: Expect::Error(WalkError::Unsupported),
    },
];

/// No-op visitor for refusal checks.
struct DiscardVisit;

impl FileVisit for DiscardVisit {
    fn visit<F>(&mut self, _facts: FileFacts<'_, F>)
    where
        F: FactSource,
    {
    }
}

/// Runs one `walk` use-case row.
fn subject(given: Input) -> Result<Value, Failure> {
    let walk = fake_walk();
    match given {
        Given::Recognizes(path) => {
            Ok(walk.recognizes(SourcePath::from(path), LanguageNaming::Detected))
        }
        Given::UsesProject => {
            assert_eq!(walk.uses_project(), ProjectUse::Ignores);
            Ok(Recognition::Reads)
        }
        Given::WalkDeclined(path) => {
            let mut tree = FileTree::default();
            let mut tree_writer = writer(&mut tree, Count::from(1_usize));
            let mut scratch = TypeScriptScratch::default();
            let request = WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"fn main() {}".as_slice()),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Unwanted,
            };
            walk.walk(
                request,
                RelationNeeds(&[]),
                &mut tree_writer,
                &mut scratch,
                &mut DiscardVisit,
            )?;
            Ok(Recognition::Reads)
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
