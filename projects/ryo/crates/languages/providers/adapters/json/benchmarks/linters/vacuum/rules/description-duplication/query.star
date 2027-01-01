def arm0():
    dp = select.ast("member")
    v = field("value", "string", static_name = not_(""))
    return dp.has(v, ancestor("json-text").has(child("object").has(child("member", static_name = ["openapi", "swagger"])))).has(dp.static_name.is_(["description", "summary"]), prior_count_in_file(v.static_name).is_(gt(0))).emit(v)

QUERY = query(arm0())
