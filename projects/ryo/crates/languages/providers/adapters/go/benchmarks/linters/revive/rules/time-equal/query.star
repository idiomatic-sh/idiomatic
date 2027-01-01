load("go/revive/revive-directives.star", "suppress")

TIME_CTORS = [
    "time.Now",
    "time.Date",
    "time.Unix",
    "time.UnixMilli",
    "time.UnixMicro",
]
TIME_CTOR_FIELDS = [
    "Now",
    "Date",
    "Unix",
    "UnixMilli",
    "UnixMicro",
]

QUERY = query(
    [
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("left", "identifier").has(declaration("parameter-declaration").has(field("type", "qualified-type", qualified_name = "time.Time").has(field("name", "type-identifier", text = "Time"))))),
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("left", "identifier").has(declaration("var-spec").has(field("type", "qualified-type", qualified_name = "time.Time").has(field("name", "type-identifier", text = "Time"))))),
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("left", "identifier").has(declaration("short-var-declaration").has(field("right", "expression-list").has(child("call-expression").has(field("function", "selector-expression", qualified_name = TIME_CTORS).has(field("field", "field-identifier", text = TIME_CTOR_FIELDS))))))),
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("left", "call-expression").has(field("function", "selector-expression", qualified_name = TIME_CTORS).has(field("field", "field-identifier", text = TIME_CTOR_FIELDS)))),
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("right", "identifier").has(declaration("parameter-declaration").has(field("type", "qualified-type", qualified_name = "time.Time").has(field("name", "type-identifier", text = "Time"))))),
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("right", "identifier").has(declaration("var-spec").has(field("type", "qualified-type", qualified_name = "time.Time").has(field("name", "type-identifier", text = "Time"))))),
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("right", "identifier").has(declaration("short-var-declaration").has(field("right", "expression-list").has(child("call-expression").has(field("function", "selector-expression", qualified_name = TIME_CTORS).has(field("field", "field-identifier", text = TIME_CTOR_FIELDS))))))),
        select.ast("binary-expression", tag = ["eql", "neq"]).has(field("right", "call-expression").has(field("function", "selector-expression", qualified_name = TIME_CTORS).has(field("field", "field-identifier", text = TIME_CTOR_FIELDS)))),
    ],
    suppress = suppress(["time-equal"]),
)
