def arm0(branch):
    pt = select.glob(["src/**", "**/src/**"]).ast("path-type")
    nr = child("name-ref")
    base = pt.has(child("path").has(child("path-segment").has(nr)), nearest(["record-field", "tuple-field", "param-list", "ret-type", "type-alias", "block-expr"]).no(nearest("fn").has(parent("assoc-item-list").has(parent("impl").has(child("for-kw")))))).no(nearest("block-expr").no(nearest(["record-field", "tuple-field", "param-list", "ret-type", "type-alias"])))
    if branch == 0:
        return base.has(pt.qualified_name.is_("Option")).emit(nr)
    else:
        return base.has(pt.qualified_name.ends_with("::Option")).emit(nr)

def arm1(branch):
    pt = select.glob(["src/**", "**/src/**"]).ast("path-type")
    nr = child("name-ref")
    base = pt.has(child("path").has(child("path-segment").has(nr)), nearest("const").has(parent("assoc-item-list").has(parent("trait"))))
    if branch == 0:
        return base.has(pt.qualified_name.is_("Option")).emit(nr)
    else:
        return base.has(pt.qualified_name.ends_with("::Option")).emit(nr)

QUERY = query([arm0(branch) for branch in range(2)] + [arm1(branch) for branch in range(2)])
