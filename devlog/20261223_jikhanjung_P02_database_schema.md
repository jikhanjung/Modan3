# P02 · 새 데이터베이스 스키마 (2026-12-23)

상태: **설계안.** 아직 코드가 없다. 구현은 P01의 M3에서 한다.

사용자: "새 DB 를 사용하면 스키마도 새로 짜는 게 좋겠지."

## Modan2에서 바꾸는 것

| Modan2 | 문제 | Modan3 |
|---|---|---|
| 랜드마크가 한 문자열(`landmark_str`) | 구분자 추측, 빈 칸 처리 오류의 원인 | 랜드마크마다 한 행 |
| 랜드마크를 순번으로만 구분 | 하나를 지우면 wireframe과 이름이 밀린다. 표본마다 개수가 다를 수 있다 | 데이터셋의 랜드마크 **정의**를 id로 참조. 순서는 따로 |
| 변수 값이 순서로 연결된 한 문자열 | 이름과 값이 어긋날 수 있다 | 변수마다 한 행 |
| 준랜드마크가 랜드마크 목록에 섞여 저장 | 원본과 파생값이 어긋날 수 있다 | 추적 원본만 저장하고 필요할 때 계산 |
| 윤곽은 데이터셋 모드로 계획됨 (Modan2 P02) | 만들 때 정하면 바꿀 수 없다 | 모드 없음. 아래 참고 |
| 분석 결과가 23개 열에 나뉨 | 분석이 늘 때마다 열 추가 | 설정, 입력, 결과를 JSON 셋으로 |

## 랜드마크, 준랜드마크, EFA

셋은 **데이터셋의 종류가 아니라 분석할 때 고르는 입력**이다(`analysis.source`).

- `landmarks`: 고정 랜드마크
- `landmarks_and_curves`: 고정 랜드마크 + 곡선에서 계산한 준랜드마크
- `outline`: 닫힌 곡선 하나의 EFA 계수

같은 표본의 같은 추적선을 준랜드마크로도, EFA로도 분석해 비교할 수 있다. 한 분석 안에서는 모든 표본이
같은 입력을 쓰므로 벡터가 섞이지 않는다. 하모닉 개수와 정규화 방식은 `parameters`에 둔다.

## 스키마

