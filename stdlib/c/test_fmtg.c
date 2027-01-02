/* The C twin of tests/test_fmtg.HC: printf's "%.*g" is the oracle. */
#include <stdio.h>
#include <string.h>

static char buf[64];

static void check(const char *label, const char *want)
{
    printf("%s [%s]\n", label, buf);
    if (strcmp(buf, want) != 0)
        printf("FAIL %s: wanted [%s]\n", label, want);
}

static void fmt(double v, int precision)
{
    snprintf(buf, sizeof buf, "%.*g", precision, v);
}

int main(void)
{
    fmt(3.14159, 6);
    check("g 3.14159 p6", "3.14159");
    fmt(0.0001234, 3);
    check("g 0.0001234 p3", "0.000123");
    fmt(1234567.0, 6);
    check("g 1234567 p6", "1.23457e+06");
    fmt(1234.5, 3);
    check("g 1234.5 p3", "1.23e+03");
    fmt(100.0, 6);
    check("g 100 p6", "100");
    fmt(0.0, 6);
    check("g 0.0 p6", "0");
    fmt(-0.0, 6);
    check("g -0.0 p6", "-0");
    fmt(0.0001, 2);
    check("g 0.0001 p2", "0.0001");
    fmt(1e-300, 4);
    check("g 1e-300 p4", "1e-300");
    fmt(123456789.0, 3);
    check("g 123456789 p3", "1.23e+08");
    fmt(1.7976931348623157e308, 17);
    check("g dblmax p17", "1.7976931348623157e+308");
    return 0;
}
