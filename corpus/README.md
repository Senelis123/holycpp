# Corpus

Real HolyC, from TempleOS, used as the thing the compiler is measured against.

TempleOS is public domain: Terry A. Davis wrote all of it and released it as such.
The files here are copied byte for byte from the `cia-foundation/TempleOS` mirror and
are never edited. Editing the corpus to make the compiler pass would defeat the point
of having one.

## What is in the repository and what is fetched

`files/` holds five files, chosen because they are pure ASCII and between them cover
the awkward cases: a `#help_index` directive continued across lines with a trailing
backslash, and ordinary HolyC declarations.

The rest of the sample is fetched rather than committed. `manifest.json` lists 100
files picked at random (seed 7) out of the `.HC` and `.HH` files in the mirror, each
with its size and SHA-256. `sample.py` makes that choice reproducible and extends it:
nobody picks the files by hand, so nobody can quietly drop the ones the compiler finds
hard. `fetch.py` downloads them at the pinned commit and refuses a
file whose hash does not match:

```sh
python3 corpus/fetch.py            # writes into corpus/files/
python3 corpus/fetch.py --check    # verify what is already there
python3 corpus/sample.py --add 75  # extend the sample, seed 7, hashes pinned
```

The reason the whole sample is not committed is dull and honest: eight of those files
are not valid UTF-8, because TempleOS source is CP437, and some carry binary sprite
data after the code. Committing them through a text-based editor corrupts exactly the
bytes that make them interesting.

## Why it matters

The lexer was written first and believed itself correct until it met these files. Nine
of the first twenty-five failed. Three rules came out of that, and none of them was
guessable:

1. TempleOS source is CP437, not UTF-8. `.HC` and `.HH` decode as CP437; `.HCP` and
   `.HCPP` must be UTF-8 and are an error otherwise.
2. A backslash at the end of a line continues it, which is how `#help_index` is written.
3. A legacy file ends at its first NUL byte, because some `.HC` files carry binary
   sprite data after the code and the game's loader stops there.

## Where it stands

The first 25 files in the sample were the ones the front end was built against, and
they lex and parse with zero errors: 406 top-level items and 4,894 statements.

The sample was then grown to 100 files without touching the parser first, which is the
honest way to find out what the parser actually covers:

```
$ holycpp corpus corpus/files
lexed 99/99 files, 136584 tokens, 0 failed
parsed 99/99 files, 1486 items, 18045 statements, 0 failed
checked 99/99 files, 649 functions, 44 classes, 448 calls, 714 members, 10217 unresolved names, 0 failed
```

All 99 files in the sample now lex, parse and type-check. One decision is already made and it moved
the number: `match`, `throw` and `const` are contextual keywords, not reserved words,
because TempleOS uses all three as ordinary names (`I64 match=1`, `U0 throw(I64 ch)`,
`s.const=10000`) and old code compiling unchanged wins over keyword purity. The parser
accepts a keyword wherever a field name can appear for the same reason.

The semantic pass is deliberately quiet about names it has never seen: a TempleOS file is
a fragment, and `#include` brings in names this compiler does not expand yet. The 10,217
unresolved names above are that gap, counted rather than hidden. What it does check is
what the file itself proves: a call to a function defined here with the wrong number of
arguments (defaults and varargs respected), a field a class defined here does not have,
`break` or `case` in the wrong place, two definitions of one function. Both real finds so
far were mine, not TempleOS's: a varargs signature the parser had dropped, and an
anonymous union whose fields the class did not inherit.

The last three parse failures were one bug, and it is worth naming because it is the kind that
hides: the parser recorded every name it saw in type position as a type definition, so
one mis-parse made that name a type for the rest of the file, and a later `i=0;` read as
a declaration. Only `typedef`, `class` and `enum` register a name now, and a regression
test holds the TempleOS line that found it (`while (*buf=*st++)`).

`expected.txt` lists the files the front end is known to handle. The test runs over
that list, so it is a regression guard rather than a claim about the whole sample: a
file that is not on it stays visible in the command's output instead of being quietly
excluded.

## What a fresh clone should see

Before `fetch.py` runs, `files/` holds the five committed files, and the same two commands
print this on a clean build:

```
$ holycpp corpus corpus/files
lexed 5/5 files, 6627 tokens, 0 failed
parsed 5/5 files, 85 items, 944 statements, 0 failed
checked 5/5 files, 53 functions, 0 classes, 19 calls, 0 members, 530 unresolved names, 0 failed
compiled 1/5 files to x86-64, 4 refused (682 unsupported constructs)

$ holycpp files corpus/files
5 files read, 5 parsed, 5 type-checked, 1 compiled to assembly
```

The four refusals are the host-name gap the top-level README counts (`TEXT_COLS`, `argc`,
`TEXT_ROWS`, `argv`), not a regression in these files: they are TempleOS programs that expect
the kernel's globals to be there. Everything the front end owns - lex, parse, type-check -
is zero failures on all five.
