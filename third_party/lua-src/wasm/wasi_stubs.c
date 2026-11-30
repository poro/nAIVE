/*
 * nAIVE addition. In the browser (wasm32-unknown-unknown) there is no WASI
 * host, so wasi-libc's system calls resolve to these definitions instead of
 * becoming module imports. The sandbox loads no io, os or package library,
 * so nothing a script can reach needs files, clocks or the environment:
 * file calls fail with EBADF/ENOSYS, the environment is empty and the clock
 * reads zero (Lua only uses it to seed string hashing).
 */
#include <stdint.h>

#define WASI_ESUCCESS 0
#define WASI_EBADF 8
#define WASI_ENOSYS 52

#define STUB(name) int32_t __imported_wasi_snapshot_preview1_##name

STUB(environ_get)(int32_t environ, int32_t buf) { (void)environ; (void)buf; return WASI_ESUCCESS; }
STUB(environ_sizes_get)(int32_t count, int32_t size) {
    *(uint32_t *)(uintptr_t)count = 0;
    *(uint32_t *)(uintptr_t)size = 0;
    return WASI_ESUCCESS;
}
STUB(clock_time_get)(int32_t id, int64_t precision, int32_t time) {
    (void)id; (void)precision;
    *(uint64_t *)(uintptr_t)time = 0;
    return WASI_ESUCCESS;
}
STUB(fd_close)(int32_t fd) { (void)fd; return WASI_EBADF; }
STUB(fd_fdstat_get)(int32_t fd, int32_t stat) { (void)fd; (void)stat; return WASI_EBADF; }
STUB(fd_fdstat_set_flags)(int32_t fd, int32_t flags) { (void)fd; (void)flags; return WASI_EBADF; }
STUB(fd_prestat_get)(int32_t fd, int32_t buf) { (void)fd; (void)buf; return WASI_EBADF; }
STUB(fd_prestat_dir_name)(int32_t fd, int32_t path, int32_t len) { (void)fd; (void)path; (void)len; return WASI_EBADF; }
STUB(fd_read)(int32_t fd, int32_t iovs, int32_t n, int32_t nread) { (void)fd; (void)iovs; (void)n; (void)nread; return WASI_EBADF; }
STUB(fd_renumber)(int32_t fd, int32_t to) { (void)fd; (void)to; return WASI_EBADF; }
STUB(fd_seek)(int32_t fd, int64_t offset, int32_t whence, int32_t pos) { (void)fd; (void)offset; (void)whence; (void)pos; return WASI_EBADF; }
STUB(fd_write)(int32_t fd, int32_t iovs, int32_t n, int32_t nwritten) { (void)fd; (void)iovs; (void)n; (void)nwritten; return WASI_EBADF; }
STUB(path_open)(int32_t fd, int32_t dirflags, int32_t path, int32_t len, int32_t oflags,
                int64_t base, int64_t inheriting, int32_t fdflags, int32_t opened) {
    (void)fd; (void)dirflags; (void)path; (void)len; (void)oflags;
    (void)base; (void)inheriting; (void)fdflags; (void)opened;
    return WASI_ENOSYS;
}
STUB(path_remove_directory)(int32_t fd, int32_t path, int32_t len) { (void)fd; (void)path; (void)len; return WASI_ENOSYS; }
STUB(path_rename)(int32_t fd, int32_t old_path, int32_t old_len, int32_t new_fd, int32_t new_path, int32_t new_len) {
    (void)fd; (void)old_path; (void)old_len; (void)new_fd; (void)new_path; (void)new_len;
    return WASI_ENOSYS;
}
STUB(path_unlink_file)(int32_t fd, int32_t path, int32_t len) { (void)fd; (void)path; (void)len; return WASI_ENOSYS; }
STUB(random_get)(int32_t buf, int32_t len) { (void)buf; (void)len; return WASI_ENOSYS; }

__attribute__((noreturn))
void __imported_wasi_snapshot_preview1_proc_exit(int32_t code) {
    (void)code;
    __builtin_trap();
}
