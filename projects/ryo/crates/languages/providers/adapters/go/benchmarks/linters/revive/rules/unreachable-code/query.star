load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    [
        select.ast(["return-statement", "break-statement", "continue-statement", "goto-statement"]).has(parent("statement-list").has(parent("block")), before(not_("labeled-statement")).first()),
        select.ast("expression-statement").has(child("call-expression").has(field("function", "selector-expression", qualified_name = ["os.Exit", "log.Fatal", "log.Fatalf", "log.Fatalln"]).has(field("field", "field-identifier", text = ["Exit", "Fatal", "Fatalf", "Fatalln"]))), parent("statement-list").has(parent("block")), before(not_("labeled-statement")).first()),
    ],
    suppress = suppress(["unreachable-code"]),
)
