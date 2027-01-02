/* The C twin of tests/test_fmtexp.HC: printf's "%.*e" is the oracle for the exponent form. */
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
    snprintf(buf, sizeof buf, "%.*e", places, v);
}

int main(void)
{
    fmt(3.14159, 2);
    check("exp 3.14159 p2", "3.14e+00");
    fmt(1234.5678, 3);
    check("exp 1234.5678 p3", "1.235e+03");
    fmt(0.000123, 2);
    check("exp 0.000123 p2", "1.23e-04");
    fmt(9.999, 2);
    check("exp 9.999 p2", "1.00e+01");
    fmt(0.0, 3);
    check("exp 0.0 p3", "0.000e+00");
    fmt(-0.0, 2);
    check("exp -0.0 p2", "-0.00e+00");
    fmt(-2.5e-7, 1);
    check("exp -2.5e-7 p1", "-2.5e-07");
    fmt(1e-30, 2);
    check("exp 1e-30 p2", "1.00e-30");
    fmt(1e30, 2);
    check("exp 1e30 p2", "1.00e+30");
    fmt(6.02214076e23, 4);
    check("exp avogadro p4", "6.0221e+23");
    return 0;
}
