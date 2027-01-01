# Brew Script: language reference (v1)

This file is the specification. When the code and this file disagree, one of the
two has a bug.

## A taste

```
recipe ibu(alpha, grams, liters, utilization) {
  serve alpha * grams * utilization * 10 / liters
}

pour bitterness = ibu(12, 30, 20, 0.23)

taste (bitterness > 40) {
  cheers("This is an IPA")
} otherwise {
  cheers("It needs more hops")
}
```

## Keywords

| Brew Script | Meaning elsewhere |
|---|---|
| `pour x = 1` | declare a variable |
| `recipe f(a, b) { }` | define a function |
| `serve value` | return |
| `taste` / `otherwise` | if / else |
| `ferment` | while |
| `fresh` / `stale` | true / false |
| `empty` | null |
| `and`, `or`, `not` | logical operators |

## Grammar

```
program    = { statement }
statement  = pour | recipe | taste | ferment | serve | block | assignment | expression
pour       = "pour" NAME "=" expression
recipe     = "recipe" NAME "(" [ NAME { "," NAME } ] ")" block
taste      = "taste" expression block { "otherwise" "taste" expression block }
             [ "otherwise" block ]
ferment    = "ferment" expression block
serve      = "serve" [ expression ]
assignment = NAME "=" expression
block      = "{" { statement } "}"
```

A comma is also allowed after the last item of a list, of the arguments or of the
parameters. The name in an assignment can be inside parentheses.

Expressions, from the loosest to the tightest binding:

| Level | Operators |
|---|---|
| 1 | `or` |
| 2 | `and` |
| 3 | `==` `!=` |
| 4 | `<` `<=` `>` `>=` |
| 5 | `+` `-` |
| 6 | `*` `/` `%` |
| 7 | `-x` `not x` |
| 8 | call `f(x)`, index `list[0]` |

Binary operators associate to the left.

- **One statement per line.** A newline ends a statement, except inside `( )` and
  `[ ]`, and after a binary operator, `=` or a comma. There is no semicolon.
  `otherwise` may start on the line after the `}`.
- **Comments** start with `//` and run to the end of the line.
- **Names** are letters, digits and `_`, and do not start with a digit.
- **Numbers** are `12` or `0.23`. Neither `.5` nor `5.` is valid.
- **Text** goes between double quotes, on one line, with the escapes `\n`, `\t`,
  `\"` and `\\`.

## Values

| Kind | Notes |
|---|---|
| `number` | 64-bit floating point. A result that is not finite is an error, and so is dividing by zero. |
| `text` | Unicode, immutable. Size and indexes count characters, not bytes. |
| `boolean` | `fresh` or `stale` |
| `empty` | The absence of a value |
| `list` | `[1, "two", fresh]`. Immutable: every operation returns a new list. |
| `recipe` | Functions are values and capture the scope where they are defined. |

## Semantics

- **No implicit conversions.** `"IBU: " + 40` is an error: write `"IBU: " + text(40)`.
- `+` adds numbers, and joins two texts or two lists.
- `<`, `<=`, `>` and `>=` compare two numbers or two texts.
- `==` works on any two values. Values of different kinds are never equal. Lists are
  equal when their items are; recipes only when they are the same recipe.
- **Conditions must be booleans.** `taste 1 { }` is an error, there is no truthiness.
- `and` and `or` stop at the first operand that decides the result.
- **Scopes are lexical.** Every block opens one. `pour` on a name that already exists
  in the same scope replaces it; in an inner scope it shadows the outer one.
- Assigning to a name that was never poured is an error.
- A recipe that ends without `serve` returns `empty`. `serve` outside a recipe is an
  error, reported before the program starts.
- A name refers to the closest enclosing scope where it was already poured at that
  moment. A recipe can therefore use names that its block pours after defining it.
- Calling a recipe with the wrong number of arguments is an error.
- List and text indexes start at 0. An index that is negative, fractional or out of
  range is an error.

## Built-in recipes

| Recipe | Result |
|---|---|
| `cheers(a, b, ...)` | Prints its arguments separated by a space, then a newline |
| `text(value)` | The value as text |
| `number(text)` | The number written in the text, or `empty` if it is not one |
| `round(number, digits)` | The number rounded to 0-15 decimal digits |
| `size(value)` | Items in a list, or characters in a text |
| `add(list, item)` | A new list with the item at the end |
| `kind(value)` | The name of the kind, as in the table above |

They are ordinary global names, so a program can replace them: after `pour size = 5`,
`size` is a number.

## Limits

Each of these is a readable error, not a crash:

- 200 levels of nesting in the source code, and separately 200 levels inside a single
  expression, where each operator of a chain such as `a + b + c` counts as a level;
- 10,000 nested evaluations at run time, which means a few thousand recursive calls;
- 1,000 lists inside one another;
- 10,000,000 bytes of text plus list items in a single value, at every depth. A list
  that contains the same list twice counts it twice.

Known weaknesses of v1:

- Memory is reference counted and there is no cycle collector. A recipe defined inside a
  block and that uses its own name, or two that use each other, keep each other alive:
  that memory comes back only when the program ends.
- The limit on size is per value: a program that keeps many large values can still use
  all the memory.

## Interactive mode

Without a file, `brewscript` reads statements one at a time and shows the value of
expressions. Two differences from a program in a file:

- a block ends at its `}`, so `otherwise` must be on that same line;
- two blank lines in a row abandon a block that is not finished yet.

Lines are numbered from the start of the session.

Left out on purpose: classes, modules, maps, static types, a compiler, a package
manager, `break` and `continue`.
