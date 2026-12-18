# service-takes-instruments

## 0.1.3

Check the Instruments bound on the supplied input, including a selected Parts field or a locally constrained associated type. Owned and borrowed parameters can use descriptive names. Check free constructors and methods against bundles in their own module. Exclude test-only constructors.

Recognize a borrowed instrument parameter when its generic has an Instruments bound on the same implementation.

## 0.1.2

Drop legacy hardcoded `*LintPorts<E>` and `*ValidatePorts<I>` strings from direct kit parameter matching.

## 0.1.1

Allow Form B `*Parts<E>` constructor structs (including struct-pattern destructuring parameters `fn new(WorkParts { ... }: WorkParts<E>) -> Self`) when the `*Parts` struct declared in the same file holds an `I`, `K`, or `*::Instruments` collaborator field.

## 0.1.0

Initial version.
