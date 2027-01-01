load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "selector-expression")
    msg = child(["interpreted-string-literal", "raw-string-literal"])
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = ["New", "Errorf"])), field("arguments", "argument-list").has(msg.first())).has(fn.qualified_name.is_(["errors.New", "fmt.Errorf", "github.com/pkg/errors.New", "github.com/pkg/errors.Errorf"]), msg.string_decoded.matches(r"[.!:\n]$")).emit(msg)

QUERY = query(
    arm0(),
    suppress = suppress(["error-strings"]),
)
