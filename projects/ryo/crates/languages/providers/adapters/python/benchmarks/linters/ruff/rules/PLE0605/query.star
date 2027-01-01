load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = select.ast("assign")
    t = field("targets", "name")
    return a.has(t, field("value").first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(t)

def arm1():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    return a.has(t, field("value").first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(t)

def arm2():
    a = select.ast("assign")
    t = field("targets", "name")
    wt = field("target", "name")
    return a.has(t, field("value", "named-expr").has(wt, field("value").first()).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(wt)

def arm3():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    wt = field("target", "name")
    return a.has(t, field("value", "named-expr").has(wt, field("value").first()).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(wt)

def arm4():
    a = select.ast("assign")
    t = field("targets", "name")
    return a.has(t, field("value", ["list", "tuple", "list-comp"]).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(t)

def arm5():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    return a.has(t, field("value", ["list", "tuple", "list-comp"]).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(t)

def arm6():
    a = select.ast("assign")
    t = field("targets", "name")
    v = field("value", "name")
    return a.has(t, v.first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), v.static_name.is_("__all__")).emit(t)

def arm7():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    v = field("value", "name")
    return a.has(t, v.first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), v.static_name.is_("__all__")).emit(t)

def arm8():
    a = select.ast("assign")
    t = field("targets", "name")
    v = field("value", "attribute")
    return a.has(t, v.first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), v.static_name.is_("__all__")).emit(t)

def arm9():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    v = field("value", "attribute")
    return a.has(t, v.first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), v.static_name.is_("__all__")).emit(t)

def arm10():
    a = select.ast("assign")
    t = field("targets", "name")
    f = field("func", ["name", "attribute"])
    return a.has(t, field("value", "call").has(f).no(child("call-arguments").has(child("keyword")), child("call-arguments").count(child(), gt(1))).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), f.qualified_name.is_(["builtins.list", "builtins.tuple"])).emit(t)

def arm11():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    f = field("func", ["name", "attribute"])
    return a.has(t, field("value", "call").has(f).no(child("call-arguments").has(child("keyword")), child("call-arguments").count(child(), gt(1))).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), f.qualified_name.is_(["builtins.list", "builtins.tuple"])).emit(t)

def arm12():
    a = select.ast("assign")
    t = field("targets", "name")
    b = field("value", "bin-op")
    return a.has(t, b.no(field("right", "bin-op")).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), b.op.is_("+")).emit(t)

def arm13():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    b = field("value", "bin-op")
    return a.has(t, b.no(field("right", "bin-op")).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__"), b.op.is_("+")).emit(t)

def arm14():
    a = select.ast("assign")
    t = field("targets", "name")
    return a.has(t, field("value", "named-expr").has(field("target", "name"), field("value", ["list", "tuple", "list-comp"]).first()).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(t)

def arm15():
    a = select.ast("assign")
    t = field("targets", "name")
    wt = field("target", "name")
    return a.has(t, field("value", "named-expr").has(wt, field("value", ["list", "tuple", "list-comp"]).first()).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(wt)

def arm16():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    return a.has(t, field("value", "named-expr").has(field("target", "name"), field("value", ["list", "tuple", "list-comp"]).first()).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(t)

def arm17():
    a = select.ast(["ann-assign", "aug-assign"])
    t = field("target", "name")
    wt = field("target", "name")
    return a.has(t, field("value", "named-expr").has(wt, field("value", ["list", "tuple", "list-comp"]).first()).first()).has(a.scope_id.is_(0), t.static_name.is_("__all__")).emit(wt)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
        arm13(),
        arm14(),
        arm15(),
        arm16(),
        arm17(),
    ],
    suppress = suppress(["PLE0605"]),
)
