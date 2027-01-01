# Brew Script on one page

- `pour x = 1` declares a variable, `x = 2` changes it.
- `recipe f(a, b) { serve a + b }` defines a function; `serve` returns a value.
- `taste condition { } otherwise taste condition { } otherwise { }` is if / else if / else.
- `ferment condition { }` is the only loop (while). There is no `for`, `break` or
  `continue`.
- `fresh` / `stale` are true / false, `empty` is null. Logic: `and`, `or`, `not`.
- One statement per line, no semicolons. Comments start with `//`.
- Conditions must be booleans: there is no truthiness.
- Nothing converts by itself: write `"IBU: " + text(40)`.
- Text uses double quotes only, without interpolation.
- Lists are `[1, "two", fresh]`, indexed from 0, and never change: `add(list, item)` and
  `+` return a new list, so write `beers = add(beers, item)`. There are no maps or
  classes.
- Built-in recipes, and there are no others:
  - `cheers(a, b, ...)` prints its arguments separated by spaces
  - `text(value)`, `number(text)` convert; `number` gives `empty` if it cannot
  - `round(number, digits)`, `size(list or text)`, `add(list, item)`, `kind(value)`

```
recipe total(numbers) {
  pour sum = 0
  pour i = 0
  ferment i < size(numbers) {
    sum = sum + numbers[i]
    i = i + 1
  }
  serve sum
}

cheers("Total:", total([1, 2, 3]))
```
