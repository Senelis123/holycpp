// A global that holds an address. Two silent wrong answers lived here: a global
// pointer used as a value was taken as its own address (`*pg` returned the pointer),
// and an index into an array of pointers stepped one byte instead of eight, so
// `names[1]` landed inside `names[0]`. The initialiser is an address too - a string
// literal, `&g`, or a function's name. The same program built with gcc exits 237.
U8 *names[3]={"one","two","three"};
I64 g=5;
I64 *pg=&g;
I64 Twice(I64 x){ return x*2; }
I64 (*fn)(I64)=Twice;

I64 main()
{
  return names[0][0]+names[1][1]+*pg+fn(1);
}
