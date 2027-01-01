load("go/revive/revive-directives.star", "suppress")

BASIC_TYPES = [
    "bool",
    "byte",
    "complex64",
    "complex128",
    "float32",
    "float64",
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "rune",
    "string",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
]

def arm0():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child(["interpreted-string-literal", "raw-string-literal", "int-literal", "float-literal", "rune-literal", "imaginary-literal", "true", "false"])
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

def arm1():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child("type-conversion-expression")
    t = field("type", "type-identifier")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key.has(t)).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), t.text.is_(BASIC_TYPES), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

def arm2():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child("identifier")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key.has(declaration("var-spec").has(field("type", "type-identifier", text = BASIC_TYPES)))).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

def arm3():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child("identifier")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key.has(declaration("var-spec").has(field("value", "expression-list").has(child(["interpreted-string-literal", "raw-string-literal", "int-literal", "float-literal", "rune-literal", "imaginary-literal", "true", "false"]))))).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

def arm4():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child("identifier")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key.has(declaration("const-spec").has(field("type", "type-identifier", text = BASIC_TYPES)))).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

def arm5():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child("identifier")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key.has(declaration("const-spec").has(field("value", "expression-list").has(child(["interpreted-string-literal", "raw-string-literal", "int-literal", "float-literal", "rune-literal", "imaginary-literal", "true", "false"]))))).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

def arm6():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child("identifier")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key.has(declaration("short-var-declaration").has(field("right", "expression-list").has(child(["interpreted-string-literal", "raw-string-literal", "int-literal", "float-literal", "rune-literal", "imaginary-literal", "true", "false"]))))).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

def arm7():
    fn = field("function", "selector-expression")
    a0 = child()
    a2 = child()
    key = child("identifier")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "WithValue")), field("arguments", "argument-list").has(a0.first(), a2.last(), key.has(declaration("parameter-declaration").has(field("type", "type-identifier", text = BASIC_TYPES)))).count(child(), 3)).has(fn.qualified_name.is_("context.WithValue"), key.start.is_(gt(a0.start)), key.start.is_(lt(a2.start)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
    ],
    suppress = suppress(["context-keys-type"]),
)
