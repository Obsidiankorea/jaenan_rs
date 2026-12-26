# jaenan_rs — 기상재난관리(재난상황보고서) Rust 판

경상남도 재난 보고서(한글 · 그림 · 카톡 글) 만들기의 **유일한 코드**다. 하나의 Cargo 작업공간이 윈도 PC 앱과 언레이드 보고서 서버를 같이 만든다.
옛 저장소(재난상황보고서 — 파이썬 판)는 더 고치지 않는 기록이다(2026-12-08 에 그 `feat/rust-server` 의 Rust 판만 가져와 새로 시작).

- **파이썬은 없다.** 빌드 · 시험 · 배포 · 설치 묶음 어디에도 파이썬을 쓰지 않는다(.py · requirements · PyInstaller 를 더하지 않는다).
  코드 주석의 '파이썬 `jobs.py` 그대로'는 동작의 출처 설명이다. 파이썬 도구가 뽑아 두었던 `golden/` · `ui/src/schema.json` · `core/src/holidays.json` 은 이제 손으로 고치는 원본이다.
- 구조(뿌리가 작업공간, 상자 이름 그대로):
  `hwp/`(jaenan-hwp — rhwp 로 서식 채우기) · `core/`(jaenan-core — 기상청 자료 → 칸 값, 받는 곳 고르기) · `reports/`(jaenan-reports — 보고서 한 벌씩) ·
  `ui/`(jaenan-ui — 화면이 부르는 것 중 PC 앱 · 서버 웹 입구가 같이 쓰는 몫: 카드 · 작업 이름 · 기억한 옵션 · 특보 목록 · 옵션 미리 채우기) ·
  `server/`(gn-report-server — 언레이드 보고서 서버, axum) · `app/`(jaenan-app — Tauri 2 PC 앱 `JaenanGisang`).
  런타임 자료: `template/`(서버 서식 · 아이콘 · 로고 · 지점표 · 격자 · 시군 경계 · 태풍 브리핑 틀 · `samples/` 재현 저장본), `samples/`(PC 앱 실제 사례 녹화).
  시험 자료: `golden/`(기준 값) · `fixtures/`(녹화한 HTTP 응답).
- **화면은 그 자리에서 바로 고친다** — `webui/static`(PC 앱 화면 · 서버 `/ui/…`) · `server/static`(감시 `/watch`). 사본 · sync 없음.
  같은 화면이 웹에서도 돈다: `webui/static/web.js` 가 `window.pywebview.api.X` 를 서버 `POST /api/ui/X`(`server/src/ui.rs`)로, 진행은 `GET /api/ui/ev`. gisang.day 보고서 창이 `/rep/` 로 넘겨 띄운다(gngsmap_rs `repui.rs`).
  대시보드 탭 [런처 열기](`app/src/dashlocal.rs`): gngsmap_rs 의 PC 대시보드 묶음을 처음 누를 때 내려받아 127.0.0.1:8012 에 띄운다 — 자료는 자체 API(이 PC 키 파일 `GN_KEYS_FILE`) 또는 gisang.day(`GN_SERVER_KEY` 로 `GN_ORIGIN`). 앱을 닫으면 내린다.
  **당분간 서버 경유**(2026-12-26, 기상청 호출 한도): 앱 · 보고서 서버가 키로 부르는 바깥은 모두 gisang.day 로만 — 스위치 `core/src/source.rs` `VIA_SERVER`. 새로 바깥을 부르는 코드도 `core::source::fetch` 로만(직접 부르지 않는다).
  배포 받는 곳(`app/src/relsrc.rs`): 앱 업데이트 · [런처 열기] 묶음은 **NAS 먼저**(기상 서버 주소 + `/release/` — 서버 `server/src/release.rs` 가 GitHub 배포 저장소를 10분마다 `/config/release` 에 거울질, 열쇠 없이 내줌, 끄기 `RELEASE_MIRROR=0`), 안 되면 GitHub. 설정 › 업데이트 › 받는 곳(prefs `update_source`)으로 GitHub 먼저로 바꿀 수 있다. 행망은 github.com 이 막힐 때가 있다.
  화면에 새 API 를 더하면 PC(`app/src/api.rs`)와 웹(`server/src/ui.rs`) 둘 다에 — 같이 쓸 수 있는 몫은 `ui/` 에.
  PC 앱은 `webui/static` 을 exe 에 넣으므로(Tauri frontendDist) 고치면 다시 빌드한다. JS 는 고친 뒤 `node --check` 로 문법만 본다.
- 빌드 · 시험(claude-dev 컨테이너): `cd /work/repos/jaenan_rs && cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`.
  커밋 전에 셋이 깨끗해야 한다(clippy 경고 0, 허용은 함수 하나씩 좁게). 새 상자(crate)는 사용자에게 묻고 더한다.
  app 은 리눅스에서도 GTK · WebKit 개발 꾸러미가 있어야 빌드된다(CI 가 깐다). 시험에서 앱 폴더를 바꿀 때는 `JAENAN_HOME` 말고 `home::set_test_root`(같이 도는 시험이 보지 않게).
