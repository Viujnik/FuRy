#ifndef FURY_NATIVE_ABI_H
#define FURY_NATIVE_ABI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct FurySchema FurySchema;
typedef struct FuryPage FuryPage;
typedef uint32_t FuryStatus;

enum {
    FURY_OK = 0,
    FURY_INVALID_ARGUMENT = 1,
    FURY_INVALID_SCHEMA = 2,
    FURY_INVALID_FRAME = 3,
    FURY_INTERNAL_ERROR = 5,
};

enum {
    FURY_I64 = 1, FURY_U64, FURY_BOOL, FURY_STRING, FURY_BYTES,
    FURY_F64, FURY_F32, FURY_I8, FURY_I16, FURY_I32, FURY_U8,
    FURY_U16, FURY_U32, FURY_DATE, FURY_TIMESTAMP, FURY_UUID,
};

enum { FURY_MISSING = 0, FURY_NULL = 1, FURY_PRESENT = 2 };

typedef struct {
    const uint8_t *data;
    size_t len;
} FurySlice;

typedef struct {
    uint8_t *data;
    size_t len;
} FuryBuffer;

typedef struct {
    FurySlice name;
    uint32_t kind;
    uint32_t nullable;
} FuryField;

typedef struct {
    uint64_t bits[2];
    FurySlice bytes;
    uint32_t state;
} FuryCell;

typedef struct {
    uint64_t bits[2];
    size_t offset;
    size_t len;
    uint32_t state;
} FuryDecodedCell;

typedef struct {
    FurySlice input;
    const FuryDecodedCell *cells;
    size_t rows;
    size_t columns;
} FuryPageView;

uint32_t fury_abi_version(void);
FuryStatus fury_schema_new(FurySlice name, const FuryField *fields, size_t count, FurySchema **out);
void fury_schema_free(FurySchema *schema);
FuryStatus fury_encode_page(const FurySchema *schema, const FuryCell *cells, size_t count,
                            size_t rows, FuryBuffer *out);
FuryStatus fury_decode_page(const FurySchema *schema, FurySlice bytes, size_t max_rows, FuryPage **out);
FuryStatus fury_page_view(const FuryPage *page, FuryPageView *out);
void fury_page_free(FuryPage *page);
void fury_buffer_free(FuryBuffer buffer);

#ifdef __cplusplus
}
#endif

#endif
