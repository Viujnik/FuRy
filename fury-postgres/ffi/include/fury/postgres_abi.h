#ifndef FURY_POSTGRES_ABI_H
#define FURY_POSTGRES_ABI_H

#include <fury/abi.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct FuryPostgres FuryPostgres;
enum { FURY_DATABASE_ERROR = 4 };

typedef struct {
    uint32_t kind;
    FuryCell cell;
} FurySqlArg;

FuryStatus fury_pg_connect(FurySlice url, uint32_t max_connections, FuryPostgres **out);
/* All limits must be 1..2147483647. Timeouts are in milliseconds.
   Failure leaves *out null. Free a successful handle once after all calls return. */
FuryStatus fury_pg_connect_timed(FurySlice url, uint32_t max_connections, uint32_t acquire_ms,
                                 uint32_t statement_ms, FuryPostgres **out);
/* Query and projection failures leave the output empty. Driver failures use
   FURY_DATABASE_ERROR, projection errors use FURY_INVALID_SCHEMA, and
   result-limit violations use FURY_INVALID_ARGUMENT. */
FuryStatus fury_pg_fetch_page(const FuryPostgres *database, const FurySchema *schema, FurySlice query,
                              const FurySqlArg *args, size_t count, size_t max_rows, FuryBuffer *out);
/* The returned page is released with fury_page_free. */
FuryStatus fury_pg_fetch_rows(const FuryPostgres *database, const FurySchema *schema, FurySlice query,
                              const FurySqlArg *args, size_t count, size_t max_rows, FuryPage **out);
FuryStatus fury_pg_execute(const FuryPostgres *database, FurySlice query, const FurySqlArg *args,
                            size_t count, uint64_t *affected);
void fury_pg_free(FuryPostgres *database);

#ifdef __cplusplus
}
#endif

#endif
