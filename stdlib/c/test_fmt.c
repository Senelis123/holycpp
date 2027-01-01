/* The C twin of tests/test_fmt.HC: printf does the formatting, so the oracle is libc and not
 * this lane's arithmetic. Every line is the label and the bytes, the same as the HolyC++
 * test prints, and diff has to find them identical. */
#include <stdio.h>
#include <string.h>

static char buf[64];

static void check(const char *label, const char *want)
{
    printf("%s [%s]\n", label, buf);
    if (strcmp(buf, want) != 0)
        printf("FAIL %s: wanted [%s]\n", label, want);
}

/* Base 36 is the one printf cannot spell, so it is written out here the long way. */
static void base36(unsigned long long v)
{
    const char *digits = "0123456789abcdefghijklmnopqrstuvwxyz";
    char tmp[64];
    int n = 0, i = 0;
    if (v == 0)
        tmp[n++] = '0';
    while (v != 0) {
        tmp[n++] = digits[v % 36];
        v /= 36;
    }
    while (n > 0)
        buf[i++] = tmp[--n];
    buf[i] = 0;
}

int main(void)
{
    snprintf(buf, sizeof buf, "%lld", 0LL);
    check("i64 0 b10", "0");
    snprintf(buf, sizeof buf, "%lld", 42LL);
    check("i64 42 b10", "42");
    snprintf(buf, sizeof buf, "%lld", -42LL);
    check("i64 -42 b10", "-42");
    snprintf(buf, sizeof buf, "%lld", 9223372036854775807LL);
    check("i64 max b10", "9223372036854775807");
    snprintf(buf, sizeof buf, "%lld", -9223372036854775807LL);
    check("i64 -max b10", "-9223372036854775807");
    snprintf(buf, sizeof buf, "%llx", 255ULL);
    check("i64 255 b16", "ff");
    snprintf(buf, sizeof buf, "%llo", 255ULL);
    check("i64 255 b8", "377");
    snprintf(buf, sizeof buf, "%b", 255U);
    check("i64 255 b2", "11111111");
    base36(1234567890ULL);
    check("i64 1234567890 b36", "kf12oi");
    snprintf(buf, sizeof buf, "%llu", 18446744073709551615ULL);
    check("u64 max b10", "18446744073709551615");
    snprintf(buf, sizeof buf, "%llx", 18446744073709551615ULL);
    check("u64 max b16", "ffffffffffffffff");
    snprintf(buf, sizeof buf, "%llx", 0ULL);
    check("u64 0 b16", "0");
    snprintf(buf, sizeof buf, "%05lld", 42LL);
    check("pad 42 w5 b10", "00042");
    snprintf(buf, sizeof buf, "%05lld", -42LL);
    check("pad -42 w5 b10", "-0042");
    snprintf(buf, sizeof buf, "%02lld", 42LL);
    check("pad 42 w2 b10", "42");
    snprintf(buf, sizeof buf, "%5lld", 42LL);
    check("align 42 w5 right", "   42");
    snprintf(buf, sizeof buf, "%-5lld", 42LL);
    check("align 42 w5 left", "42   ");
    snprintf(buf, sizeof buf, "%5lld", 12345LL);
    check("align 12345 w5 right", "12345");
    snprintf(buf, sizeof buf, "%4lld", -7LL);
    check("align -7 w4 right", "  -7");
    return 0;
}
