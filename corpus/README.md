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

The rest of the sample is fetched rather than committed. `manifest.json` lists 25
files picked at random (seed 7) out of the 500 `.HC` files in the mirror, each with
its size and SHA-256. `fetch.py` downloads them at the pinned commit and refuses a
file whose hash does not match:

```sh
python3 corpus/fetch.py            # writes into corpus/files/
python3 corpus/fetch.py --check    # verify what is already there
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

With those rules, all 25 sampled files lex with zero errors, 36,636 tokens in total.

```
$ holycpp corpus corpus/files
lexed 25/25 files, 36636 tokens, 0 failed
```
