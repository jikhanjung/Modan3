-- Schema version 1 (devlog P02). Never edit it once a release has shipped it: add a migration in mod.rs.
-- dataset_id is repeated on purpose: the composite foreign keys keep a specimen from
-- being linked to a landmark, curve or variable of another dataset.
-- AUTOINCREMENT: an id that is still held somewhere (an open window, an undo step, a stored
-- analysis) must never come to mean another row. A migration that rebuilds such a table has
-- to carry its row of sqlite_sequence over.

CREATE TABLE dataset (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid        TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-'
        || substr('89ab', (random() & 3) + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))),
    parent_id   INTEGER REFERENCES dataset(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    dimension   INTEGER NOT NULL CHECK (dimension IN (2, 3)),
    position    INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK (parent_id IS NULL OR parent_id <> id)
) STRICT;
CREATE INDEX dataset_parent ON dataset(parent_id);

-- The landmarks of a dataset. Specimens refer to them, so their numbers cannot disagree.
CREATE TABLE landmark_def (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    dataset_id  INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    name        TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    baseline    INTEGER CHECK (baseline BETWEEN 1 AND 3),
    UNIQUE (id, dataset_id),
    UNIQUE (dataset_id, baseline)
) STRICT;
CREATE INDEX landmark_def_order ON landmark_def(dataset_id, position);

