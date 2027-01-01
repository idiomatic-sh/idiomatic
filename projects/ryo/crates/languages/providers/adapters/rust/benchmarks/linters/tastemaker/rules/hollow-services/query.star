QUERY = query(
    select.glob(["**/composition.rs", "composition.rs"]).ast("struct").has(field("name", "name", text = "Services")).no(child("record-field-list").has(child("record-field")), child("tuple-field-list").has(child("tuple-field"))),
)
