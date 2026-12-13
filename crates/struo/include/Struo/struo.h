#ifndef STRUO_H
#define STRUO_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// All functions are thread-safe and reentrant. The first cache call lazily
// initializes a shared runtime; concurrent first calls are safe and require
// no caller-side ordering.
//
// Returned char pointers are owned by Struo and must be released with
// struo_string_free.
//
// struo_digest_bytes accepts a null data pointer only when len is zero. That
// combination is treated as an empty byte buffer.

char *struo_version(void);

void struo_string_free(char *value);

char *struo_digest_bytes(const uint8_t *data, size_t len);

char *struo_action_key_json(const char *request_json);

char *struo_cache_put_blob_json(const char *request_json);

char *struo_cache_put_file_json(const char *request_json);

char *struo_cache_get_blob_json(const char *request_json);

char *struo_cache_get_blob_to_file_json(const char *request_json);

char *struo_cache_has_blob_json(const char *request_json);

char *struo_cache_put_action_result_json(const char *request_json);

char *struo_cache_get_action_result_json(const char *request_json);

char *struo_cache_forget_action_json(const char *request_json);

char *struo_cache_stats_json(const char *request_json);

// struo_cache_put_tree_json takes {"path":...} and stores a file or
// directory as an action input; struo_cache_get_tree_json takes
// {"digest":...,"path":...} and restores one, such as an action output.

char *struo_cache_put_tree_json(const char *request_json);

char *struo_cache_get_tree_json(const char *request_json);

// Remote execution. struo_compute_submit_json starts an action and returns
// {"status":"ok","value":{"operation":N}}. struo_operation_wait_json takes
// {"operation":N,"timeout_ms":T}, waits up to T milliseconds, and returns a
// value whose "state" is "running", "done" (with action_digest, placement,
// cached, and result), or "cancelled"; a failed action returns an error
// status. Waiting does not block other calls, so poll with a short timeout
// from an event loop. An operation is forgotten once a wait returns its
// outcome or struo_operation_cancel_json stops it; only one wait per
// operation may run at a time.

char *struo_compute_submit_json(const char *request_json);

char *struo_operation_wait_json(const char *request_json);

char *struo_operation_cancel_json(const char *request_json);

#ifdef __cplusplus
}
#endif

#endif
