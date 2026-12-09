//! Acceptance and refusal proofs for `TryFrom<GlobSchema> for Glob`.

use super::super::errors::PathGlobsError;
use super::super::types::{Glob, GlobSchema};

#[test]
fn valid_glob_schemas_convert_to_glob() {
    for pattern in ["src/**/*.rs", "*.py", "a/b/c.ts", "{src,tests}/*.rs"] {
        let schema = GlobSchema::from(String::from(pattern));
        let glob = Glob::try_from(schema).expect("valid glob schema converts");
        assert_eq!(glob.as_ref(), pattern);
        assert_eq!(glob.to_string(), pattern);
    }
}

#[test]
fn malformed_glob_schemas_are_refused() {
    for invalid in ["[unclosed", "{a,b", "src/[z-a].rs"] {
        let schema = GlobSchema::from(String::from(invalid));
        let refused = Glob::try_from(schema.clone()).expect_err("malformed glob must fail");
        match refused {
            PathGlobsError::BadGlob { glob, reason } => {
                assert_eq!(glob, schema);
                assert!(
                    !reason.as_ref().is_empty(),
                    "refusal must retain parser explanation"
                );
                let rendered = PathGlobsError::BadGlob { glob, reason }.to_string();
                assert!(
                    rendered.contains(invalid),
                    "Display must include offending glob"
                );
            }
        }
    }
}
