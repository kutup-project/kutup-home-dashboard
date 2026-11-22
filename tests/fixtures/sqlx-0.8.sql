PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE _sqlx_migrations (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    success BOOLEAN NOT NULL,
    checksum BLOB NOT NULL,
    execution_time BIGINT NOT NULL
);
INSERT INTO _sqlx_migrations VALUES(1,'checks','2026-11-22 17:55:36',1,x'e0eed96b64d84e78abab6e30e26ed04081226e84078416d16cc1fc40751dbc38c85b02051e86e33c6cc3a4f5f02cf9aa',459251);
CREATE TABLE checks (
    id         INTEGER PRIMARY KEY,
    service    TEXT    NOT NULL,           -- service key (slug of its name)
    ts         INTEGER NOT NULL,           -- unix seconds
    up         INTEGER NOT NULL,           -- 1 = up, 0 = down
    latency_ms INTEGER,
    detail     TEXT                        -- e.g. "HTTP 200", "timeout"
);
INSERT INTO checks VALUES(1,'down',1795370136,0,NULL,'connection refused');
INSERT INTO checks VALUES(2,'up',1795370136,1,2,'HTTP 200');
INSERT INTO checks VALUES(3,'up',1795370146,1,1,'HTTP 200');
INSERT INTO checks VALUES(4,'down',1795370146,0,NULL,'connection refused');
CREATE INDEX checks_ts ON checks (ts);
CREATE INDEX checks_service_ts ON checks (service, ts);
COMMIT;
