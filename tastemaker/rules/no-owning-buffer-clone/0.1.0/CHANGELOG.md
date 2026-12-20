# no-owning-buffer-clone

## 0.1.0

Check Clone derives and manual implementations on owning structs and enums, including qualified owners and trait aliases. Follow local wrapper fields and stop at shared, borrowed or channel handles. Recognize structured Copy derives, boxed arrays and mutable collections. Do not infer execution storage solely from string or hash map metadata. Skip test-only code. Resolve qualified local fields and manual Clone targets against their modules so sibling types with the same name stay independent.
