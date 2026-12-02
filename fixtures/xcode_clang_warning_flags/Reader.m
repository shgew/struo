#include "Reader.h"
#include <SignalKit/SignalKit.h>

static const char *read_signal(int unused_parameter) {
    int unused_variable;
    return signal_label();
}

const char *read_signal_label(void) {
    return read_signal(0);
}
