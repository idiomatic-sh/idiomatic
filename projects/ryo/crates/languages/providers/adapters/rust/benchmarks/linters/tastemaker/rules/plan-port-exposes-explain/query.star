QUERY = query(
    select.glob(["**/pattern_plan/interface.rs", "src/pattern_plan/interface.rs"]).ast("source-file").no(child("trait").has(field("name", "name", text = "PatternPlanServicePort"), child("assoc-item-list").has(child("fn").has(field("name", "name", text = "explain"), field("ret-type", "ret-type").has(contains("ident", text = "PlanProfile")))))),
)