```sql
PRAGMA application_id = 0x4D444E33;  -- "MDN3"
PRAGMA user_version = 1;

CREATE TABLE dataset (
    id          INTEGER PRIMARY KEY,
    uuid        TEXT NOT NULL UNIQUE,
    parent_id   INTEGER REFERENCES dataset(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    dimension   INTEGER NOT NULL CHECK (dimension IN (2, 3)),
    position    INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    modified_at TEXT NOT NULL,
    CHECK (parent_id IS NULL OR parent_id <> id)
) STRICT;
CREATE INDEX dataset_parent ON dataset(parent_id);

-- 데이터셋의 랜드마크 정의. 표본은 이 정의를 참조하므로 개수가 어긋날 수 없다.
CREATE TABLE landmark_def (
    id          INTEGER PRIMARY KEY,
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

CREATE TABLE polygon (
    id         INTEGER PRIMARY KEY,
    dataset_id INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    UNIQUE (id, dataset_id)
) STRICT;
CREATE TABLE polygon_vertex (
    polygon_id  INTEGER NOT NULL,
    dataset_id  INTEGER NOT NULL,
    position    INTEGER NOT NULL,
    landmark_id INTEGER NOT NULL,
    PRIMARY KEY (polygon_id, position),
    FOREIGN KEY (polygon_id, dataset_id) REFERENCES polygon(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (landmark_id, dataset_id) REFERENCES landmark_def(id, dataset_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

-- 곡선 정의. 닫힌 곡선 하나가 EFA의 윤곽이 된다.
CREATE TABLE curve_def (
    id             INTEGER PRIMARY KEY,
    dataset_id     INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    position       INTEGER NOT NULL,
    name           TEXT NOT NULL DEFAULT '',
    description    TEXT NOT NULL DEFAULT '',
    closed         INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0, 1)),
    semi_landmarks INTEGER NOT NULL CHECK (semi_landmarks >= 2),
    UNIQUE (id, dataset_id)
) STRICT;

CREATE TABLE variable (
    id         INTEGER PRIMARY KEY,
    dataset_id INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    position   INTEGER NOT NULL,
    name       TEXT NOT NULL,
    UNIQUE (dataset_id, name),
    UNIQUE (id, dataset_id)
) STRICT;

CREATE TABLE specimen (
    id            INTEGER PRIMARY KEY,
    uuid          TEXT NOT NULL UNIQUE,
    dataset_id    INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    position      INTEGER NOT NULL,
    name          TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '',
    pixels_per_mm REAL CHECK (pixels_per_mm > 0),
    created_at    TEXT NOT NULL,
    modified_at   TEXT NOT NULL,
    UNIQUE (id, dataset_id)
) STRICT;
CREATE INDEX specimen_order ON specimen(dataset_id, position);

-- 행이 없으면 아직 찍지 않은 것, missing = 1 이면 찍을 수 없는 것이다.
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

-- 추적한 원본. 준랜드마크와 EFA 계수는 저장하지 않고 여기서 계산한다.
CREATE TABLE curve_trace (
    specimen_id INTEGER NOT NULL,
    dataset_id  INTEGER NOT NULL,
    curve_id    INTEGER NOT NULL,
    points      TEXT NOT NULL CHECK (json_valid(points)),
    anchors     TEXT CHECK (json_valid(anchors)),
    PRIMARY KEY (specimen_id, curve_id),
    FOREIGN KEY (specimen_id, dataset_id) REFERENCES specimen(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (curve_id, dataset_id) REFERENCES curve_def(id, dataset_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

CREATE TABLE variable_value (
    specimen_id INTEGER NOT NULL,
    dataset_id  INTEGER NOT NULL,
    variable_id INTEGER NOT NULL,
    value       TEXT NOT NULL,
    PRIMARY KEY (specimen_id, variable_id),
    FOREIGN KEY (specimen_id, dataset_id) REFERENCES specimen(id, dataset_id) ON DELETE CASCADE,
    FOREIGN KEY (variable_id, dataset_id) REFERENCES variable(id, dataset_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

CREATE TABLE attachment (
    id            INTEGER PRIMARY KEY,
    specimen_id   INTEGER NOT NULL REFERENCES specimen(id) ON DELETE CASCADE,
    kind          TEXT NOT NULL CHECK (kind IN ('image', 'image_original', 'model')),
    original_name TEXT NOT NULL,
    extension     TEXT NOT NULL,
    size          INTEGER NOT NULL,
    sha256        TEXT NOT NULL,
    captured_at   TEXT,
    added_at      TEXT NOT NULL,
    UNIQUE (specimen_id, kind)
) STRICT;

-- 분석은 실행 당시의 입력을 함께 보관한다. 표본이 바뀌거나 지워져도 결과는 그대로다.
CREATE TABLE analysis (
    id          INTEGER PRIMARY KEY,
    uuid        TEXT NOT NULL UNIQUE,
    dataset_id  INTEGER NOT NULL REFERENCES dataset(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    source      TEXT NOT NULL CHECK (source IN ('landmarks', 'landmarks_and_curves', 'outline')),
    app_version TEXT NOT NULL,
    parameters  TEXT NOT NULL CHECK (json_valid(parameters)),
    input       TEXT NOT NULL CHECK (json_valid(input)),
    results     TEXT NOT NULL CHECK (json_valid(results)),
    view        TEXT CHECK (json_valid(view)),
    created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX analysis_dataset ON analysis(dataset_id);
```

## 규칙

- 연결할 때마다 `PRAGMA foreign_keys = ON`. SQLite는 기본으로 외래 키를 검사하지 않는다.
- 여러 표에 있는 `dataset_id`는 중복이 아니라 안전장치다. 복합 외래 키가 다른 데이터셋의 랜드마크나
  변수를 연결하지 못하게 막는다.
- 스키마 버전은 `user_version`. 더 새로운 버전의 DB는 열지 않고 알린다. 마이그레이션 전에 백업한다.
- WAL은 쓰지 않는다. 라이브러리를 네트워크 드라이브에 둘 수 있기 때문이다.
- 시각은 UTC ISO 8601 문자열.
- 첨부 파일은 `files/<specimen uuid>/<kind>.<extension>`. 경로는 저장하지 않고 계산하므로 라이브러리를
  통째로 옮겨도 된다. DB 행을 지운 뒤 파일을 지운다.
- 차원에 맞는 좌표인지(2D인데 z가 있는지)와 데이터셋 트리의 순환은 SQL로 막지 못하므로 코드에서 검사한다.

## Modan2에서 가져오기

- 원본 DB는 읽기 전용으로 연다.
- 순번으로 된 wireframe, polygon, baseline, 이름을 랜드마크 정의로 바꾼다. 표본마다 개수가 다르면 가장 많은
  쪽에 맞추고, 모자란 랜드마크는 "아직 찍지 않음"으로 둔다.
- `curve_config_json`이 있으면 그 범위의 점은 준랜드마크이므로 랜드마크로 옮기지 않는다. 추적 원본이 없는
  표본은 그 점들을 추적선으로 저장한다.
- 좌표 일부만 결측인 랜드마크는 `missing = 1`로 두고 남은 좌표를 보존한다.
- 저장된 분석 결과를 옮길지는 M3에서 정한다. 새 버전에서 다시 계산하면 값이 조금 달라질 수 있다.
