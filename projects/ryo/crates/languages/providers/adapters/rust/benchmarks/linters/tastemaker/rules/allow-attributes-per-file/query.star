QUERY = query(select.ast("source-file").count(contains("attr", decoration_target = "allow"), gt(2)))
