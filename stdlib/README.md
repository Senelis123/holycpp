# stdlib

The HolyC++ standard library, written in HolyC++ itself. One include:

```c
#include "std.HC"
```

```sh
holycpp build app.HC --include ../stdlib > app.s && gcc -no-pie app.s -o app
```

What is here and why, how the tests are checked against gcc, and what is not written
yet: `docs/stdlib-lane.md`.

- `run.sh` builds and runs every test under `tests/`, expecting exit code 42.
- `verify.sh` runs each test beside its plain-C twin under `c/` and compares the output
  line for line.
