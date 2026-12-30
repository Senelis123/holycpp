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
lexed 97/99 files, 133389 tokens, 2 failed
parsed 82/99 files, 1523 items, 17650 statements, 15 failed
```

So 82 of 99 files become a syntax tree and 17 do not yet. The failures are not
mysterious and they are the next work: an empty character constant (`''`), an array
literal in an expression, an initializer list of bare names, and three words this
language reserves as keywords while TempleOS uses them as ordinary identifiers: `match`,
`throw` and `const`. Those three are a real decision about the dialect rather than a
bug to paper over, and the numbers above are what the repository reports until they
change.

`expected.txt` lists the files the front end is known to handle. The test runs over
that list, so it is a regression guard rather than a claim about the whole sample: a
file that is not on it stays visible in the command's output instead of being quietly
excluded.
