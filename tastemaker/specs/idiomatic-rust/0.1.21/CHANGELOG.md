# idiomatic-rust 0.1.21

A checked UTF-8 decoder may share an empty representation from its own constants module. The service must bind the result of decoding, assert success and match that result in order in the same block. Ordinary text and unused or unchecked fallback values still produce findings.
