//! The types of the `fields` concept: plain data, public fields and derives, with no constructor and no inherent impl. A field is the role
//! of an element under its parent, in the words of TypeScript-ESTree: the name of the property of the parent node that holds the child
//! (`@typescript-eslint/visitor-keys`), in kebab case. One closed list, each name once, `None` first: the number `0` is the role of an
//! edge that has none.

use ryo_language::FieldCode;

/// The role of an element under its parent.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Field {
    /// The edge has no role: a token, or a child the TypeScript-ESTree node holds in no property.
    #[default]
    None,
    /// `alternate`: the branch taken when the test fails, `c` of `a ? b : c` and the `else` of an `if`.
    Alternate,
    /// `argument`: what an operator, a statement or an element applies to, `x` of `return x`, `-x`, `...x`.
    Argument,
    /// `arguments`: the arguments of a call, `a` and `b` of `f(a, b)`.
    Arguments,
    /// `attributes`: the import attributes of a module declaration, or the attributes of a JSX element.
    Attributes,
    /// `block`: the block a `try` runs.
    Block,
    /// `body`: the body of a declaration, a function, a loop or a block.
    Body,
    /// `callee`: what a call or a `new` calls, `f` of `f(x)`.
    Callee,
    /// `cases`: the `case` and `default` clauses of a `switch`.
    Cases,
    /// `checkType`: the type a conditional type tests, `T` of `T extends U ? X : Y`.
    CheckType,
    /// `children`: the children of a JSX element or fragment.
    Children,
    /// `closingElement`: the closing tag of a JSX element.
    ClosingElement,
    /// `closingFragment`: the closing `</>` of a JSX fragment.
    ClosingFragment,
    /// `consequent`: the branch taken when the test holds, and the statements of a `case`.
    Consequent,
    /// `constraint`: the bound of a type parameter or of the key of a mapped type, `U` of `T extends U`.
    Constraint,
    /// `declaration`: the declaration an export declares.
    Declaration,
    /// `declarations`: the declarators of a variable declaration.
    Declarations,
    /// `decorators`: the decorators of a class, a member or a parameter.
    Decorators,
    /// `default`: the default of a type parameter, `U` of `T = U`.
    Default,
    /// `discriminant`: the value a `switch` compares.
    Discriminant,
    /// `elementType`: the type of the elements of an array type or of a named tuple member.
    ElementType,
    /// `elementTypes`: the types of the elements of a tuple type.
    ElementTypes,
    /// `elements`: the elements of an array or of an array pattern.
    Elements,
    /// `exported`: the name an export gives.
    Exported,
    /// `exprName`: the expression a `typeof` type queries.
    ExprName,
    /// `expression`: the expression a statement, a wrapper or a decorator holds.
    Expression,
    /// `expressions`: the expressions of a sequence or the substitutions of a template literal.
    Expressions,
    /// `extends`: the heritage clauses of an interface.
    Extends,
    /// `extendsType`: the type a conditional type tests against, `U` of `T extends U ? X : Y`.
    ExtendsType,
    /// `falseType`: the type of a conditional type when its test fails.
    FalseType,
    /// `finalizer`: the `finally` block of a `try`.
    Finalizer,
    /// `handler`: the `catch` clause of a `try`.
    Handler,
    /// `id`: the name a declaration binds.
    Id,
    /// `implements`: the interfaces a class implements.
    Implements,
    /// `imported`: the name an import specifier takes from the module.
    Imported,
    /// `indexType`: the index of an indexed access type, `K` of `T[K]`.
    IndexType,
    /// `init`: the initializer of a declarator, or the first clause of a `for`.
    Init,
    /// `initializer`: the value an enum member is given.
    Initializer,
    /// `key`: the key of a property, a member or an import attribute.
    Key,
    /// `label`: the label of a labeled statement, a `break` or a `continue`, or of a named tuple member.
    Label,
    /// `left`: the left operand of a binary, logical or assignment expression, or the binding of a `for-in` or `for-of`.
    Left,
    /// `literal`: the literal a literal type writes.
    Literal,
    /// `local`: the name a specifier binds in the module that writes it.
    Local,
    /// `members`: the members of an enum body or of a type literal.
    Members,
    /// `meta`: the `import` or `new` of a meta property.
    Meta,
    /// `moduleReference`: what an `import x =` declaration refers to.
    ModuleReference,
    /// `name`: the name of a JSX element or attribute, or of a type parameter.
    Name,
    /// `nameType`: the `as` clause of a mapped type.
    NameType,
    /// `namespace`: the namespace of a JSX namespaced name.
    Namespace,
    /// `object`: the object a member expression reads, or a `with` statement opens.
    Object,
    /// `objectType`: the type an indexed access type indexes, `T` of `T[K]`.
    ObjectType,
    /// `openingElement`: the opening tag of a JSX element.
    OpeningElement,
    /// `openingFragment`: the opening `<>` of a JSX fragment.
    OpeningFragment,
    /// `operator`: the token that spells the operator of a unary, update, binary, logical or assignment expression.
    Operator,
    /// `options`: the options of an import expression or of an import type.
    Options,
    /// `param`: the binding of a `catch` clause.
    Param,
    /// `parameter`: the parameter a parameter property declares.
    Parameter,
    /// `parameterName`: the parameter a type predicate is about, `x` of `x is T`.
    ParameterName,
    /// `parameters`: the parameters of an index signature.
    Parameters,
    /// `params`: the parameters of a function or a signature, or of a type parameter list.
    Params,
    /// `properties`: the properties of an object or of an object pattern.
    Properties,
    /// `property`: the property a member expression reads.
    Property,
    /// `qualifier`: the name an import type reads from the module, `B` of `import("a").B`.
    Qualifier,
    /// `quasi`: the template of a tagged template.
    Quasi,
    /// `quasis`: the text parts of a template literal.
    Quasis,
    /// `returnType`: the annotation of what a function or a signature returns.
    ReturnType,
    /// `right`: the right operand of a binary, logical or assignment expression, or what a `for-in` or `for-of` iterates.
    Right,
    /// `source`: the module specifier of an import or export declaration, an import expression or an import type.
    Source,
    /// `specifiers`: the specifiers of an import or export declaration.
    Specifiers,
    /// `superClass`: the class a class extends.
    SuperClass,
    /// `superTypeArguments`: the type arguments of the class a class extends.
    SuperTypeArguments,
    /// `tag`: the function a tagged template calls.
    Tag,
    /// `test`: the condition of a conditional, an `if`, a loop or a `case`.
    Test,
    /// `trueType`: the type of a conditional type when its test holds.
    TrueType,
    /// `typeAnnotation`: the type annotation of a binding, a member or a signature, and the type a type node wraps.
    TypeAnnotation,
    /// `typeArguments`: the type arguments of a call, a type reference, a heritage clause or a JSX element.
    TypeArguments,
    /// `typeName`: the name a type reference names.
    TypeName,
    /// `typeParameter`: the type parameter an `infer` type declares.
    TypeParameter,
    /// `typeParameters`: the type parameters of a declaration, a function or a signature.
    TypeParameters,
    /// `types`: the members of a union or an intersection type, or the substitutions of a template literal type.
    Types,
    /// `update`: the last clause of a `for`.
    Update,
    /// `value`: the value of a property, a member, an import attribute or a JSX attribute.
    Value,
}

