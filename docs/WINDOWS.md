---
title: 윈도 PC 앱 — 빌드 · 설치 묶음(Velopack)
updated: 2026-12-12
tags: [jaenan_rs, 윈도, 설치파일, velopack, tauri]
aliases: [WINDOWS, 설치 묶음]
---

# 윈도 PC 앱 — 빌드 · 설치 묶음

PC 앱은 `app/`(상자 `jaenan-app`, 실행 파일 `JaenanGisang`) — Tauri 2 껍데기에 화면 `webui/static` 을 그대로 띄우고, 보고서는 같은 작업공간의
`core` · `reports` · `hwp` 로 PC 에서 만든다(서버 중계는 고를 수 있다). 윈도 확인 목록은 [[Rust 판 검증]] · [[Rust 판 행망 시험 결과]].

| | 값 |
|---|---|
| 실행 파일 | `cargo build --release --locked -p jaenan-app` → `target/release/JaenanGisang.exe` → 묶음 안에서 **`기상보고서.exe`** |
| Velopack | packId **`JaenanGisang`** · mainExe `기상보고서.exe` · 제목 '기상재난관리' · 만든이 '경상남도' — 파이썬 설치판과 **같다**(파이썬 판도 다음 업데이트 때 이 판으로 넘어온다) |
| 판 | 마지막 커밋 시각 `v2026.11.27.1245`(태그) → semver `2026.11.271245`(`y.m.(d×10000+hm)`) |
| 설치 자리 | `%LOCALAPPDATA%\JaenanGisang\current\`(관리자 권한 없이) · 바탕화면 · 시작 메뉴 바로가기 |
| 업데이트 | 공개 배포 저장소 `Obsidiankorea/jaenan-report-release` 릴리즈(`app/src/update.rs` `RELEASE_REPO`) — 업데이트 때 `shipped.txt` 에 없는 파일(설정 · 로그 …)과 `api_keys.txt` · `main_prefs.json` · `emergency_prefs.json` 은 넘겨받는다 |
| 실리는 것 | exe · `template/`(깃에 있는 것, `template/samples` 빼고) · `samples/index.json`(사례 녹화 `.json.gz` 는 처음 누를 때 릴리즈 `samples` 에서 받는다 — `app/src/sample.rs`) · `shipped.txt` |
| 키 파일 | 새로 깐 PC 는 `%LOCALAPPDATA%\JaenanGisang\.gisang\api_keys.txt`(앱이 폴더를 미리 만든다 — `current` 밖이라 업데이트에 끼지 않고, 덮어쓰기 설치 때는 새 폴더로 옮긴다. 제거하면 같이 지워진다). 이미 `~/.gisang` 이나 `current\` 에 두고 쓰던 PC 는 그대로. 설정 › API 키 '키 파일 위치'에서 아무 파일 · 폴더나 고를 수 있다(`main_prefs.json` 의 `keys_file`, 차례는 `app/src/home.rs` `key_order`) |
| 빼는 것 | `api_keys.txt` · `wiki_seed.zip` — `vpk --exclude` 로 빼고, 묶은 뒤 nupkg · zip · Setup.exe 를 한 번 더 뒤져 있으면 멈춘다 |
| 그림 | `deploy/installer/icon.ico` · `splash.png`(다 만든 것 — 원본 `art.html`. 그리던 `build_art.py` 는 파이썬이라 옛 저장소에 남았다) |

화면(`webui/static`)은 Tauri `frontendDist`(`app/tauri.conf.json` → `../webui/static`)로 **exe 안에 들어간다** — 화면을 고치면 다시 빌드한다.

## 윈도 PC 에서 손으로

필요한 것: VS 2022 Build Tools(C++ 데스크톱) · rustup(stable, MSVC) · .NET 8 SDK · `dotnet tool install -g vpk --version 1.2.161`(앱의 `velopack` 상자와 같은 판) ·
git · PowerShell 7(`pwsh` — 스크립트가 BOM 없는 UTF-8 이라 윈도 PowerShell 5 는 한글이 깨진다). WebView2 런타임은 윈도 10/11 에 들어 있다.

```powershell
git clone https://github.com/Obsidiankorea/jaenan_rs.git; cd jaenan_rs
cargo test --release --locked -p jaenan-core -p jaenan-reports -p jaenan-app   # 녹화 응답 — 키 · 네트워크 없이
pwsh deploy/windows/pack.ps1                  # → dist\설치파일_rust\JaenanGisang-win-Setup.exe (올리지 않음)
pwsh deploy/windows/pack.ps1 -Release -Dry    # → dist\릴리즈\ (공개 묶음 꼴, 올리지 않음)
pwsh deploy/windows/pack.ps1 -Release         # 공개 배포 저장소에 올림(RELEASE_TOKEN 환경변수 또는 gh auth login)
```

- `-Release` 는 커밋 안 된 변경이 있으면 멈춘다(판 이름 = 커밋 시각이라 내용이 어긋난다). 같은 커밋을 두 번 올리면 태그가 겹쳐 실패한다.
- 개발 중에 exe 만 써 보려면 `cargo build --release -p jaenan-app` 뒤 `JaenanGisang.exe` 를 `template` 폴더와 같은 자리에 둔다(앱 폴더 = exe 옆).
  개발 빌드(`cargo run -p jaenan-app`)는 저장소 뿌리를 앱 폴더로 쓴다(`app/src/home.rs`, `JAENAN_HOME` 으로 바꿀 수 있다).

## GitHub Actions(손으로만)

`.github/workflows/windows.yml` — `workflow_dispatch` 만(push 로는 안 돈다). `windows-latest` 에서 시험 → `pack.ps1` → 묶음을 실행 화면 Artifacts(`jaenan-gisang-windows`, 7일)로.

```sh
gh workflow run windows.yml -R Obsidiankorea/jaenan_rs                    # 시험 · 빌드 · 묶기만
gh workflow run windows.yml -R Obsidiankorea/jaenan_rs -f publish=true    # 공개 배포 저장소에 올림 — 비밀값 RELEASE_TOKEN 필요
```

비밀값 `RELEASE_TOKEN`: `Obsidiankorea/jaenan-report-release` 에 릴리즈를 쓸 수 있는 토큰(Contents: Read and write). 저장소 Settings › Secrets and variables › Actions.

> [!warning] 아직 윈도에서 돌려 보지 않은 초안(2026-12-08)
> `pack.ps1` 은 옛 저장소 `build.py --rust`(+ `release-rust.yml`)를 줄마다 옮긴 것이다 — 리눅스 개발 PC(claude-dev)에는 윈도 · pwsh · vpk 가 없어 돌려 보지 못했다.
> 처음 한 번은 `publish` 없이 돌려 Artifacts 의 `JaenanGisang-win-Setup.exe` 를 윈도 PC 에 깔아 [[Rust 판 검증]] 목록대로 본 뒤 올린다.
> 볼 것: 한글 파일 이름(`기상보고서.exe` · `dist\릴리즈`)이 깨지지 않는지, 묶음 파일 수가 옛 `build.py --rust` 와 같은지(`[묶음] … 파일 N개`), 설치 · 업데이트 넘겨받기.

## 테스트판

브랜치에서 만든 판을 **체크한 PC 만** 먼저 받게 한다(2026-12-12).

```sh
gh workflow run windows.yml -R Obsidiankorea/jaenan_rs --ref live-preview -f publish=true -f test=true
```

**묶기 · 올리기**
- `pack.ps1 -Release -Test` 는 Velopack 채널 `win-test`, 맥은 `TEST=1 pack.sh` 로 채널 `osx-test`.
- 배포 저장소의 고정 프리릴리즈 `test` 를 지우고 새로 올린다. 테스트판은 늘 하나뿐이다.
- 정식 「최신」(latest)에는 잡히지 않는다.

**NAS 거울**
- `server/src/release.rs` 가 `test` 릴리즈를 `/release/test/` 에 받아 둔다.
- 릴리즈를 지우면(404) 거울도 비운다.
- `status.json` 의 `test` 에 그 이름이 있다.

**앱**(`app/src/update.rs`)
- 정식 채널(`win` · `osx`)은 늘 밝혀 묻는다. 테스트판이 깔린 PC 도 체크를 끄면 정식 채널로 돌아오게 하려는 것이다.
- 설정 › 업데이트 › **테스트판 미리 받기**(prefs `update_test`)를 켜면 테스트 채널도 묻는다. 둘 중 판 번호가 더 높은 것을 받는다.
- 테스트 채널을 못 물어도 정식판 확인은 그대로 된다.
- 반대로 정식판 목록을 어느 곳에서도 못 읽으면(맥용 파일이 빠진 정식판 — `releases.osx.json` 이 404) 테스트판만이라도 받는다.
  더 새 테스트판이 없으면 '최신'이 아니라 '확인 실패'로 알린다.

| | |
|---|---|
| 판 번호 | 정식판과 같은 꼴(커밋 시각). 브랜치에 main 을 합치면 합친 시각이라 정식판보다 높다 |
| 체크를 끄면 | 되돌려 깔지 않는다 — 다음 정식판(더 높은 번호)이 나오면 그리로 |
| 끝내기 | 브랜치를 main 에 합쳐 정식으로 올리고, 배포 저장소의 `test` 릴리즈를 지운다 |

## 맥(Apple Silicon) 설치판 — 서명 없음

`windows.yml` 이 윈도와 나란히 `macos-latest` 에서 `deploy/mac/pack.sh` 로 묶고(Velopack 채널 `osx` → `releases.osx.json` · `.pkg` · Portable zip),
`publish=true` 면 윈도 릴리즈가 생긴 뒤 같은 태그에 `gh release upload` 로 붙인다. NAS 거울은 릴리즈 파일을 전부 받으므로 `/release/app/` 에 같이 온다.

| | 값 |
|---|---|
| 설치 | `JaenanGisang-osx-Setup.pkg` → `/Applications` · 실행 파일 `JaenanGisang` |
| 쓰는 자리 | `~/Library/Application Support/JaenanGisang`(설정 · 로그 · 출력 · 서식 사본) — 앱 묶음 안에는 쓰지 않는다. 켤 때 판이 바뀌었으면 묶음의 `shipped.txt` 파일을 거기로 옮긴다(`home.rs` `sync_bundle`) |
| 업데이트 | 윈도와 같은 곳(NAS → GitHub), 목록만 `releases.osx.json` · 넘겨받기 없음 |
| 서명 | 없음(애플 개발자 인증서 없이) — 처음 열 때 '확인되지 않은 개발자': 우클릭 › 열기, 또는 시스템 설정 › 개인정보 보호 및 보안 › '그래도 열기' |
