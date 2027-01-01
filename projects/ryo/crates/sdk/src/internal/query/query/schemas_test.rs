//! Boundary schema validation tests for `QueryFilesSchema`.

use super::{QueryFilesSchema, QueryFilesSchemaError};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::public::query::types::{DiskFile, FileBytes, FilePath, Files, SourceFile};
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes as CoreBatchBytes, BatchFiles, BatchPath as CoreBatchPath, BatchRequest,
    DiskFileEntry, FileContextMeta, FileModulePath, ProfileRecording as CoreProfileRecording,
    SourceFile as CoreSourceFile,
};
use ryo_language::Flag;
use std::path::PathBuf;

type Input = QueryFilesSchema;
type Value = BatchFiles;
type Failure = QueryFilesSchemaError;

fn memory_schema(path: &str) -> QueryFilesSchema {
    QueryFilesSchema {
        pack: super::super::entry_test::compile_empty_pack(),
        files: Files::Memory(vec![SourceFile::from((
            FilePath::from(path),
            FileBytes(b"body".to_vec()),
        ))]),
        recording: CoreProfileRecording::Off,
    }
}

fn disk_schema(root: &str, paths: &[&str]) -> QueryFilesSchema {
    QueryFilesSchema {
        pack: super::super::entry_test::compile_empty_pack(),
        files: Files::Disk {
            root: PathBuf::from(root),
            files: paths.iter().map(|p| DiskFile::from(*p)).collect(),
            overrides: Vec::new(),
        },
        recording: CoreProfileRecording::Off,
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("valid_memory_batch"),
        word: Word::Succeeds,
        input: || memory_schema("src/sample.txt"),
        expect: Expect::Value(|| {
            BatchFiles::Memory(vec![CoreSourceFile {
                path: CoreBatchPath(String::from("src/sample.txt")),
                source: CoreBatchBytes(b"body".to_vec()),
                meta: FileContextMeta {
                    executable: Flag::Lowered,
                    readable: Flag::Raised,
                    module: FileModulePath(Box::from("")),
                },
            }])
        }),
    },
    Case {
        name: CaseName("valid_disk_batch"),
        word: Word::Succeeds,
        input: || disk_schema("/tmp/ryo-root", &["a.txt"]),
        expect: Expect::Value(|| BatchFiles::Disk {
            root: PathBuf::from("/tmp/ryo-root"),
            files: vec![DiskFileEntry {
                path: CoreBatchPath(String::from("a.txt")),
                module: FileModulePath(Box::from("")),
            }],
            overrides: Vec::new(),
        }),
    },
    Case {
        name: CaseName("empty_memory_batch"),
        word: Word::Refuses,
        input: || QueryFilesSchema {
            pack: super::super::entry_test::compile_empty_pack(),
            files: Files::Memory(Vec::new()),
            recording: CoreProfileRecording::Off,
        },
        expect: Expect::Error(|| QueryFilesSchemaError::EmptyFiles),
    },
    Case {
        name: CaseName("empty_disk_paths"),
        word: Word::Refuses,
        input: || disk_schema("/tmp/ryo-root", &[]),
        expect: Expect::Error(|| QueryFilesSchemaError::EmptyFiles),
    },
    Case {
        name: CaseName("blank_memory_path"),
        word: Word::Refuses,
        input: || memory_schema("   "),
        expect: Expect::Error(|| QueryFilesSchemaError::BlankPath),
    },
    Case {
        name: CaseName("blank_disk_root"),
        word: Word::Refuses,
        input: || disk_schema("", &["a.txt"]),
        expect: Expect::Error(|| QueryFilesSchemaError::BlankPath),
    },
    Case {
        name: CaseName("parent_traversal_disk_path"),
        word: Word::Refuses,
        input: || disk_schema("/tmp/ryo-root", &["../secret.txt"]),
        expect: Expect::Error(|| QueryFilesSchemaError::InvalidPath),
    },
    Case {
        name: CaseName("absolute_disk_path"),
        word: Word::Refuses,
        input: || disk_schema("/tmp/ryo-root", &["/etc/passwd"]),
        expect: Expect::Error(|| QueryFilesSchemaError::InvalidPath),
    },
    Case {
        name: CaseName("nul_byte_disk_path"),
        word: Word::Refuses,
        input: || disk_schema("/tmp/ryo-root", &["a\0b.txt"]),
        expect: Expect::Error(|| QueryFilesSchemaError::InvalidPath),
    },
    Case {
        name: CaseName("dot_only_disk_path"),
        word: Word::Refuses,
        input: || disk_schema("/tmp/ryo-root", &["."]),
        expect: Expect::Error(|| QueryFilesSchemaError::InvalidPath),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    BatchRequest::try_from(input).map(|req| req.files)
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    crate::cases::run(CASES, Word::Refuses, subject);
}
