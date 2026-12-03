#include <dlfcn.h>
#include <stdio.h>

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    void *handle = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!handle) {
        fputs(dlerror(), stderr);
        return 2;
    }
    int (*value)(void) = dlsym(handle, argv[2]);
    if (!value) return 2;
    printf("%d\n", value());
    return 0;
}
