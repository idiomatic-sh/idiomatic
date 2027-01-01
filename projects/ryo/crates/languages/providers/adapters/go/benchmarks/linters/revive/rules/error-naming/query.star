load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    [
        select.ast("var-spec").has(field("name", "identifier", starts_with = not_(["Err", "err"]), text = not_("_")), field("value", "expression-list").has(child("call-expression").has(field("function", "selector-expression", qualified_name = ["errors.New", "fmt.Errorf", "github.com/pkg/errors.New", "github.com/pkg/errors.Errorf"]).has(field("field", "field-identifier", text = ["New", "Errorf"])))), parent("var-declaration").has(parent("source-file"))),
        select.ast("var-spec").has(field("name", "identifier", starts_with = not_(["Err", "err"]), text = not_("_")), field("value", "expression-list").has(child("call-expression").has(field("function", "selector-expression", qualified_name = ["errors.New", "fmt.Errorf", "github.com/pkg/errors.New", "github.com/pkg/errors.Errorf"]).has(field("field", "field-identifier", text = ["New", "Errorf"])))), parent("var-spec-list").has(parent("var-declaration").has(parent("source-file")))),
    ],
    suppress = suppress(["error-naming"]),
)
