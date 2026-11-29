-- A channel's storage folder kept the same as a folder of an S3 bucket,
-- both ways. The playout still reads the local folder only.
CREATE TABLE storage_s3 (
    channel_id INTEGER PRIMARY KEY,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    endpoint TEXT NOT NULL DEFAULT '',
    region TEXT NOT NULL DEFAULT 'us-east-1',
    bucket TEXT NOT NULL DEFAULT '',
    prefix TEXT NOT NULL DEFAULT '',
    access_key_id TEXT NOT NULL DEFAULT '',
    secret_access_key TEXT NOT NULL DEFAULT '',
    path_style INTEGER NOT NULL DEFAULT 1 CHECK (path_style IN (0, 1)),
    interval_minutes INTEGER NOT NULL DEFAULT 5,
    FOREIGN KEY (channel_id) REFERENCES channels (id) ON UPDATE CASCADE ON DELETE CASCADE
);

-- What the last run saw of each file once both sides held the same copy,
-- so the next run can tell which side changed or deleted it. `target` names
-- the bucket folder it describes: another one starts from scratch.
CREATE TABLE storage_s3_state (
    channel_id INTEGER NOT NULL,
    target TEXT NOT NULL,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    e_tag TEXT NOT NULL,
    PRIMARY KEY (channel_id, path),
    FOREIGN KEY (channel_id) REFERENCES channels (id) ON UPDATE CASCADE ON DELETE CASCADE
);
