# jaenan_rs — 기상재난관리(재난상황보고서) Rust 판

경상남도 재난 보고서를 기상청 · 공공 자료로 만든다 — 기상상황보고 · 일일상황보고 · 긴급상황보고 · 풍수해 · 기후재난 한글(HWP) 보고서,
특보 지도 · 강수 그림 · 움짤 · 카톡 글. 같은 Rust 코드가 두 꼴로 나간다:

- **PC 앱**(윈도, Tauri 2 `JaenanGisang`) — 행정 PC 에서 보고서를 만든다. 설치 · 업데이트는 Velopack.
- **보고서 서버**(언레이드 컨테이너, `gn-report-server`) — 같은 보고서를 API(`/api/run/<작업>`) · 텔레그램 봇으로, 감시 알림 · 위키 배포.

> [!note] 이력
> 이 저장소는 2026-12-08 에 `재난상황보고서` 저장소의 `feat/rust-server` 가지(`0f974ea`)에서 Rust 판만 가져와 **새로 시작**했다(이력은 복사하지 않았다).
> 파이썬 판 코드 · 파이썬 판 문서(`서버` · `구조` · `개발 기록` · `NAS 감시` · `위키 배포` · `Hermes 연동` …)와 Rust 로 옮긴 커밋은 그 저장소에 남아 있다.

## 구조

| 자리 | 무엇 |
|---|---|
| `Cargo.toml` · `Cargo.lock` | 작업공간(edition 2024, rust-version 1.93) |
| `hwp/` | `jaenan-hwp` — rhwp 로 한글 서식 채우기 · 표 · 그림 |
| `core/` | `jaenan-core` — 기상청 · 지도 서버 자료 받기(받는 곳 고르기), 특보 · 기온 · 강수 · 칸 값 |
| `reports/` | `jaenan-reports` — 보고서 한 벌씩(상황 · 풍수해 · 기후 · 태풍 · 긴급 · 카톡 · 그림) |
| `server/` | `gn-report-server` — 보고서 서버(axum). `server/static/` 은 감시 화면 |
| `app/` | `jaenan-app` — PC 앱(Tauri 2). 화면은 `webui/static` |
| `webui/static/` | PC 앱 화면(서버 `/ui/…` 도 같이 쓴다) — 원본, 여기서 고친다 |
| `template/` | 서식 · 아이콘 · 로고 · 지점표 · 격자 · 시군 경계 · 태풍 브리핑 틀 · `samples/`(서버 `sample=` 재현 저장본) |
| `samples/` | PC 앱 실제 사례 녹화(`index.json` + `.json.gz`) |
| `golden/` · `fixtures/` | 기준 시험 자료(기준 값 · 녹화한 HTTP 응답) |
| `Dockerfile` | 서버 이미지(빌드 문맥 = 저장소 뿌리) |
| `deploy/unraid/` | `deploy.sh`(받기 · 빌드 · 기다렸다 갈아끼우기 · 안 뜨면 되돌리기, `--to <해시>` 앞 판으로) · `updater.sh`(1분 갱신) · `test.sh`(가짜 docker 시험) |
| `deploy/windows/` · `deploy/installer/` | 윈도 설치 묶음 스크립트(`pack.ps1`) · 설치파일 그림 |
| `docs/` | 배포 · 윈도 · 서버 이관 · PC 앱 계획 · 검증 · 서식 |

## 빌드 · 시험

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --locked -p gn-report-server     # 서버
cargo build --release --locked -p jaenan-app            # PC 앱(윈도에서 — docs/WINDOWS.md)
```

리눅스에서 `app` 을 빌드하려면 Tauri 꾸러미가 필요하다: `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libayatana-appindicator3-dev librsvg2-dev`.
시험은 녹화한 응답만 쓴다 — 기상청 키 · 바깥 서비스 없이 돈다. 파이썬은 필요 없다.

## 배포

- 서버: `main` 에 push 하면 언레이드의 1분 갱신이 새 판을 빌드해 띄운다 — 처음 설치 · 나란히 돌리기(:8766) · :8765 갈아타기 · 되돌리기는 [docs/DEPLOY.md](docs/DEPLOY.md).
- PC 앱: 윈도 설치 묶음은 [docs/WINDOWS.md](docs/WINDOWS.md)(GitHub Actions `windows.yml`, 손으로만).

## 문서

- [docs/DEPLOY.md](docs/DEPLOY.md) — 언레이드 배포 · 갈아타기
- [docs/WINDOWS.md](docs/WINDOWS.md) — PC 앱 빌드 · 설치 묶음 · 테스트판
- [docs/일일상황보고.md](docs/일일상황보고.md) — 1쪽 소방 · 2쪽 행안부 · 원자료 자동 받기 · 견본 서랍 · 실시간 미리보기
- [docs/서버 Rust 이관.md](docs/서버%20Rust%20이관.md) — 서버 경로 · 작업 · 짜임 · 받는 곳 고르기 · 동시에 만들기
- [docs/Rust 리빌드 계획.md](docs/Rust%20리빌드%20계획.md) · [docs/Rust 판 검증.md](docs/Rust%20판%20검증.md) · [docs/Rust 판 행망 시험 결과.md](docs/Rust%20판%20행망%20시험%20결과.md) — PC 앱
- [docs/로고와 서식 칸.md](docs/로고와%20서식%20칸.md) · [docs/상황판단회의 서식.md](docs/상황판단회의%20서식.md) — 서식
- [docs/텔레그램봇.md](docs/텔레그램봇.md) — 봇 명령
