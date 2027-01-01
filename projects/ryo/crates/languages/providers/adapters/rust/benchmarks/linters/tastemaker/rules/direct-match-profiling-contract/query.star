QUERY = query(
    [
        select.glob(["**/direct_match/interface.rs", "src/direct_match/interface.rs"]).ast("source-file").no(child("trait").has(field("name", "name", text = "DirectMatchServicePort"), child("assoc-item-list").has(child("fn").has(field("name", "name", text = "execute_profiled"), field("param-list", "param-list").has(contains("ident", text = "ExecutionProfile")))))),
        select.glob(["**/direct_match/schema/profile.rs", "src/direct_match/schema/profile.rs"]).ast("source-file").no(contains("struct").has(field("name", "name", text = "ProgramProfile"))),
        select.glob(["**/direct_match/schema/profile.rs", "src/direct_match/schema/profile.rs"]).ast("source-file").no(contains("struct").has(field("name", "name", text = "ExecutionProfile"))),
        select.glob(["**/direct_match/schema/profile.rs", "src/direct_match/schema/profile.rs"]).ast("source-file").no(contains("struct").has(field("name", "name", text = "WalkBreakdown"))),
        select.glob(["**/direct_match/schema/profile.rs", "src/direct_match/schema/profile.rs"]).ast("source-file").no(contains("struct").has(field("name", "name", text = "MatcherBreakdown"))),
        select.glob(["**/direct_match/**/*.rs", "src/direct_match/**/*.rs"]).ast("dyn-kw"),
    ],
)