/// Generates an exhaustive `Field -> FieldCode` mapping using typed `u16` literals.
macro_rules! field_codes {
    ($value:expr; $($variant:ident => $code:expr,)*) => {
        match $value {
            $(Field::$variant => FieldCode($code),)*
        }
    };
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        field_codes!(field;
            None => 0_u16,
            Alternate => 1_u16,
            Argument => 2_u16,
            Arguments => 3_u16,
            Attributes => 4_u16,
            Block => 5_u16,
            Body => 6_u16,
            Callee => 7_u16,
            Cases => 8_u16,
            CheckType => 9_u16,
            Children => 10_u16,
            ClosingElement => 11_u16,
            ClosingFragment => 12_u16,
            Consequent => 13_u16,
            Constraint => 14_u16,
            Declaration => 15_u16,
            Declarations => 16_u16,
            Decorators => 17_u16,
            Default => 18_u16,
            Discriminant => 19_u16,
            ElementType => 20_u16,
            ElementTypes => 21_u16,
            Elements => 22_u16,
            Exported => 23_u16,
            ExprName => 24_u16,
            Expression => 25_u16,
            Expressions => 26_u16,
            Extends => 27_u16,
            ExtendsType => 28_u16,
            FalseType => 29_u16,
            Finalizer => 30_u16,
            Handler => 31_u16,
            Id => 32_u16,
            Implements => 33_u16,
            Imported => 34_u16,
            IndexType => 35_u16,
            Init => 36_u16,
            Initializer => 37_u16,
            Key => 38_u16,
            Label => 39_u16,
            Left => 40_u16,
            Literal => 41_u16,
            Local => 42_u16,
            Members => 43_u16,
            Meta => 44_u16,
            ModuleReference => 45_u16,
            Name => 46_u16,
            NameType => 47_u16,
            Namespace => 48_u16,
            Object => 49_u16,
            ObjectType => 50_u16,
            OpeningElement => 51_u16,
            OpeningFragment => 52_u16,
            Operator => 53_u16,
            Options => 54_u16,
            Param => 55_u16,
            Parameter => 56_u16,
            ParameterName => 57_u16,
            Parameters => 58_u16,
            Params => 59_u16,
            Properties => 60_u16,
            Property => 61_u16,
            Qualifier => 62_u16,
            Quasi => 63_u16,
            Quasis => 64_u16,
            ReturnType => 65_u16,
            Right => 66_u16,
            Source => 67_u16,
            Specifiers => 68_u16,
            SuperClass => 69_u16,
            SuperTypeArguments => 70_u16,
            Tag => 71_u16,
            Test => 72_u16,
            TrueType => 73_u16,
            TypeAnnotation => 74_u16,
            TypeArguments => 75_u16,
            TypeName => 76_u16,
            TypeParameter => 77_u16,
            TypeParameters => 78_u16,
            Types => 79_u16,
            Update => 80_u16,
            Value => 81_u16,
        )
    }
}
