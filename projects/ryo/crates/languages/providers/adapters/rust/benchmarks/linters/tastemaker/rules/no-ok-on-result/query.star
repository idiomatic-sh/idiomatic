def arm0(branch):
    p = select.ast("path")
    base = p.has(field("segment", "path-segment").has(field("name-ref", "name-ref", text = ["ok", "r#ok"]))).no(parent("path"))
    if branch == 0:
        return base.has(p.qualified_name.is_(["Result::ok", "core::result::Result::ok", "std::result::Result::ok"]))
    else:
        return base.has(p.qualified_name.ends_with("::Result::ok"))

def arm1():
    root_pat = field("pat", ["tuple-struct-pat", "record-pat"])
    return select.ast("let-stmt").has(root_pat.has(field("path", "path").has(field("segment", "path-segment").has(field("name-ref", "name-ref", text = "Ok")))), field("let-else", "let-else").has(contains(["continue-expr", "break-expr"]).no(ancestor(["for-expr", "while-expr", "loop-expr", "fn", "closure-expr"]).has(ancestor(["let-else", "if-expr"]))))).emit(root_pat)

def arm2():
    root_pat = field("pat", ["tuple-struct-pat", "record-pat"])
    return select.ast("let-stmt").has(root_pat.has(field("path", "path").has(field("segment", "path-segment").has(field("name-ref", "name-ref", text = "Ok")))), field("let-else", "let-else").has(contains("return-expr").no(child("call-expr").has(child("path-expr", qualified_name = ["Err", "Result::Err", "core::result::Result::Err", "std::result::Result::Err"]))))).emit(root_pat)

QUERY = query(
    [select.ast("method-call-expr").has(field("name-ref", "name-ref", text = ["ok", "r#ok"]), field("arg-list", "arg-list").no(field("args")))] + [arm0(branch) for branch in range(2)] + [select.ast("path").has(field("segment", "path-segment").has(field("name-ref", "name-ref", text = ["ok", "r#ok"])), field("qualifier", "path").has(field("segment", "path-segment").has(child("type-anchor").has(child("path-type", qualified_name = ["Result", "core::result::Result", "std::result::Result"]))))).no(parent("path")), arm1(), arm2()],
)
