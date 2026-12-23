# 003 · 첫 pre-release v0.0.1-alpha.1 (2026-12-23)

## 요청

새 브랜치에 커밋하고 푸시할지 묻자 사용자: "해줘. 0.0.1 alpha 버전으로 pre-release 만들어주고."

## 정한 것

- 버전은 `0.0.1-alpha.1` (packaging-release.md §5의 표기). CHANGELOG의 `[0.0.1]` 절은 배포된 적이
  없어서 이 절에 합쳤다.
- `modan3` 본체는 아직 `--version`만 답하므로, 내려받아 볼 것이 있도록 GUI 시제품 둘을 세 OS용으로
  붙인다. 설치 프로그램은 만들지 않고 압축 파일로만 낸다. 코드 서명은 없다.

## 한 일

- `.github/workflows/release.yml`: `release/**` 브랜치에서는 배포 없이 빌드만, `v*` 태그에서는 배포까지.
  태그와 `Cargo.toml`의 버전이 다르거나 CHANGELOG 절이 비어 있으면 멈춘다.
- `prototypes/package.sh`, `smoke.sh`: 빌드와 압축, 그리고 압축을 풀어 실행하는 점검
- 두 시제품에 `--self-test DIR`: 네 탭을 돌며 그려진 화면을 저장하고, 3D 뷰가 비어 있으면 실패한다.
  Tauri 쪽은 표면을 찍은 점이 네 뷰에 모두 보이는지까지 본다. 한글 **입력**은 여기서 확인하지 못한다.
- `prototypes/TESTING.md`: 시험하는 사람을 위한 안내. 압축 파일에 `README.txt`로 들어간다.
