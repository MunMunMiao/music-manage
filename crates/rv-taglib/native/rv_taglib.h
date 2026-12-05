#ifndef RV_TAGLIB_H
#define RV_TAGLIB_H

/*
 * C interface to the parts of TagLib this application needs.
 *
 * Every function is safe to call from C: no C++ exception escapes, and every
 * allocation has a matching release function. Read-only entry points run
 * concurrently under a shared lock and support single-pass tag/property reads
 * with optional streaming picture inspection (avoiding multi-megabyte cover
 * buffer copies when only cover presence or a digest is required).
 */

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct rv_taglib_file rv_taglib_file;

/* Status codes; they mirror the variants of the Rust error type. */
enum {
  RV_TAGLIB_OK = 0,
  RV_TAGLIB_IO = 1,
  RV_TAGLIB_UNSUPPORTED = 2,
  RV_TAGLIB_CORRUPT = 3,
  RV_TAGLIB_SAVE = 4,
  RV_TAGLIB_INVALID_INPUT = 5,
  RV_TAGLIB_INTERNAL = 6
};

/* Controls how single-pass reads handle embedded artwork. */
enum {
  RV_TAGLIB_PICTURES_NONE = 0,
  RV_TAGLIB_PICTURES_INSPECT = 1,
  RV_TAGLIB_PICTURES_FULL = 2
};

typedef struct {
  const char* key;
  const char* const* values;
  size_t value_count;
} rv_taglib_property;

/* Owned strings returned by rv_taglib_read / rv_taglib_read_path. */
typedef struct {
  char* key;
  char** values;
  size_t value_count;
} rv_taglib_owned_property;

typedef struct {
  const uint8_t* data;
  size_t data_len;
  const char* mime_type;
  const char* description;
  const char* picture_type;
} rv_taglib_picture;

typedef struct {
  int64_t length_ms;
  int32_t bitrate;
  int32_t sample_rate;
  int32_t channels;
  int32_t bits_per_sample;
  const char* codec;
  const char* container;
  rv_taglib_owned_property* properties;
  size_t property_count;
  rv_taglib_picture* pictures;
  size_t picture_count;
} rv_taglib_metadata;

/* A list of UTF-8 strings owned by the wrapper. */
typedef struct {
  char** items;
  size_t count;
} rv_taglib_strings;

/*
 * Callback invoked for each embedded picture when picture_mode is
 * RV_TAGLIB_PICTURES_INSPECT. Returns non-zero to continue iterating remaining
 * pictures or 0 to stop early. Must not unwind across the C ABI boundary.
 */
typedef int (*rv_taglib_picture_visitor)(void* userdata, const uint8_t* data,
                                         size_t data_len,
                                         const char* mime_type);

/*
 * On success returns a file handle and sets *status to RV_TAGLIB_OK.
 * On failure returns NULL, sets *status and stores an allocated message in
 * *message (NULL when allocation itself failed). The message must be released
 * with rv_taglib_message_free.
 */
rv_taglib_file* rv_taglib_open(const char* path, int* status, char** message);

#ifdef _WIN32
rv_taglib_file* rv_taglib_open_utf16(const wchar_t* path, int* status,
                                     char** message);
#endif

void rv_taglib_file_free(rv_taglib_file* file);

/* Reads properties, audio properties and pictures in one pass from an open handle. */
rv_taglib_metadata* rv_taglib_read(const rv_taglib_file* file, int* status,
                                   char** message);

/*
 * Single-pass read-only fast path: opens path O_RDONLY, parses audio properties
 * (Average read style, avoiding full-stream frame scans) and text tags, handles
 * pictures according to picture_mode, and closes the descriptor before returning.
 */
rv_taglib_metadata* rv_taglib_read_path(const char* path, int picture_mode,
                                        rv_taglib_picture_visitor visitor,
                                        void* userdata, int* status,
                                        char** message);

#ifdef _WIN32
rv_taglib_metadata* rv_taglib_read_path_utf16(const wchar_t* path,
                                              int picture_mode,
                                              rv_taglib_picture_visitor visitor,
                                              void* userdata, int* status,
                                              char** message);
#endif

void rv_taglib_metadata_free(rv_taglib_metadata* metadata);

/*
 * Replaces the whole property map. On success fills unsaved with the keys
 * TagLib could not store, plus the keys whose value list was empty (they are
 * removed from the map because TagLib cannot store an empty list); release it
 * with rv_taglib_strings_free.
 */
int rv_taglib_set_properties(rv_taglib_file* file,
                             const rv_taglib_property* properties,
                             size_t property_count,
                             rv_taglib_strings* unsaved, char** message);

/* Replaces all pictures; an empty list removes every picture. */
int rv_taglib_set_pictures(rv_taglib_file* file,
                           const rv_taglib_picture* pictures,
                           size_t picture_count, char** message);

/* id3v2_version is 3 or 4; it is ignored for formats without ID3v2. */
int rv_taglib_save(rv_taglib_file* file, int id3v2_version, char** message);

void rv_taglib_strings_free(rv_taglib_strings* strings);
void rv_taglib_message_free(char* message);
const char* rv_taglib_version(void);

#ifdef __cplusplus
}
#endif

#endif