- 키 · 토큰은 커밋하지 않고 로그 · 출력에 찍지 않는다. 키 파일(`api_keys.txt` · `server_token.txt` · 봇 토큰 …)을 읽지 않는다.
  **시험은 바깥 서비스를 부르지 않는다**(녹화 응답 · loopback · 가짜 값). 실제로 부르는 시험은 `#[ignore]` 로 두고 손으로만.
- **두 곳에서 고친다 — 역할 나누기(2026-12-14).** 저장소는 둘: GitHub `origin`(배포 · 빌드 기준)과 Forgejo `nas`(https://git.gisang.day/horizon49/jaenan_rs, 행망이 받는 곳).
  - **`main` 에는 NAS(언레이드 claude-dev) 쪽에서만 push 한다** — `main` push 가 곧 서버 배포라서. 합치면 `origin` · `nas` 둘 다에 같은 `main` 을 올린다. 앱 정식판 · 테스트판 빌드도 NAS 쪽에서만.
  - **행망 PC 는 가지에서만** — 시작할 때 `git pull`(nas `main`), `hm/무엇` 가지에 커밋, `git push nas hm/무엇`. `main` 에 직접 push 하지 않는다.
    행망이 맡는 것: 스방 · 내부망이 있어야 하는 것(`app/src/bangjae.rs`, `app/src/daily.rs` 의 스방 몫, 진짜 스방 자료로 확인 · 샘플 녹화).
    NAS 가 맡는 것: 보고서 서버 · 지도 서버 · 화면(webui) · 빌드 · 배포.
  - **겹치지 않게 미리 말한다** — 행망에서 고칠 파일 · 기능을 시작 전에 한 줄로(예: "행망: `bangjae.rs` 스방 다우지점"). 그동안 NAS 쪽은 그 파일을 건드리지 않는다.
    다 되면 NAS 쪽이 `git fetch nas` → `hm/…` 를 `main` 에 합치고 → 검사(fmt · clippy · test) → `origin` · `nas` 에 push(= 배포) → 필요하면 앱 빌드.
    오래 걸리는 가지는 중간에 `main` 을 한 번씩 받아 둔다(마지막 충돌을 줄인다).
- 배포(언레이드 Tower): `main` 에 push 하면 1분 갱신(`deploy/unraid/updater.sh`)이 이미지를 다시 만들어 `jaenan-weather-rs` 를 갈아 끼운다
  (만들던 보고서를 기다리고, `/health` 가 안 뜨면 앞 이미지로 되돌린다). 지금은 파이썬 판(:8765) 옆 :8766 — 갈아타기 · 되돌리기는 [docs/DEPLOY.md](docs/DEPLOY.md).
  `Dockerfile` 은 뿌리(빌드 문맥 = 저장소 뿌리), 서버만 만든다(`-p gn-report-server`).
- 보고서 단계: 오래 걸리는 보고서는 `jaenan_core::steps::step("이름")` 으로 단계를 알린다 — 서버 `/api/progress` · 로그 · PC 진행 칸이 단계별 시간을 보이고,
  서버는 `GN_REPORT_TIMEOUT`(기본 15분)을 넘기면 그 단계 이름으로 실패시킨다. 쓴 자료의 발표 시각은 `reports::Basis` 로 돌려준다(응답 `basis`).
- 윈도 설치 묶음(Velopack, packId `JaenanGisang`): `deploy/windows/pack.ps1` · 손으로만 도는 `.github/workflows/windows.yml` — [docs/WINDOWS.md](docs/WINDOWS.md).
  테스트판: 브랜치에서 `-f test=true` 로 돌리면 채널 `win-test`/`osx-test` · 프리릴리즈 `test`(덮어씀) — 설정 › 업데이트 '테스트판 미리 받기'를 켠 PC 만 받는다.
- 일일상황보고(1쪽 소방 · 2쪽 행안부 · 원자료 자동 받기 · 견본 서랍 · 실시간 미리보기): [docs/일일상황보고.md](docs/일일상황보고.md).
- 문서: `docs/` — 옵시디언 스타일(앞머리 · `[[링크]]` · 콜아웃). 서버 이관 기록 [docs/서버 Rust 이관.md](docs/서버%20Rust%20이관.md), PC 앱 계획 · 검증은
  `docs/Rust 리빌드 계획.md` · `docs/Rust 판 검증.md` · `docs/Rust 판 행망 시험 결과.md`.
- 코드 모양: `.claude/skills` — `idiomatic-rust` · `rust-errors` · `async-rust` · `rust-testing`(출처 rewrite-rs/skills, BSD-3 — `.claude/skills/LICENSE-rewrite-rs`).
