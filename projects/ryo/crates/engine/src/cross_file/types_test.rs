//! Unit tests for public `cross_file` value types and conversions.

use super::types::{
    ClosedRule, CrossFilePartial, PartialPlace, ProjectAuthority, ProjectReach, ProjectRoot,
    RequestDependencies, RequestFile, RequestUnread, ShardCount, ShardOrdinal,
};
use crate::rule_budget::types::BudgetCheck;
use crate::scan::types::RowKeeping;

use crate::scan::concepts::outcomes::types::PartialRelation;
use crate::scan::errors::PartialCause;
use crate::scan::types::{BindingPlace, PartialRead};
use crate::scan::types::{FileBytes, RequestPlace};
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_relations::{
    cells::types::FileId, description::types::RelationName, row_writer::types::Missing,
};
use ryo_table::table::types::Count;
use std::path::Path;

#[test]
fn shard_newtypes_round_trip() {
    let ordinal = ShardOrdinal::from(3_u32);
    let count = ShardCount::from(8_u32);
    assert_eq!(u32::from(ordinal), 3_u32);
    assert_eq!(u32::from(count), 8_u32);
    assert!(ShardOrdinal::from(0_u32) < ordinal);
    assert!(ShardCount::from(1_u32) < count);
}

#[test]
fn authority_root_reach_and_budget_variants() {
    let disk = ProjectAuthority::Disk(Path::new("/repo"));
    assert_ne!(disk, ProjectAuthority::Given);

    let refused = ProjectRoot::Refused(ToolMessage::from("missing root".to_owned()));
    assert_ne!(refused, ProjectRoot::Usable);

    assert_ne!(ProjectReach::PerFile, ProjectReach::WholeProject);
    assert_ne!(BudgetCheck::Fits, BudgetCheck::Exceeds);
}

#[test]
fn request_file_closed_rule_and_partial_structures() {
    let rule = ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(2_u32),
        rows: RowKeeping::OnePerKey,
    };
    assert_eq!(rule.rows, RowKeeping::OnePerKey);

    let read = RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        bytes: FileBytes::from(&b"hello"[..]),
    };
    let unread = RequestFile::Unread {
        file: FileId::from(1_u32),
        refused: Refused {
            path: FilePath::from("b.txt".to_owned()),
            reason: ToolMessage::from("denied".to_owned()),
        },
    };
    let absent = RequestFile::Absent {
        file: FileId::from(2_u32),
        path: SourcePath::from("c.txt"),
    };
    let disk = RequestFile::OnDisk {
        file: FileId::from(3_u32),
        path: SourcePath::from("d.txt"),
    };
    for (request, id, name) in [
        (&read, 0_u32, "a.txt"),
        (&unread, 1_u32, "b.txt"),
        (&absent, 2_u32, "c.txt"),
        (&disk, 3_u32, "d.txt"),
    ] {
        assert_eq!(request.as_ref(), &FileId::from(id));
        assert_eq!(SourcePath::from(request).as_ref(), name);
    }
    assert_ne!(read, unread);
    assert_ne!(unread, absent);

    let partial = CrossFilePartial {
        at: PartialPlace::File(FilePath::from("c.txt".to_owned())),
        read: PartialRead {
            relation: PartialRelation::Named(RelationName::from("custom".to_owned())),
            cause: PartialCause::from("incomplete".to_owned()),
            lacking: Missing::Any,
        },
    };
    assert_ne!(partial.at, PartialPlace::Repository);

    let deps = RequestDependencies {
        request: RequestPlace::from(0_u32),
        consulted: Vec::new(),
        observed: Vec::new(),
    };
    let req_unread = RequestUnread {
        request: RequestPlace::from(0_u32),
        files: Box::new([]),
    };
    assert_eq!(deps.request, req_unread.request);
}
