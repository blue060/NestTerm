// Local macOS builds keep this signed executable unchanged across UI releases.
// No listener, no shell, no secrets in argv or the environment.
#include <Security/Security.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <sys/stat.h>
#include <sys/resource.h>

static bool caller_ok(void) {
    pid_t pid = getppid();
    struct stat in, out;
    if (pid <= 1 || fstat(0, &in) || fstat(1, &out) ||
        !S_ISFIFO(in.st_mode) || !S_ISFIFO(out.st_mode)) return false;
    SecRequirementRef req = NULL;
    SecCodeRef caller = NULL;
    CFNumberRef number = CFNumberCreate(NULL, kCFNumberIntType, &pid);
    const void *keys[] = {kSecGuestAttributePid};
    const void *values[] = {number};
    CFDictionaryRef attrs = CFDictionaryCreate(NULL, keys, values, 1,
        &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    bool ok = SecRequirementCreateWithString(
        CFSTR("identifier \"dev.termnest.client\" and certificate leaf = H\"" TN_CERT "\""),
        kSecCSDefaultFlags, &req) == 0 &&
        SecCodeCopyGuestWithAttributes(NULL, attrs, kSecCSDefaultFlags, &caller) == 0 &&
        SecCodeCheckValidity(caller, kSecCSDefaultFlags, req) == 0 &&
        getppid() == pid;
    if (caller) CFRelease(caller);
    if (req) CFRelease(req);
    CFRelease(attrs);
    CFRelease(number);
    return ok;
}

int main(int argc, char **argv) {
    struct rlimit limit = {0, 0};
    setrlimit(RLIMIT_CORE, &limit);
    if (argc != 4 || !caller_ok()) return 77;
    const char *action = argv[1], *service = argv[2], *account = argv[3];
    if ((strcmp(service, "dev.termnest.client") && strcmp(service, "dev.termnest.proxy")) ||
        strlen(account) != 64 || strspn(account, "0123456789abcdef") != 64) return 64;
    bool read_item = !strcmp(action, "get"), write_item = !strcmp(action, "set");
    if (!read_item && !write_item && strcmp(action, "delete")) return 64;
    SecKeychainRef kc = NULL;
    if (SecKeychainCopyDomainDefault(kSecPreferencesDomainUser, &kc) || !kc) return 70;
    SecKeychainItemRef item = NULL;
    UInt32 len = 0;
    void *data = NULL;
    OSStatus rc = SecKeychainFindGenericPassword(kc, (UInt32)strlen(service), service,
        64, account, read_item ? &len : NULL, read_item ? &data : NULL, &item);
    if (write_item && (rc == 0 || rc == errSecItemNotFound)) {
        unsigned char password[65537];
        setvbuf(stdin, NULL, _IONBF, 0);
        size_t n = fread(password, 1, sizeof(password), stdin);
        if (!n || n == sizeof(password) || ferror(stdin)) rc = errSecParam;
        else if (rc == errSecItemNotFound)
            rc = SecKeychainAddGenericPassword(kc, (UInt32)strlen(service), service,
                64, account, (UInt32)n, password, NULL);
        else rc = SecKeychainItemModifyAttributesAndData(item, NULL, (UInt32)n, password);
        for (size_t i=0; i<sizeof(password); ++i) ((volatile unsigned char *)password)[i] = 0;
    } else if (rc == 0 && read_item) {
        setvbuf(stdout, NULL, _IONBF, 0);
        if (len && fwrite(data, 1, len, stdout) != len) rc = errSecIO;
    } else if (rc == 0) {
        rc = SecKeychainItemDelete(item);
    }
    if (data) SecKeychainItemFreeContent(NULL, data);
    if (item) CFRelease(item);
    CFRelease(kc);
    if (rc == errSecItemNotFound) return 44;
    if (rc) fprintf(stderr, "OSStatus %d", (int)rc);
    return rc ? 1 : 0;
}
