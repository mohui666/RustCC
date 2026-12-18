/* A memory database uses the SQL engine without any host filesystem.
 * Deterministic VFS callbacks are for this test only. */
#include <stdio.h>
#include <string.h>
#include <sqlite3.h>

static int no_file(sqlite3_vfs *v, const char *path, sqlite3_file *file, int flags, int *out) {
    return SQLITE_CANTOPEN;
}
static int seed(sqlite3_vfs *v, int n, char *buf) {
    for (int i=0; i<n; ++i) buf[i]=(char)(17+37*i);
    return n;
}
static int now(sqlite3_vfs *v, double *time) {
    *time=2440587.5;
    return SQLITE_OK;
}
int sqlite3_os_init(void) {
    static sqlite3_vfs vfs = {
        .iVersion = 1, .szOsFile = sizeof(sqlite3_file), .mxPathname = 512,
        .zName = "memory", .xOpen = no_file, .xRandomness = seed, .xCurrentTime = now
    };
    return sqlite3_vfs_register(&vfs, 1);
}
int sqlite3_os_end(void) { return SQLITE_OK; }

static int query(sqlite3 *db, const char *sql, const char *expected) {
    sqlite3_stmt *stmt = 0;
    int rc = sqlite3_prepare_v2(db, sql, -1, &stmt, 0);
    if (rc != SQLITE_OK) return rc;
    rc = sqlite3_step(stmt);
    if (rc == SQLITE_DONE) rc = SQLITE_NOTFOUND;
    if (rc == SQLITE_ROW) {
        const unsigned char *text = sqlite3_column_text(stmt, 0);
        if (!text || strcmp((const char *)text, expected)) {
            fprintf(stderr, "%s returned %s, expected %s\n", sql, text ? (const char *)text : "NULL", expected);
            rc = SQLITE_MISMATCH;
        } else rc = sqlite3_step(stmt);
    }
    int end = sqlite3_finalize(stmt);
    return rc == SQLITE_DONE ? end : rc;
}

int main(void) {
    sqlite3 *db = 0;
    int rc = sqlite3_open(":memory:", &db);
    if (rc != SQLITE_OK) return 1;
    rc = sqlite3_exec(db,
        "CREATE TABLE t(id INTEGER PRIMARY KEY, name TEXT, value INTEGER);"
        "BEGIN;"
        "WITH RECURSIVE s(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM s WHERE i<4096)"
        " INSERT INTO t SELECT i, printf('item-%04d',i), i*i FROM s;"
        "CREATE UNIQUE INDEX by_name ON t(name);COMMIT;"
        "BEGIN; DELETE FROM t WHERE id % 2=0;ROLLBACK;", 0, 0, 0);
    if (!rc) rc=query(db,"SELECT sum(value) FROM t","22914881536");
    if (!rc) rc=query(db,"SELECT id FROM t WHERE name='item-2026'","2026");
    if (!rc) rc=query(db,"SELECT json_extract(json_object('name','你好'),'$.name')","你好");
    if (!rc) rc=query(db,"PRAGMA integrity_check","ok");
    if (rc) {
        fprintf(stderr, "SQLite error %d: %s\n", rc, sqlite3_errmsg(db));
        return 2;
    }
    if (sqlite3_close(db) || sqlite3_shutdown()) return 3;
    puts("SQLite workload OK");
    return 0;
}
