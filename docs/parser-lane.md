# The front-end lane: parser and checker

This is the working record of the lane that owns `parser.rs`, `sema.rs` and the
tests that hold them. The backend lane keeps its own notes; `README.md` is where a
measured result goes once it is worth the whole project knowing, and this file is
where the numbers are kept while they are still being chased.

Rule for both lanes: a number here was measured with the command printed beside it,
on the 507-file TempleOS mirror (`corpus/sample.py` lists the whole tree, `fetch.py`
pins what is committed). Nothing is claimed that was not run.

## The baseline this lane measures against

```sh
git clone https://github.com/cia-foundation/TempleOS     # or the 507 .HC/.HH files
cargo build --release
./target/release/holycpp files <mirror>
```

2027-01-01, before this lane's first change:

```
507 files read, 507 parsed, 507 type-checked, 359 compiled to assembly
```

So the front end sees every file: no file is lost to the parser or the checker. The
148 files that do not reach assembler are backend refusals, and the list of them is
the backend lane's work. What the front end still owes is different: it parses a
shape and quietly drops part of it, which no count of parsed files can show.

## 2027-01-01: a function pointer's signature survives the parser

`F64 dadd(F64,F64); F64 (*dp)(F64,F64)=dadd; dp(7,1.25)` answers 1.25 where gcc
answers 8.25. The cause was here: the parser read the declarator `(*dp)`, then found
the end of the signature by counting parentheses and threw the parameter list away.
A call through a pointer therefore had no parameter types, and an argument written
as an `I64` reached an `F64` parameter unconverted.

What changed: both places that parse a function-pointer declarator (a declaration
and a parameter) now parse the signature with `parse_params` and keep it.

Measured:

- 112 function-pointer signatures in 25 of the 507 corpus files, counted by parsing
  every file and summing `program.fn_sigs.len()`.
- The corpus does not move: `507 read, 507 parsed, 507 type-checked, 359 compiled`,
  the same four numbers as before the change. Replacing the parenthesis count with a
  real parse could have refused signatures the count used to skip; it refuses none.
- Tests: 205 before, 210 after. The five new ones are in `tests/parser.rs` and cover
  a declaration, a parameter, a pointer-and-varargs signature, two pointers in one
  statement, and a plain pointer that must not answer a signature.

Where the signature lives: `ast::FnSigs`, a table on `ast::Program`, keyed by the
span the parser gives the pointer type. That span is the `(` of the pointer's own
declarator, which is unique, so `F64 (*a)(F64), (*b)(I64);` keeps two signatures
instead of one overwriting the other.

It is not a field on `ast::Type`, which is the shape it wants to be, because `Type`
is built in twenty-four places inside `codegen.rs` and every one of them would have
to name the new field. The backend lane is writing that file in parallel and a
commit that rewrites twenty-four of its lines is a collision, not a change. Moving
the table onto `Type` is mechanical once the two lanes converge, and this note is
the reminder.

One line of `codegen.rs` did change: `&Program { items: Vec::new() }` became
`&Program::default()`, because a `Program` literal cannot leave a field unnamed. No
logic in that file was touched.

Still open in this area:

- `I64 (*Pick())(I64)`, a function that returns a function pointer, still drops the
  trailing signature: that declarator returns before the signature is read. Nothing
  in the corpus calls through such a return value, so it is not measured as a bug
  yet, only as a gap.
- A call through a pointer is not type-checked against its signature either; `sema`
  counts arguments against a function's declared parameters, not a pointer's.
