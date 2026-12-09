# QW Cheat Sheet (for beginners)

QW reads like Python. Blocks end with `end`. Run a file with `qw run file.qw`.

## 1. Your first program

```qw
say "Hello, world!"
```

- `say` prints a line of text.
- Text in `"quotes"` is a **string**.

## 2. Variables

```qw
var name = "Ann"
var age = 12
var height = 1.6
var is_ok = true
```

- `var` creates a variable. Change it later with `age = 13`.
- `const` creates a value that cannot be reassigned: `const MAX = 100`. You may write the type:
  `const MAX: int = 100` (a mismatched type is an error).
- Whole numbers are `int`, decimals are `float`, text is `str`, and `true`/`false` are booleans.

## 2b. Types are checked for you

QW checks your types before the program runs, so a mistake is reported against your line of
code instead of failing deep inside the compiler:

```text
var x = 1
x = x + "a"        # Error: Strict mode violation: dynamic 'QwValue' fallback was triggered.
```

Containers can say what goes in them:

```qw
var names: list[str] = []
var ages: dict[str, int] = {}
```

If you would rather let values change type freely, run with `--relaxed`; the check is on by
default. It is always safe to leave it on: a program that passes it produces no surprises.

## 3. Put values inside text

```qw
say "Hi {name}, you are {age}."
say "Next year: {age + 1}"
```

Anything inside `{ }` in a string is calculated and inserted.

## 4. Reading input from the user

```qw
var answer = input("What is your name? ")
say "Hello {answer}"
```

- `input(prompt)` shows the prompt and returns what the user typed, as text.
- To use it as a number, wrap it with `num(...)`:

```qw
var n = num(input("Enter a number: "))
say "Double is {n * 2}"
```

## 5. Math

| Operator | Meaning        |
|----------|----------------|
| `+`      | add            |
| `-`      | subtract       |
| `*`      | multiply       |
| `/`      | divide         |

```qw
say 7 / 2          # 3.5 (/ always gives a decimal)
say 7 // 2         # 3 (// floors: -7 // 2 is -4)
```

Divide by `0.0` is a bad idea. Check first (see the calculator below).

## 6. Decisions: `if`

```qw
var score = 70
if score >= 90
    say "A"
else if score >= 70
    say "B"
else
    say "Keep trying"
end
```

- Only **one** `end` closes the whole `if`.
- Comparisons: `==`, `!=`, `<`, `>`, `<=`, `>=`.
- Combine conditions with `and`, `or`, and `not`.

## 7. Repeating: `while`

```qw
var count = 0
while count < 3
    say "count = {count}"
    count = count + 1
end
```

## 8. Repeating: `for`

```qw
for i in 0..5
    say "i = {i}"        # 0, 1, 2, 3, 4
end

var fruits = ["apple", "pear"]
for f in fruits
    say "I like {f}"
end
```

`0..5` goes from 0 up to but not including 5.

## 9. Lists

```qw
var nums = [10, 20, 30]
say nums[0]        # 10
say len(nums)      # 3
```

Lists start at index `0`.

## 10. Functions

```qw
fn add(a: int, b: int) -> int
    return a + b
end

say add(2, 3)      # 5
```

- Parameters need types (`a: int`).
- `-> int` is the return type.

## 11. Helpful built-ins

| Function      | What it does                         |
|---------------|--------------------------------------|
| `say x`       | print                                |
| `input(text)` | ask the user, returns text           |
| `num(x)`      | turn text into a number              |
| `len(x)`      | length of a string or list           |
| `split(s, " ")` | split text into a list of pieces   |
| `trim(s)`     | remove spaces at both ends           |
| `upper(s)`    | convert to UPPERCASE                 |
| `lower(s)`    | convert to lowercase                 |

## 12. Example: a calculator

This is `examples/calculator.qw`. Type a sum like `12 + 5`, or `q` to quit.

```qw
say "=== QW Calculator ==="

var running = true
while running
    var line = input("> ")
    if line == "q"
        running = false
    else
        var parts = split(trim(line), " ")
        if len(parts) != 3
            say "Please use the form:  number operator number"
        else
            var a = num(parts[0])
            var op = parts[1]
            var b = num(parts[2])
            if op == "+"
                say "= {a + b}"
            else if op == "-"
                say "= {a - b}"
            else if op == "*"
                say "= {a * b}"
            else if op == "/"
                if b == 0.0
                    say "Cannot divide by zero"
                else
                    say "= {a / b}"
                end
            else
                say "Unknown operator: {op}"
            end
        end
    end
end
say "Bye!"
```

Run it with `qw run examples/calculator.qw`.

## 13. Common mistakes

- **Forgetting `end`**: every `if`, `while`, `for`, and `fn` needs one.
- **Using `elsif`**: works, but `else if` is the form used in these docs.
- **Using `print`**: write `say`.
- **Text vs number**: `input` returns text, so wrap it in `num(...)` before doing math.

## 14. Standard library

Import a library, then call its functions with the module name in front:

```qw
import std.num
import std.text
import std.list
import std.time

say num.is_prime(97)            # true
say text.repeat_str("ab", 3)    # ababab
var xs: list[int] = [4, 9, 2]
say list.sum_of(xs)             # 15
```

- `std.num`: is_even, is_odd, abs_int, max2, min2, clamp, gcd, is_prime, factorial, fib, sign, lcm
- `std.text`: repeat_str, is_blank, pad_left, pad_right, reverse, count_char, index_of, is_palindrome, count_words
- `std.time`: UTC only. parse("YYYY-MM-DD HH:mm:ss") -> timestamp, add_days, days_between; format(ts, pattern) with YYYY MM DD HH mm ss dddd; year, month, day, hour, minute, second, weekday (0=Sunday), weekday_name, is_leap, human_duration. Example: `time.format(time_now_sec(), "YYYY-MM-DD")`
- `std.list`: sum_of, max_of, min_of, reverse, has, index_of, take, drop, sort (lists of int). String lists: reverse_str, has_str, index_of_str, sort_str

## 15. Your own files (modules)

Put a file next to your program, for example `mathx.qw`, and import it by name:

```qw
import mathx          # loads mathx.qw
import lib.helpers    # loads lib/helpers.qw

say mathx.double(4)
say helpers.greet("Ana")
say helpers.count     # a top-level var in helpers.qw
helpers.count = 9
```

- The name you call with is the last part of the import (`lib.helpers` is called `helpers`).
- Files are also found in a `modules/` folder.
- Functions in an imported file can be called with the module name in front.
