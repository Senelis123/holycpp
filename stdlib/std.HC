// std.HC - the whole HolyC++ standard library in one include.
//
//   #include "std.HC"      with holycpp build ... --include <repo>/stdlib
//
// Each file is guarded, so including this and one of the modules underneath it is not
// an error. The order below is the dependency order: mem first, because everything
// allocates from it, and math and str before the containers that use them.
#ifndef HC_STD_HC
#define HC_STD_HC

#include "mem.HC"
#include "math.HC"
#include "str.HC"
#include "fmt.HC"
#include "bigint.HC"
#include "vec.HC"
#include "list.HC"
#include "sort.HC"
#include "map.HC"
#include "lex.HC"
#include "parse.HC"

#endif