CREATE TABLE edge (
    dataset_id INTEGER NOT NULL,
    from_id    INTEGER NOT NULL,
    to_id      INTEGER NOT NULL,
    PRIMARY KEY (from_id, to_id),
    CHECK (from_id < to_id),
    FOREIGN KEY (from_id, dataset_id) REFERENCES landmark_def(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (to_id, dataset_id) REFERENCES landmark_def(id, dataset_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;
CREATE INDEX edge_to ON edge(to_id);

CREATE TABLE polygon (
    id         INTEGER PRIMARY KEY,
    dataset_id INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    UNIQUE (id, dataset_id)
) STRICT;
CREATE INDEX polygon_dataset ON polygon(dataset_id);
CREATE TABLE polygon_vertex (
    polygon_id  INTEGER NOT NULL,
    dataset_id  INTEGER NOT NULL,
    position    INTEGER NOT NULL,
    landmark_id INTEGER NOT NULL,
    PRIMARY KEY (polygon_id, position),
    FOREIGN KEY (polygon_id, dataset_id) REFERENCES polygon(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (landmark_id, dataset_id) REFERENCES landmark_def(id, dataset_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;
CREATE INDEX polygon_vertex_landmark ON polygon_vertex(landmark_id);

-- A closed curve can also be analysed as an outline (EFA).
CREATE TABLE curve_def (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    dataset_id     INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    position       INTEGER NOT NULL,
    name           TEXT NOT NULL DEFAULT '',
    description    TEXT NOT NULL DEFAULT '',
    closed         INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0, 1)),
    semi_landmarks INTEGER NOT NULL CHECK (semi_landmarks >= 2),
    UNIQUE (id, dataset_id)
) STRICT;
CREATE INDEX curve_def_order ON curve_def(dataset_id, position);

CREATE TABLE variable (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    dataset_id INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    position   INTEGER NOT NULL,
    name       TEXT NOT NULL,
    UNIQUE (dataset_id, name),
    UNIQUE (id, dataset_id)
) STRICT;

CREATE TABLE specimen (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid          TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-'
        || substr('89ab', (random() & 3) + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))),
    dataset_id    INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    position      INTEGER NOT NULL,
    name          TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '',
    pixels_per_mm REAL CHECK (pixels_per_mm > 0),
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    modified_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (id, dataset_id)
) STRICT;
CREATE INDEX specimen_order ON specimen(dataset_id, position);

-- No row: not placed yet. missing = 1: cannot be placed; a coordinate that is known is kept.
CREATE TABLE landmark (
    specimen_id INTEGER NOT NULL,
    dataset_id  INTEGER NOT NULL,
    landmark_id INTEGER NOT NULL,
    missing     INTEGER NOT NULL DEFAULT 0 CHECK (missing IN (0, 1)),
    x REAL, y REAL, z REAL,
    PRIMARY KEY (specimen_id, landmark_id),
    CHECK (missing = 1 OR (x IS NOT NULL AND y IS NOT NULL)),
    FOREIGN KEY (specimen_id, dataset_id) REFERENCES specimen(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (landmark_id, dataset_id) REFERENCES landmark_def(id, dataset_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;
CREATE INDEX landmark_of_def ON landmark(landmark_id);

-- The trace itself, [[x, y], ...]. Semi-landmarks and EFA coefficients are computed from it, never stored.
CREATE TABLE curve_trace (
    specimen_id INTEGER NOT NULL,
    dataset_id  INTEGER NOT NULL,
    curve_id    INTEGER NOT NULL,
    points      TEXT NOT NULL CHECK (json_valid(points)),
    anchors     TEXT CHECK (json_valid(anchors)),
    PRIMARY KEY (specimen_id, curve_id),
    FOREIGN KEY (specimen_id, dataset_id) REFERENCES specimen(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (curve_id, dataset_id) REFERENCES curve_def(id, dataset_id) ON DELETE CASCADE
) STRICT;
CREATE INDEX curve_trace_of_def ON curve_trace(curve_id);

CREATE TABLE variable_value (
    specimen_id INTEGER NOT NULL,
    dataset_id  INTEGER NOT NULL,
    variable_id INTEGER NOT NULL,
    value       TEXT NOT NULL,
    PRIMARY KEY (specimen_id, variable_id),
    FOREIGN KEY (specimen_id, dataset_id) REFERENCES specimen(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (variable_id, dataset_id) REFERENCES variable(id, dataset_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;
CREATE INDEX variable_value_of_def ON variable_value(variable_id);

-- The file is files/<specimen uuid>/<kind>-<token>.<extension>. A token is used once, so a file
-- that is written or deleted can never be one that another row refers to.
CREATE TABLE attachment (
    id            INTEGER PRIMARY KEY,
    specimen_id   INTEGER NOT NULL REFERENCES specimen(id) ON DELETE CASCADE,
    kind          TEXT NOT NULL CHECK (kind IN ('image', 'image_original', 'model')),
    token         TEXT NOT NULL,
    original_name TEXT NOT NULL,
    extension     TEXT NOT NULL,
    size          INTEGER NOT NULL,
    sha256        TEXT NOT NULL,
    captured_at   TEXT,
    added_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (specimen_id, kind)
) STRICT;

-- An analysis keeps the input it was run on, so it stays valid when specimens change.
-- curve_id has no foreign key: the curve may be removed, its name then still tells which it was.
CREATE TABLE analysis (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid        TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-'
        || substr('89ab', (random() & 3) + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))),
    dataset_id  INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    source      TEXT NOT NULL CHECK (source IN ('landmarks', 'landmarks_and_curves', 'outline')),
    curve_id    INTEGER,
    curve_name  TEXT,
    app_version TEXT NOT NULL,
    parameters  TEXT NOT NULL CHECK (json_valid(parameters)),
    view        TEXT CHECK (json_valid(view)),
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK ((source = 'outline') = (curve_id IS NOT NULL AND curve_name IS NOT NULL))
) STRICT;
CREATE INDEX analysis_dataset ON analysis(dataset_id);
-- Apart, because they are megabytes that a list of analyses must not read, nor a new name rewrite.
CREATE TABLE analysis_data (
    analysis_id INTEGER PRIMARY KEY REFERENCES analysis(id) ON DELETE CASCADE,
    input       TEXT NOT NULL CHECK (json_valid(input)),
    results     TEXT NOT NULL CHECK (json_valid(results))
) STRICT;
