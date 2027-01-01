load("go/revive/revive-directives.star", "suppress")

INT_TYPES = [
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
]

def arm0():
    fn = field("function", "identifier")
    return select.ast("call-expression").has(fn, field("arguments", "argument-list").has(child("int-literal")).count(child(), 1)).has(fn.text.is_("string"), fn.binding_state.is_("builtin"))

def arm1():
    fn = field("function", "identifier")
    return select.ast("call-expression").has(fn, field("arguments", "argument-list").has(child("identifier").has(declaration("var-spec").has(field("type", "type-identifier", text = INT_TYPES)))).count(child(), 1)).has(fn.text.is_("string"), fn.binding_state.is_("builtin"))

def arm2():
    fn = field("function", "identifier")
    return select.ast("call-expression").has(fn, field("arguments", "argument-list").has(child("identifier").has(declaration("const-spec").has(field("type", "type-identifier", text = INT_TYPES)))).count(child(), 1)).has(fn.text.is_("string"), fn.binding_state.is_("builtin"))

def arm3():
    fn = field("function", "identifier")
    return select.ast("call-expression").has(fn, field("arguments", "argument-list").has(child("identifier").has(declaration("parameter-declaration").has(field("type", "type-identifier", text = INT_TYPES)))).count(child(), 1)).has(fn.text.is_("string"), fn.binding_state.is_("builtin"))

def arm4():
    fn = field("function", "identifier")
    return select.ast("call-expression").has(fn, field("arguments", "argument-list").has(child("identifier").has(declaration("short-var-declaration").has(field("right", "expression-list").has(child("int-literal"))))).count(child(), 1)).has(fn.text.is_("string"), fn.binding_state.is_("builtin"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["string-of-int"]),
)
