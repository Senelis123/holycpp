// `&&` and `||` are branches, not arithmetic: the right side is not evaluated when
// the left one already decides the answer. Evaluating both ran whatever side effect
// it carried - `0 && (n=5)` left n at 5 - which is a wrong answer with no error to
// show for it.
I64 main()
{
  I64 n=0;
  I64 m=0;
  if (0 && (n=5))
    n=9;
  if (1 || (m=5))
    m+=42;
  return n+m;
}
