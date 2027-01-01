load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = select.ast("name")
    return t.has(parent("assign").has(field("targets", "name", start = t.start), field("value", ["list", "tuple", "set"]).has(field("elts", not_("constant")))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm1():
    t = select.ast("name")
    return t.has(parent("assign").has(field("targets", "name", start = t.start), field("value", ["list", "tuple", "set"]).has(field("elts", "constant").no(child("string-part")))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm2():
    t = select.ast("name")
    return t.has(parent(["ann-assign", "aug-assign"]).has(field("target", "name", start = t.start), field("value", ["list", "tuple", "set"]).has(field("elts", not_("constant")))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm3():
    t = select.ast("name")
    return t.has(parent(["ann-assign", "aug-assign"]).has(field("target", "name", start = t.start), field("value", ["list", "tuple", "set"]).has(field("elts", "constant").no(child("string-part")))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm4():
    t = select.ast("name")
    return t.has(parent("assign").has(field("targets", "name", start = t.start), field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.tuple"]), child("call-arguments").has(child(["list", "tuple", "set"]).has(field("elts", not_("constant"))).first()).count(child(), 1))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm5():
    t = select.ast("name")
    return t.has(parent("assign").has(field("targets", "name", start = t.start), field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.tuple"]), child("call-arguments").has(child(["list", "tuple", "set"]).has(field("elts", "constant").no(child("string-part"))).first()).count(child(), 1))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm6():
    t = select.ast("name")
    return t.has(parent(["ann-assign", "aug-assign"]).has(field("target", "name", start = t.start), field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.tuple"]), child("call-arguments").has(child(["list", "tuple", "set"]).has(field("elts", not_("constant"))).first()).count(child(), 1))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm7():
    t = select.ast("name")
    return t.has(parent(["ann-assign", "aug-assign"]).has(field("target", "name", start = t.start), field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.tuple"]), child("call-arguments").has(child(["list", "tuple", "set"]).has(field("elts", "constant").no(child("string-part"))).first()).count(child(), 1))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm8():
    t = select.ast("name")
    return t.has(parent("assign").has(field("targets", "name", start = t.start), field("value", "bin-op").has(contains(["list", "tuple", "set"], outside = ["call", "subscript", "attribute", "dict", "list-comp", "set-comp", "dict-comp", "generator-exp"]).has(parent("bin-op"), field("elts", not_("constant"))))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm9():
    t = select.ast("name")
    return t.has(parent("assign").has(field("targets", "name", start = t.start), field("value", "bin-op").has(contains(["list", "tuple", "set"], outside = ["call", "subscript", "attribute", "dict", "list-comp", "set-comp", "dict-comp", "generator-exp"]).has(parent("bin-op"), field("elts", "constant").no(child("string-part"))))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm10():
    t = select.ast("name")
    return t.has(parent(["ann-assign", "aug-assign"]).has(field("target", "name", start = t.start), field("value", "bin-op").has(contains(["list", "tuple", "set"], outside = ["call", "subscript", "attribute", "dict", "list-comp", "set-comp", "dict-comp", "generator-exp"]).has(parent("bin-op"), field("elts", not_("constant"))))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

def arm11():
    t = select.ast("name")
    return t.has(parent(["ann-assign", "aug-assign"]).has(field("target", "name", start = t.start), field("value", "bin-op").has(contains(["list", "tuple", "set"], outside = ["call", "subscript", "attribute", "dict", "list-comp", "set-comp", "dict-comp", "generator-exp"]).has(parent("bin-op"), field("elts", "constant").no(child("string-part"))))).no(ancestor(["class-def", "function-def", "async-function-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"]))).has(t.static_name.is_("__all__"))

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
        arm8(),
        arm9(),
        arm10(),
        arm11(),
    ],
    suppress = suppress(["PLE0604"]),
)
