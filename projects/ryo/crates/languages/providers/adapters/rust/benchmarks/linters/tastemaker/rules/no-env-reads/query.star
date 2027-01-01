def arm0():
    p = select.ast("path")
    return p.no(parent("path"), parent("path-expr").has(parent("call-expr").has(field("arg-list", "arg-list").has(child("literal", string_decoded = "PAGER"))))).has(p.qualified_name.is_(["std::env::var", "std::env::var_os", "std::env::vars", "std::env::vars_os", "env::var", "env::var_os", "env::vars", "env::vars_os", "option_env", "std::option_env", "core::option_env"]))

def arm1():
    p = child("path")
    return select.ast("use-tree").has(p.has(child("path-segment").has(child("name-ref").has(child("ident", text = ["var", "var_os", "vars", "vars_os"]))), child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "env")))))).emit(p)

def arm2():
    id = contains("ident", text = "option_env")
    return select.ast("macro-call").has(child("token-tree").has(id)).emit(id)

def arm3():
    id = child("ident", text = ["var_os", "vars_os"])
    return select.ast("macro-rules").has(contains("token-tree").has(id)).emit(id)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
)
