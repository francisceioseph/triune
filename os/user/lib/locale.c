/* locale.c: the one locale, C, whose text is UTF-8 (ADR-0096). */
#include <langinfo.h>
#include <limits.h>
#include <locale.h>
#include <string.h>

char *setlocale(int category, const char *name) {
    static const char *const names[] = {"", "C", "POSIX", "C.UTF-8", "C.utf8"};
    if (category < LC_CTYPE || category > LC_ALL)
        return NULL;
    if (name == NULL)
        return "C";
    for (int i = 0; i < 5; i++) {
        if (strcmp(names[i], name) == 0)
            return "C";
    }
    return NULL;
}

struct lconv *localeconv(void) {
    static struct lconv none = {
        ".", "", "", "", "", "", "", "", "", "",
        CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX,
        CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX,
    };
    return &none;
}

char *nl_langinfo(nl_item item) {
    static const char *const texts[] = {
        "UTF-8", ".", "", "-", "%a %b %e %H:%M:%S %Y", "%m/%d/%y", "%H:%M:%S", "%I:%M:%S %p",
        "AM", "PM", "^[yY]", "^[nN]",
    };
    static const char *const names[] = {
        "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday",
        "Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat",
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    };
    if (item >= 0 && item <= NOEXPR)
        return (char *)texts[item];
    return item >= DAY_1 && item <= ABMON_12 ? (char *)names[item - DAY_1] : "";
}
