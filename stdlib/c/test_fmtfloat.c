/* The C twin of tests/test_fmtfloat.HC: printf's "%.*f" is the oracle, so the rounding rule
 * is libc's and not this lane's. Same labels, same lines. */
#include <stdio.h>
#include <string.h>

static char buf[64];

static void check(const char *label, const char *want)
{
    printf("%s [%s]\n", label, buf);
    if (strcmp(buf, want) != 0)
        printf("FAIL %s: wanted [%s]\n", label, want);
}

static void fmt(double v, int places)
{
    snprintf(buf, sizeof buf, "%.*f", places, v);
}

int main(void)
{
    fmt(3.14159, 2);
    check("f64 3.14159 p2", "3.14");
    fmt(-3.14159, 2);
    check("f64 -3.14159 p2", "-3.14");
    fmt(2.5, 0);
    check("f64 2.5 p0", "2");
    fmt(3.5, 0);
    check("f64 3.5 p0", "4");
    fmt(0.5, 0);
    check("f64 0.5 p0", "0");
    fmt(-2.5, 0);
    check("f64 -2.5 p0", "-2");
    fmt(-3.5, 0);
    check("f64 -3.5 p0", "-4");
    fmt(2.675, 2);
    check("f64 2.675 p2", "2.67");
    fmt(9.999, 2);
    check("f64 9.999 p2", "10.00");
    fmt(0.0, 3);
    check("f64 0.0 p3", "0.000");
    fmt(1.0, 0);
    check("f64 1.0 p0", "1");
    fmt(1234.5678, 3);
    check("f64 1234.5678 p3", "1234.568");
    fmt(-0.004, 2);
    check("f64 -0.004 p2", "-0.00");
    fmt(100.0, 1);
    check("f64 100.0 p1", "100.0");
    fmt(1e15, 2);
    check("f64 1e15 p2", "1000000000000000.00");
    return 0;
}
