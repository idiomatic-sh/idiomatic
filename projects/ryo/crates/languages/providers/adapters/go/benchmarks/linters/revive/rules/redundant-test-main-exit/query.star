load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "selector-expression")
    recv = field("operand", "identifier")
    param = field("name", "identifier")
    return select.glob(["*_test.go", "**/*_test.go"]).ast("call-expression").has(fn.has(field("field", "field-identifier", text = "Exit")), field("arguments", "argument-list").has(child("call-expression").has(field("function", "selector-expression").has(recv, field("field", "field-identifier", text = "Run"))).first()).count(child(), 1), ancestor("function-declaration").has(field("name", "identifier", text = "TestMain"), field("parameters", "parameter-list").has(child("parameter-declaration").has(param, field("type", "pointer-type").has(child("qualified-type", qualified_name = "testing.M").has(field("name", "type-identifier", text = "M")).first())).first()).count(child(), 1))).has(fn.qualified_name.is_("os.Exit"), recv.text.is_(param.text))

QUERY = query(
    arm0(),
    suppress = suppress(["redundant-test-main-exit"]),
)
