load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "selector-expression")
    s = child(["interpreted-string-literal", "raw-string-literal"])
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = ["Sprintf", "Printf", "Errorf"])), field("arguments", "argument-list").has(s).count(child(), 1)).has(fn.qualified_name.is_(["fmt.Sprintf", "fmt.Printf", "fmt.Errorf"]), s.string_decoded.matches(not_(r"%"))).emit(fn)

def arm1():
    fn = field("function", "selector-expression")
    s = child(["interpreted-string-literal", "raw-string-literal"])
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "Fprintf")), field("arguments", "argument-list").has(s.last()).count(child(), 2)).has(fn.qualified_name.is_("fmt.Fprintf"), s.string_decoded.matches(not_(r"%"))).emit(fn)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["unnecessary-format"]),
)
