---
tags: [재난상황보고서, 서버, rust, 이관]
aliases: [서버 이관, gn-report-server, 보고서 서버 Rust]
updated: 2026-12-09
---
# 서버 Rust 이관 — 보고서 서버(`jaenan-weather` :8765)를 파이썬 없이

> [!note] 옛 저장소에서 옮긴 문서(2026-12-08)
> 표의 파이썬 파일 이름(`app.py:314` · `jobs.py` …)은 옛 저장소(재난상황보고서 `main`)의 것이다. Rust 코드 자리는 이 저장소 뿌리 기준(`server/src/…`).

언레이드 보고서 서버(`server/`, 파이썬 `python -m server`)를 **Rust 하나(`server`, 상자 `gn-report-server`)** 로 옮긴다.
대시보드(gngsmap_rs, Rust axum)와 같은 모양 — 웹 서버 + 화면 파일. ← [[DEPLOY]] · [[Rust 리빌드 계획]] · [README](../README.md)

> [!note] 정한 것 (2026-12-07)
> - 파이썬 판과 견주는 비교 시험(parity)은 만들지 않는다 — 파이썬을 읽고 바로 Rust 로. 시험은 빌드 · fmt · clippy(-D warnings) · 짧은 단위 시험.
> - **pyhwpx(윈도 한글 자동화)는 버린다** — 한글 파일은 rhwp(`hwp`) 로만. pyhwpx 로만 되던 것은 표에서 **버림**.
> - 옮기지 않은 작업은 **501 + 작업 이름**으로 답한다 — 가짜 결과를 내지 않는다.
> - 다 옮기면 Rust 만 담은 **새 저장소**로 들어낸다 — [[#저장소 나누기]].

## 상태 표 (서버 경로)

상태: **있음** = Rust 서버가 답한다 · **일부** = 답하지만 빠진 것이 있다 · **없음** = 아직(501/404) · **버림** = 옮기지 않는다.
'엔진' = 그 일을 하는 Rust 코드가 `core`/`reports`/`hwp` 에 이미 있나.

| 경로 | 하는 일 | 파이썬 (파일:줄) | 크기 | 엔진 | 상태 |
|---|---|---|---|---|---|
| `GET /` · `/health` | 살아 있나 · 판 · 시각 · `busy` · 봇 상태 · rhwp 판 · `data_source`(고른 곳 · 서버 갈래 건강 · 마지막 갈래) | `app.py:314-319` | 작음 | 필요 없음 | 있음 |
| 토큰 인증 | `Authorization: Bearer` 또는 `?token=`, 시간 일정 비교, 토큰 없으면 막힘 | `app.py:113-122,300-306` | 작음 | 필요 없음 | 있음(`auth.rs`) |
| 키 가리기 | 로그 · 응답의 `authKey=` · 봇 토큰 · 서버 토큰 `***` | `app.py:125-143,631-642` | 작음 | 필요 없음 | 있음(`auth::mask`) |
| `GET /api/jobs` | 작업 목록 {설명, 인자} | `app.py:322`, `jobs.py:1016-1046` | 작음 | 필요 없음 | 있음 |
| `GET·POST /api/run/<작업>` | 보고서 만들기(캐시 2분 · 같은 요청 합치기 · 일꾼 수 · `?image=1`) | `app.py:171-262,399-428`, `worker.py`, `jobs.py:1049-1083` | 중 | [[#보고서 작업]] | 있음(`queue.rs` · `jobs.rs`) |
| `GET /api/progress` | 지금 만드는 보고서들 — 경과 · 자료별 성공/실패 · 마지막 자료 | `app.py:335-337`, `worker.py:64-81`, `kma_guard.py:79-84` | 작음 | 필요 없음 | 있음 |
| `GET /files/<이름>` | 만든 파일 | `app.py:621-628` | 작음 | 필요 없음 | 있음 |
| 출력 정리 | 하루 지난 것 · 200개 넘는 옛것 지우기 | `app.py:250-261` | 작음 | 필요 없음 | 있음 |
| `GET·PUT /api/settings` | PC 가 보낸 긴급보고서 · 특보 옵션 · 봇 설정 저장(형식 검사 · 512KB) | `app.py:324-326,430-457`, `settings.py` 131줄 | 작음 | 필요 없음 | 있음(`store.rs`) |
| `GET·POST /api/requests` | 기능개선요청 게시판(`/config/requests.json`) | `app.py:346-348,501-514`, `requests_store.py` 54줄 | 작음 | 필요 없음 | 있음(`store.rs`) |
| `GET /api/kma/<api/typ0x/…>` | PC 런처 기상청 중계(서버 키를 붙여) | `app.py:383-397` | 작음 | 필요 없음 | 있음 |
| 기상청 호출 지키미 | 30초 · 502~504 한 번 더 · 끊기 · 7분 넘으면 한 번만 · 지도 서버 `/api/alerts/raw` · `/api/kma/raw` · `/api/kma/pass`(X-GN-Key) 먼저, 못 닿으면 2분 직접 | `kma_guard.py` 269줄 | 중 | 있음(`core::source` — PC 앱과 같은 차례) | 있음(`fetch.rs` → `core::source`, [[#자료 받는 곳 선택]]) |
| `GET·PUT /api/data-source` · `POST /api/data-source/check` | 자료 받는 곳(`auto` · `server` · `kma`) 보기 · 바꾸기 · 두 갈래 연결 확인(토큰). 화면 `/ui/source.html` | (새로 — 파이썬 판에 없음) | 작음 | 있음(`core::source`) | 있음 |
| `GET /api/river` | 하천 수위 표 행(지도 서버 → 홍수통제소) | `app.py:340-345`, `river.py` 185줄 | 작음 | 일부(`nature::meeting` 이 이 주소를 부른다) | 있음(`river.rs`) |
| `GET /api/phrases/meeting` | 상황판단회의 Ⅱ장 문구 후보(`template/상황판단회의_문구.json`) | `app.py:338-339`, `jobs.py:702-707` | 작음 | 필요 없음 | 있음 |
| `GET /api/logos` · `/api/logos/img` · `PUT /api/logos/selected` · `POST /api/logos` | 로고 목록 · 미리보기 · 고르기 · 올리기(PNG · JPG · WEBP → PNG) | `app.py:370-380,601-619`, `logos.py` | 작음 | 있음(`image` — png · jpeg · webp 기능) | 있음(`logos.rs` — PNG · JPG · WEBP 를 PNG 로, 2000px 넘으면 줄인다) |
| `GET /api/bot` · `POST /api/bot/update` | 텔레그램 봇 상태 · 중계(relay) 받기 | `app.py:327-330,475-499`, `telegram_bot.py` 649줄 | 큼 | 없음 | 있음(`telegram.rs` — relay 중복 막기 sqlite) |
| 텔레그램 봇(롱 폴링) | `/움짤` · `/종합` … 정해진 명령 → `/api/run` 과 같은 만들기 | `telegram_bot.py` | 큼 | 없음 | 있음(`telegram.rs`) |
| `/watch` · `/watch/app.js` · `/watch/style.css` | 감시 화면(`server/static`) | `watch_web.py:9-16` | 작음 | 필요 없음 | 있음 |
| `GET·PUT /api/watch/config` · `GET /api/watch/status` · `POST /api/watch/check` · `/test` | 감시 설정 · 상태 · 지금 확인 · 시험 전송(Origin 검사 · 16KB) | `watch_web.py:17-69` | 작음 | 필요 없음 | 있음(`routes::watch_api`) |
| 감시 서비스(배경) | 특보 · 시우량 기준 넘으면 텔레그램(지도 서버 자료 먼저 · 기상청 직접, sqlite 상태) | `watch_service.py` 677줄 | 큼 | 없음 | 있음(`watch.rs` — 기상청 직접 특보의 구역 이름은 세부구역 규칙 그대로, 강수는 `emergency::forecast_table`) |
| `GET /api/wiki` · `/api/wiki/zip` · `POST /api/wiki` | 위키 판 · 묶음 받기 · 올리기(올리기 열쇠) | `app.py:349-367,581-599`, `wiki_store.py` 302줄 | 중 | 없음(zip — 새 상자 필요) | 있음(`wiki.rs` · `zipfile.rs` — zip 읽기 · 쓰기는 flate2 위에 손으로) |
| `GET·POST /api/wiki/note` | 위키 글 하나 읽기 · 고치기 요청(409 충돌) | `app.py:355-360,516-532`, `wiki_store.py` | 중 | 없음 | 있음(`wiki.rs`) |
| `POST /api/wiki/admin/login` · `/passwd` | 위키 관리자(scrypt · 서명 열쇠) | `app.py:562-579`, `wiki_admin.py` 137줄 | 중 | 없음(scrypt) | 있음(`wiki.rs` · `crypto.rs` — scrypt 는 sha2 위에 손으로, RFC 7914 시험 값) |
| `GET·POST /api/wiki/ai` | 위키 AI 편집(Anthropic API · 작업) | `app.py:534-560`, `wiki_ai.py` 366줄 | 큼 | 없음 | 있음(`wiki_ai.rs` — Messages API 를 reqwest 로(SSE), 거절이면 서버 쪽 대체 모델 `fallbacks: "default"`) |
| 위키 자동 올리기(배경) | `/wiki_src` 를 10분마다 묶어 새 판 | `wiki_store.py:140-183,290-302` | 중 | 없음 | 있음 |
| 화면 파일 | `server/static`(감시) · `webui/static` — `GN_STATIC` 폴더에서 | (파이썬은 감시 셋만) | 작음 | 필요 없음 | 있음(`/watch` · `/ui/…`) |

## 보고서 작업

`jobs.py` 의 `작업들`(23줄 표 `jobs.py:1016-1046`)과 그것을 만드는 Rust 함수. Rust 함수는 모두 PC 판(`app/src/local.rs`)이 이미 쓰고,
녹화 재생 기준 시험(`reports/tests/golden_*.rs`)이 파이썬 서버판과 같음을 본 것이다.

| 작업 | 무엇 | 파이썬 | Rust 함수 | 엔진 | 서버 상태 |
|---|---|---|---|---|---|
| `weather` | 기상상황보고 HWP | `jobs.py:283-296,328-389,626-687` | `core::full` + `reports::situation` + 날씨누리 지도 | 있음 | 있음 |
| `daily` | 일일상황보고 HWP | `jobs.py:298-312,391-489` | `core::full` + `reports::situation` + `daily_daw_kma` | 있음(스방 셋은 도커에서 못 받음 — 기상청) | 있음(스방 셋은 알리고 기상청 · 비움 — 파이썬과 같다) |
| `wait1700=1` | 17시 발표 전이면 `{waiting:true}` | `jobs.py:314-343` | — | 없음(통보문 · 단기 발표 시각 보기만 새로) | 있음 |
| `alert_compact` · `alert_compact_n` | [특보] 칸 지역 축약 — 빠진 육상 구역이 n개(기본 5) 이하면 `전 시군 (제외 : 함양^서북부^, 거창^북부^)`(해상 특보는 그대로) — PC 판 `hwp_alert_compact` · `hwp_alert_compact_threshold` | `jobs.py:344`, `kma_data_processor._maybe_compact_regions` | `core::alerts::TextOpts::compact` | 있음 | 있음 |
| `alert_pre=1` | [특보] 칸에 예비특보 줄(`<호우예비특보2개시군> … 예상 8/16 오후(12~18시)`, 기본 끔 — 끄면 예비특보 줄은 하나도 없다) — PC 판 설정 `alert_pre_weather` · `alert_pre_daily` | `jobs.py`(`kp.ALERT_PRE`) | `core::alerts::TextOpts::pre` | 있음 | 있음 |
| `nature` | 호우 대처상황 HWP | `jobs.py:492-620` | `reports::nature::nature` | 있음 | 있음 |
| `meeting` | 상황판단회의 HWP(POST 본문 문구) | `jobs.py:697-1000` | `reports::nature::meeting` | 있음 | 있음(하천 수위는 지도 서버 `/api/river`) |
| `outlook` · `rainfc` | 풍수해 기상전망 · 강우예상 HWP | `climate.py:610-726` | `reports::climate::{outlook,rainfc}` | 있음 | 있음 |
| `cold` · `snow` · `winter` · `winter5` | 한파 · 대설 · 기상전망 · 상세전망 HWP | `climate.py:428-600` | `reports::climate::{cold,snow,winter,winter5}` | 있음(현재기온은 기상청 AWS — 스방 · gisang 은 PC 길) | 있음(현재기온 기상청 AWS) |
| `typhoon` · `typhoon_meeting` | 태풍 예상경로 · 태풍 회의 HWP | `typhoon.py:380-478` | `reports::typhoon::{route,meeting}` | 있음 | 있음 |
| `typhoon_brief` | 태풍 4기관 브리핑 HTML | `typhoon.py:388-445`, `typhoon_brief.py` | `reports::typhoon_brief::make` | 있음 | 있음 |
| `report` | 긴급상황보고 HWP | `jobs.py:226-266` | `reports::emergency::report` | 있음 | 있음 |
| `kakao` | 카톡보고 txt + png | `jobs.py:187-201`, `weather_report_generator.py` | `reports::kakao::make` | 있음 | 있음 |
| `alert` | 특보 지도 모자이크 PNG | `jobs.py:165-184`, `main.run_alert_image_task` | `reports::alert_img::make` | 있음 | 있음 |
| `temp` | 3일 기온표 PNG | `jobs.py:204-208`, `daily_temp.py` | `reports::temp_table::make` | 있음 | 있음 |
| `rain` · `forecast` | 실측 · 예측 3/6 PNG | `jobs.py:154-162`, `emergency/dialog.py` | `reports::quick::{rain_with,forecast_with}` | 있음 | 있음 |
| `combo` | 강수현황 종합 PNG(`pages` · `theme`) | `jobs.py:142-151`, `emergency/combo*.py`(크로미움으로 HTML 찍기) | `reports::quick::combo` — **크로미움 없이 직접 그린다** | 있음(단위 `combo_unit` 시군별 · 시군별 N개소 · 다우지점 순위, 1~2장 나누기 — 서버 설정 `emergency_prefs.json` 의 `combo_*`) | 있음(`pages` · `theme`) |
| `gif` | 강수 예측 움짤 GIF | `jobs.py:136-139`, `emergency/rain_gif.py` | `reports::quick::gif_with` | 있음 | 있음 |
| `sample=YYYYMMDDHHMM` | 저장본(`template/samples/긴급`)으로 재현 | `jobs.py:1068-1071`, `emergency/sample_cache.py` | — (Rust 샘플은 `samples/*.json.gz` 녹화 — 꼴이 다르다) | 없음 | 있음(`sample.rs` — 색인의 url 로 찾는다, 없으면 평소대로 받는다) |
| `basis` · `notice` 응답 | 쓴 자료의 발표 시각 `[{name, at}]` · 알릴 말 | `jobs.py:821-850`, `climate.py:_기준` | `reports::Basis` — `nature::{nature, meeting}` · `climate::{cold, snow, winter}` 가 돌려준다 | 있음 | 있음(PC 앱은 [자료 기준] 창) |
| pyhwpx 길(`넣는길` = pyhwpx_report) | 풍수해보고를 한글 COM 으로 | `jobs.py:514-519` | — | — | **버림** |

## Rust 서버 짜임 (`server`, 상자 `gn-report-server`)

| 파일 | 하는 일 | 파이썬 |
|---|---|---|
| `main.rs` | 켜기 · 끄기(SIGTERM) · `App`(설정 · 키 · 지키미 · 줄) | `app.켜기` |
| `conf.rs` | 환경변수 → 자리 · 수(아래 [[#배포 메모 (Dockerfile)]]) | 곳곳 `os.environ` |
| `keys.rs` | `api_keys.txt`(`GISANG_KEYS` → `~/.gisang` → `<뿌리>/api_keys.txt`) — 값은 찍지 않는다 | `config.load_api_keys` |
| `auth.rs` | 토큰 · 시간 일정 비교 · 키 가리기 | `app._허락` · `가리기` |
| `routes.rs` | 경로 전부 · `no-store` · 감시 보안 머리글 | `app.처리` · `watch_web` |
| `queue.rs` | 캐시 2분 · 같은 요청 합치기 · 일꾼 수 · busy · 진행 · 파일 옮기기 · 정리 | `app.만들기` · `worker.py` |
| `jobs.rs` | 작업표 · 인자 고르기 · 작업마다 `jaenan_reports` 부르기 · 17시 대기 · 날씨누리 지도 | `jobs.py` · `climate.py` · `typhoon.py` |
| `fetch.rs` | 기상청 지키미(`jaenan_core::Fetch`) — 갈래 고르기 · 차례는 `jaenan_core::source`(PC 앱과 같은 코드), 여기는 보내기(`Transport` — X-GN-Key · 자리 · 다시 묻기) · 끊기 · 진행 | `kma_guard.py` |
| `watch.rs` | 감시 — 설정 검사 · 지도 서버/기상청 자료 · 강수/특보 판단 · sqlite 상태와 보낼 줄 · 다시 보내기 · 특보 지도 붙이기 | `watch_service.py` |
| `wiki_ai.rs` | 위키 AI 편집 — 볼트 색인 · 점수 검색 · 프롬프트 · SSE 받기 · 답 검사(경로 · 머리말 · 링크) · 작업 id | `wiki_ai.py` |
| `wiki.rs` · `zipfile.rs` · `crypto.rs` | 위키 판 · 올리기 · 자동 묶기 · 글 고치기 요청 · 관리자(scrypt · 서명 열쇠) | `wiki_store.py` · `wiki_admin.py` |
| `telegram.rs` | 봇 — 롱 폴링 · relay(`/api/bot/update`, sqlite 로 같은 Update 한 번만) · 명령 → 줄 → 사진/문서 보내기 | `telegram_bot.py` |
| `sample.rs` | `sample=` 저장본 재현(`template/samples/<긴급|자연재난>/<시각>`) | `emergency/sample_cache.py` |
| `river.rs` · `logos.rs` · `store.rs` · `botcmd.rs` | 하천 수위 · 로고 · 설정/게시판 · 봇 명령표 | `river.py` · `logos.py` · `settings.py` · `requests_store.py` · `telegram_bot.이름검사` |

- 보고서는 `spawn_blocking` 스레드 하나에서 처음부터 끝까지 만든다(보고서 코드의 스레드 지역 값이 섞이지 않게 — 파이썬은 일꾼 프로세스였다). 동시 수는 [[#동시에 만들기]], 기상청 직접 동시 호출 `KMA_CONCURRENCY`(3), 지도 서버 동시 부름 `GN_CONCURRENCY`(4).
- 지도 서버는 api_keys 의 `GN_URL`(기본 `http://172.17.0.1:8002`) · `GN_API_KEY` — 열쇠가 없으면 지도 서버를 부르지 않고 기상청에 직접(이 서버 `ORG_API_KEY`). 어느 쪽을 쓸지는 [[#자료 받는 곳 선택]].
- 시험: 단위 시험 + 루프백(가짜 지도 서버로 지키미 차례 · 경로 · 줄 전체). 바깥 서비스는 부르지 않는다.

## 자료 받는 곳 선택

> **당분간 서버 경유(2026-12-26 부터)** — 기상청 API 호출 한도를 넘겨, 아래 고르기가 무엇이든 **키로 부르는 바깥**(apihub-pub · apihub · 공공데이터포털 · 브이월드, 하천은 홍수통제소)은 지도 서버(gisang.day)에서만 받는다.
>
> - 스위치는 한 곳: `core/src/source.rs` 의 `VIA_SERVER`(안내 글은 `VIA_SERVER_NOTE`). **풀 때는 `false` 로** — 고르기 · 자동 전환 · 화면이 아래 표대로 돌아온다. 사람이 골라 둔 값은 지우지 않고 그대로 둔다. `webui/static/notices.json` 의 `2026-12-26-via-server` 글도 새 글로 갈음한다.
> - 서버가 안 되면 4초 뒤 한 번 더 묻고, 그래도 안 되면 자료 이름과 안내를 대며 실패한다(직접 묻지 않는다). 그 뒤 2분은 기다리지 않고 한 번씩만. **나스가 정말 멈췄을 때만**(닿지 않음 · 5xx 에 더해 `/healthz` 도 약 20초 동안 안 됨) 이쪽 기상청 키로 2분씩 직접 받는다 — 기상청이 답하지 않는 것 · 응답 없음 · 열쇠 거절 · 4xx 는 멈춘 것이 아니다([[나스가 멈췄을 때]]). 키가 없는 바깥(날씨누리 · 산림청 · 태풍 지도)은 예전처럼 서버 먼저, 길이 없으면 직접.
> - 요청마다 `X-GN-Strict: 1` 을 붙인다(기한 지난 특보는 받지 않음). 답에 `X-GN-Got-At` 이 있으면 기한 지난 자료 — 보고서 메모에 '○○ — 12.26. 18:40 에 받아 둔 자료' 한 줄, 특보면 실패로 본다.
> - 열쇠는 `GN_API_KEY`, 비었으면 `GN_SERVER_KEY`(같은 서버의 같은 열쇠 — 나눠 준 키 파일에는 이것만 있는 것이 많다). 주소가 다른 서버로는 보내지 않는다.
> - [런처 열기]는 늘 gisang.day 에서 받기로 뜨고, 'gisang.day 가 안 되면 기상청 API 로' 자동 전환은 나스가 **멈춘 채** 10분 이어질 때만 한다(자료가 늦은 것은 까닭이 아니다 — 이때 `GN_SELF_OK=1` 로 띄운다). 옛 판 앱이 '자체 API'로 띄워도 새 대시보드 묶음이 서버 경유로 바꾼다(gngsmap_rs `server/src/via.rs`).
> - 보고서 서버 중계(`/api/kma/…`)도 지도 서버를 거친다. 안 되면 502 + `X-GN-Kma-Fail` — 중계를 쓰는 옛 판 앱도 직접 묻지 않게. 지도 서버가 멈췄으면 이 서버 키로.

보고서 엔진은 NAS 서버(`gn-report-server`)와 윈도 앱(`app`) 두 꼴로 나간다. 기상청 자료를 받는 길은 **두 갈래** — 둘 다 같은 코드(`core/src/source.rs`)가 고른다.

| 갈래 | 무엇 | 열쇠 |
|---|---|---|
| 지도 서버 | 우리 대시보드 서버(gngsmap_rs, `GN_URL`) — `/api/alerts/raw`(특보 원자료) · `/api/kma/raw`(받아 둔 원문) · `/api/kma/pass`(제 키로 대신) · `/api/report-data/*`(정시 관측 · 조위 · 산사태 그림 · 브이월드 타일 · 날씨누리 지도) | `GN_API_KEY` → `X-GN-Key` |
| 직접 | apihub-pub · 날씨누리 · 태풍 지도 · 조위(공공데이터포털) · 브이월드 · 산림청에 바로 | 이쪽 `ORG_API_KEY` · `DATA_GO_KR_KEY` · `VWORLD_KEY` |

고르기(`DataSource`, 기본 **서버 먼저**):

| 값 | 화면 | 하는 일 |
|---|---|---|
| `auto` | 서버 먼저(자동) | 지도 서버 → 못 닿거나 5xx · 열쇠 거절이면 **2분 동안** 기상청 직접. 지도 서버에 길이 없는 자료(통보문 PDF · 태풍 지도 · apihub-pub 밖)는 바로 기상청 직접 |
| `server` | 서버만 | 기상청에 직접 묻지 않는다. 서버가 안 되거나 길이 없는 자료는 **자료 이름을 대며 실패**(예: `날씨누리 특보 지도 — '서버만'인데 지도 서버에 이 자료를 받는 길이 없습니다`) |
| `kma` | 기상청 직접만 | 지도 서버를 부르지 않는다 |

- 지도 서버가 '기상청 실패'(502 + `X-GN-Kma-Fail`)로 답하거나 기다리다 끊기면 그 답을 쓴다 — 같은 기상청을 또 두드리지 않는다(파이썬 `kma_guard` 와 같다).
- 어디에 적나: PC 앱은 `main_prefs.json` 의 `data_source`(+ 옛 판이 읽는 `kma_first` 를 같이 — 기상청 직접만 = `kma`), 주소 · 열쇠는 `api_keys.txt` 의 `GN_URL` · `GN_API_KEY`.
  옛 설정 `kma_first: "kma"`('API 직접')는 기상청 직접만으로 읽는다. 연결 프로그램 판의 옛 두 칸 '데이터 받는 곳'도 같은 값을 보이고 바꾼다.
  서버는 환경변수 `GN_DATA_SOURCE` > 설정 폴더 `launcher_prefs.json` 의 `data_source` > `auto`. PC 가 `/api/settings` 로 특보 옵션을 보내도 이 열쇠는 지우지 않는다.
- PC 앱에 지도 서버 열쇠가 없고 기상 서버 토큰(`WEATHER_SERVER_TOKEN`)만 있으면 서버 갈래는 보고서 서버 중계(`/api/kma/…`)로 간다(행망 PC — 예전 '서버' 길과 같다).
- 상태: 서버 `/health` 와 `GET /api/data-source` 의 `data_source` — `{mode, from, server: {ready, state(ok · down · error · off · unknown), ok, fail, down_left, last_error, url, key_set}, kma: {ok, fail, key_set}, last: {track, item, ok, ago}}`(열쇠 값은 싣지 않는다).
  `/api/progress` 의 작업마다 `tracks: {server, kma}`. 로그: 서버 → 기상청으로 물러설 때 `[자료 받는 곳] <자료>: 지도 서버 안 됨(…)` (경고), 부를 때마다는 debug.
- 화면: PC 앱 설정 › **자료 받는 곳**(`webui/static/panels/set_source.js` — 세 칸 고르기 · 서버 주소 · 열쇠 · [연결 확인] · 지금 상태).
  서버는 같은 판을 `/ui/source.html`(토큰 — `?token=` 또는 물음)로 — 주소 · 열쇠는 NAS `api_keys.txt` 라 보기만, 고르기만 바꾼다(`PUT /api/data-source {"mode": "server"}`).
- [연결 확인]: 지도 서버 `/api/alerts/raw`(닿나 · 열쇠를 받나 — 404 도 '열쇠 받음') + 기상청 특보 현황 한 번(키가 맞나).
- 보고서 자료 길(대시보드 `/api/report-data/*` — 계약은 gngsmap_rs `docs/REPORT-DATA.md`). 모두 `X-GN-Key`, 보고서를 만들 때만 부른다:

  | 자료 | 보고서가 만드는 주소 | 서버 갈래 | 없을 때(`auto`) |
  |---|---|---|---|
  | 정시 관측 | apihub `awsh.php?[var=RN\|TA]&tm=…` | `/api/report-data/aws-hourly?format=awsh&<같은 인자>`(awsh 글 꼴 — 파서 그대로) → 404 · 400 이면 `/api/kma/pass` | 서버 갈래 안에서 대신 받기. `var` 가 다른 것(WS …)은 바로 대신 받기 |
  | 조위 | `apis.data.go.kr/…/GetSurveyTideLevelApiService?…` | `/api/report-data/tide?<인자 — serviceKey 빼고>`(같은 JSON) | 4xx 면 **이 자료만** 직접(`DATA_GO_KR_KEY` 가 있을 때만 — 없으면 부르지 않고 실패) |
  | 산사태 그림 | `gn-report://sansatai/slide-img?srs=3857&bbox=<vb 미터 셋째 자리>&w=<mw>&h=<mh>`(slide.rs 가 먼저 묻는 지도 서버 전용 주소) | `/api/report-data/slide-img` — 분석 시각은 머리 `x-anal`(`Fetch::last_anal` → 'YYYY-MM-DD HH:00:00') | 못 받으면 slide.rs 가 산림청 길(getRealTimeMapView → HAZARD)로. 기상청 직접만이면 지도 서버를 부르지 않고 바로 산림청 |
  | 브이월드 타일 | `api.vworld.kr/…/{VWORLD_KEY}/{층}/{z}/{행}/{열}.{ext}` | `/api/report-data/vworld-tile?layer=&z=&x=<열>&y=<행>` | 이 자료만 직접 — `VWORLD_KEY` 가 있을 때만 |
  | 날씨누리 특보 지도 | warning.do → 그림 | `/api/report-data/nuri` → `nuri/img` | 날씨누리 직접 |

  - 키 자리(`{DATA_GO_KR_KEY}` · `{VWORLD_KEY}`)는 직접 길에서만 채운다(`Transport::kma`) — 지도 서버에는 키를 보내지 않는다.
  - 지도 서버 마지막 길의 4xx(401 · 403 밖)는 '그 자료가 없다' — 서버 갈래를 쉬게 하지 않고 그 자료만 직접. 5xx · 못 닿음 · 열쇠 거절만 2분 쉰다.
    502 + `X-GN-Upstream-Fail`(또는 `X-GN-Kma-Fail`)은 그 답을 쓴다 — 같은 요청을 되풀이하지 않는다.
  - '서버만'은 바깥(기상청 · 조위 · 브이월드 · 산림청 · typgis)을 부르지 않는다. '기상청 직접만'은 대시보드를 부르지 않는다.
- 지도 서버 길이 없는 것: 태풍 진로도 바탕(typgis WMS — 늘 직접, '서버만'이면 실패) · 날씨누리 특보 페이지 글 · 산림청 `getRealTimeMapView`(서버 길에서는 쓰지 않는다).
  **날씨누리 통보문 PDF(rpt_wid)는 받지 않는다** — PC 앱은 가장 최신 발표의 링크를 브라우저로 연다(`app/src/notice.rs`, 미리 받기 없앰).

## 동시에 만들기

보고서를 하나씩 기다리지 않게 — 몇 개까지 같이 만들지 고른다(`core/src/parallel.rs`, 서버 줄 · PC 앱 실행이 같이 쓴다).

| | 서버(`gn-report-server`) | PC 앱 |
|---|---|---|
| 어디에 | 환경변수 `GN_REPORT_PARALLEL` > `/config/launcher_prefs.json` 의 `report_parallel` > `REPORT_WORKERS`(기본 3) | 환경변수 `GN_REPORT_PARALLEL` > `main_prefs.json` 의 `report_parallel` > **1**(예전처럼 하나씩) |
| 바꾸기 | `PUT /api/data-source {"parallel": 1~6}`(토큰, `mode` 와 같이 또는 따로) · `/ui/source.html` | 설정 › 자료 받는 곳 '동시에 만들기' |
| 보기 | `/health` · `GET /api/data-source` 의 `parallel {value, effective, from, mem_cap, max, running}` | 같은 판 |

- 1 = 하나씩 ~ 6. 넘는 것은 차례를 기다린다(앱 진행 칸 '대기', 하나씩 중지 · 빼기 그대로). `/health` 의 `busy` 는 만들거나 기다리는 수 그대로 — `deploy.sh` 의 기다리기는 바뀌지 않는다.
- **메모리**: 보고서 하나에 약 800MB 를 잡고, 컨테이너(cgroup) 메모리 한도로 나눈 수를 넘지 않는다 — `--memory 6g` → 6, `2g` → 2(위 갈아 끼우기 명령은 2g). 판에 '메모리 한도로 막힘'을 보인다.
- **같은 자료는 한 번**: 같이 도는 보고서는 받은 자료를 나눠 쓴다(`source::SharedCache` — 같은 주소를 동시에 물으면 한 번만 부르고 나머지는 기다렸다 같은 답, 2분 기억, 서버 256MB · 앱 128MB 까지).
  저장본 재현(`sample=`) · 감시 · 산사태 그림(x-anal)은 나눠 쓰지 않는다. 기상청 직접은 `KMA_CONCURRENCY`, 지도 서버는 `GN_CONCURRENCY` 자리를 넘지 않는다(대시보드 대신 받기 동시 3 · 타일 4).
- **겹치지 않게**: 서버는 작업마다 `.work/<무작위>` 폴더에서 만들고 출력으로 옮길 때 잠금 아래 이름을 고른다. 앱은 출력 · 작업 기록 이름을 쓰기 전에 잡아 둔다(`api::unique`). HWP(rhwp) · 그림은 작업마다 제 스레드 · 제 파일.
- 알아 둘 것: 앱에서 [중지]는 그 작업의 자리를 바로 내주지만, 이미 도는 막는(blocking) 단계는 끝까지 돈다 — 잠깐 한도보다 하나 더 돌 수 있다.
- 화면: 카드의 ✓(또는 Ctrl/⌘ + 카드)로 여러 개를 고르고 아래 띠의 **[모두 만들기]** — 기본 옵션으로 차례대로 맡긴다.

## 파이썬에만 있는 엔진 (서버가 쓰는 것)

| 엔진 | 파이썬 | Rust 판에서 |
|---|---|---|
| 종합 · 움짤 그림(HTML → 헤드리스 크로미움) | `emergency/combo_render.py` · `rain_gif.py` | **필요 없음** — `reports::quick` 이 직접 그린다(나눔고딕 글꼴만) |
| rhwp 실행 파일 · `rhwp_pictures.mjs` · `rhwp_table.mjs`(node + wasm) | `emergency/rhwp_report.py`, `server/*.mjs` | **필요 없음** — `hwp`(rhwp 상자). node 없음 |
| 스방(내부망 265개소) 다리 | `bangjae_bridge.py` | 서버(도커)에서는 원래 못 닿는다(`DAW_SRC=kma`) — 옮기지 않는다. PC 판은 `app/bangjae.rs` |
| 카톡 글 · 그림 | `weather_report_generator.py` | 있음(`reports::kakao`) |
| 텔레그램 봇 | `telegram_bot.py` | 있음(`telegram.rs` · `botcmd.rs`) — 사진 · 문서 · 묶음은 multipart 를 손으로 짠다(새 상자 없음) |
| 감시 서비스 | `watch_service.py` | 있음(`watch.rs` — rusqlite, 같은 `watch_state.sqlite3` 꼴 · 카드 그림은 `alert_img::Pen`) |
| 위키 저장 · 관리자 · AI | `wiki_store.py` · `wiki_admin.py` · `wiki_ai.py` | 모두 있음(zip · scrypt 는 손으로, AI 는 Anthropic Messages API 를 reqwest 로 — 새 상자 없음) |
| 태풍 · 기후 | `typhoon.py` · `climate.py` | 있음(`reports::typhoon` · `reports::climate`) |
| pyhwpx | `emergency/hwp*.py`, `kma_data_processor` 의 한글 부분 | **버림** |

## 순서와 크기 (어림)

처음 어림(2026-12-07) → 한 차례로 모두 했다. `server/src` 약 1만 줄(cargo fmt 기본 폭 · 시험 포함).

1. ~~뼈대 — 설정 · 토큰 · 가리기 · `/health` · 화면 파일 · `/api/settings` · `/api/requests` · `/files` · `/api/jobs`~~
2. ~~지키미(`fetch.rs`) + 작업 줄(캐시 · 합치기 · 일꾼 수 · 진행)~~
3. ~~보고서 작업 23개 연결 · `wait1700` · `sample=`~~
4. ~~`/api/kma` 중계 · `/api/river` · `/api/phrases/meeting` · 로고~~
5. ~~감시(화면 경로 + 서비스)~~ · ~~텔레그램 봇~~ · ~~위키 받기/올리기 · 글 · 관리자 · AI~~
6. ~~`Dockerfile`~~

### 남은 것
| 무엇 | 왜 | 크기 |
|---|---|---|
| 한파 · 대설 · 기상전망 현재기온 `temp_src=bangjae` | 스방은 도커에서 안 닿는다 — 기상청 AWS 로 하고 로그에 적는다(파이썬 서버판도 결국 같았다) | — |
| 위키 고치기 요청 텔레그램 알림 | 파이썬 판도 `telegram_notify.py` 원본이 없어 꺼져 있었다 — 로그만 | — |
| 종합 2장 · 단위 모양을 파이썬 그림과 눈으로 견주기 | 코드 · 시험(나누기 `split_pages`, 여섯 가지 끝까지 그리기 `combo_units_pages`)은 있다. 녹화가 비 없는 날이라 2장이 실제로 나뉘는 그림은 비 오는 날 NAS 에서 본다 | — |
| NAS 실제 확인 | 기상청 · 지도 서버 · 텔레그램 · `/wiki_src` 는 언레이드에서만 — [[#배포 메모 (Dockerfile)]] | — |

2026-12-09 에 닫은 것: `basis`(풍수해보고 · 상황판단회의 · 한파 · 대설 · 기상전망) · `alert_compact` · 로고 WEBP · 종합 단위/2장(이미 있던 것 — 표를 바로잡음) ·
[[#시간 예산 · 단계]]. 스방 수집기(bangjae)는 옮기지 않는다(2026-12-04 사용자 결정).

## 시간 예산 · 단계

멈춘 보고서가 98% 에 박혀 있지 않게(사용자 말: 호우 대처상황보고 사흘 기간이 8분) — 무엇이 오래 걸리는지 보이고, 예산을 넘기면 끊는다.

- **단계**: 보고서 코드가 `jaenan_core::steps::step("특보 이력")` 으로 알린다(스레드에 건 함수 — 서버 `jobs::run`, PC 앱 `api.rs` `StepLog`).
  지금 넣은 곳: 풍수해보고 · 상황판단회의(특보 이력 · 풍속 · 분포도 · 시군 강우 · 강수 표 · 그림 · 통보문 · 산사태/조위 · 하천 · 한글 채우기),
  `core::full`(기온 · 통보문 · 강수량 · 단기/중기 · 파고 · 특보), 서버 기상/일일(다우지점 · 날씨누리 지도 · 한글 채우기). 나머지 보고서는 '만들기' 한 단계.
- **보기**: `GET /api/progress` 작업마다 `step {name, sec}`(지금 단계) · `steps [{name, sec, done}]` · `cancelled`. 결과 JSON 에 `steps`.
  로그 — 도는 동안 30초마다 `[서버] nature 도는 중 95초 · 단계 특보 이력 12.3초 · 강수 표 40.1초(도는 중) · 받은 자료 812건(실패 3) · 마지막 자료 매분 강수(2초 전)`,
  10초 넘긴 단계는 끝날 때 한 줄, 끝 줄 `… 끝 412.3초 · 파일 1 · 단계 …`. 자료 이름만 — 키 · 주소는 싣지 않는다.
  PC 앱은 진행 칸 글이 단계 이름, 끝나면 `[단계] …` 로그 줄.
- **시간 예산**: `GN_REPORT_TIMEOUT`(분, `900s` 처럼 초도 — 기본 **15분**, 차례 기다림은 빼고 만들기부터). 넘으면 작업에 '멈춤' 표시 →
  받기(`JobFetch`)가 더 부르지 않고 바로 실패해 일꾼이 곧 끝나고(막는 스레드라 바로 끊지는 못한다 — 끝나면 작업 폴더를 치운다),
  진행 목록에서 빠지며 `시간 초과 — 15분이 넘어 멈췄습니다('강수 표' 단계) …` 로 실패(오류 로그에 단계별 시간). 바깥 한도는 예산 + 30분(기다림).

## 저장소 나누기

2026-12-08 에 Rust 만 담은 이 저장소(`jaenan_rs`)로 들어냈다. 옛 저장소(재난상황보고서)는 파이썬 판으로 남고 더 고치지 않는다.
`server` 는 옛 저장소에만 뜻이 있는 것에 기대지 않는다 — `core` · `reports` · `hwp` 는 같은 작업공간 안 경로 의존, 파일 자리는 모두 환경변수(`JAENAN_ROOT` · `GN_STATIC` · `OUTPUT_DIR` · `/config`).

| 옛 저장소(feat/rust-server) | 이 저장소 |
|---|---|
| `rust/Cargo.toml` · `rust/Cargo.lock` | `Cargo.toml` · `Cargo.lock`(뿌리가 작업공간) |
| `rust/{core,reports,hwp,server,app}` | `core/` · `reports/` · `hwp/` · `server/` · `app/`(상자 이름은 그대로) |
| `rust/golden/` | `golden/` |
| `tests/fixtures/`(녹화) | `fixtures/` |
| `server/static`(감시 화면) | `server/static`(서버 상자 폴더 안) |
| `webui/static` | `webui/static` |
| `template/`(서버 서식 · 아이콘 · 로고 · 지점표 · 격자 · 시군 경계 · 태풍 브리핑 틀 · `samples/` 저장본 · `save_config.json`) | `template/` — `로컬/`(pyhwpx 서식) · `plant/` · `basemap_*.png` · `클립보드 Text.txt` 는 파이썬만 써서 뺐다 |
| `samples/`(PC 앱 실제 사례 녹화) | `samples/` |
| `Dockerfile.rust` | `Dockerfile` |
| `deploy/installer/{icon.ico,splash.png,art.html}` | 같은 자리(`build_art.py` 는 파이썬이라 뺐다 — 그림은 다 만든 것) |
| `build.py --rust` · `.github/workflows/release-rust.yml` | `deploy/windows/pack.ps1` · `.github/workflows/windows.yml` — [[WINDOWS]] |

옮기지 않은 것(옛 저장소에 남는다): 파이썬 코드 전부 · `requirements*.txt` · `app.spec` · `build.py` · `tools/`(골든 · 스키마를 뽑던 파이썬 도구 — 뽑아 둔 결과
`golden/` · `app/src/schema.json` · `core/src/holidays.json` 은 이제 손으로 고치는 원본이다) · `deploy/hermes`(Hermes 쪽 플러그인) · `deploy/python-rollback` ·
`deploy/docker/fonts.conf`(파이썬 이미지의 크로미움용 — Rust 이미지는 안 쓴다) · `webui/panels/*.py` · 파이썬 판 문서(`서버` · `구조` · `개발 기록` · `NAS 감시` · `위키 배포` · `Hermes 연동` · `hwp-automation/` …).

## 배포 메모 (Dockerfile)

`Dockerfile`(저장소 뿌리, 빌드 문맥 = 뿌리) — 두 단계: `rust:1-trixie` 에서 `cargo build --release --locked -p gn-report-server`, 실행은 `debian:trixie-slim` + `ca-certificates` · `tzdata` · `fonts-nanum` 만.
언레이드에 올리기 · 나란히 돌리기 · 갈아 끼우기 · 되돌리기는 [[DEPLOY]].

- **없는 것**: python · node · rhwp 실행 파일 · `@rhwp/core`(wasm) · 크로미움. 한글 파일은 `hwp`(rhwp 상자), 종합 · 움짤은 `reports::quick` 이 직접 그린다 — 헤드리스 크로미움이 필요 없다.
- **글꼴**: 나눔고딕(`/usr/share/fonts/truetype/nanum`) — 그림 글자(ab_glyph). 이모지 글꼴은 안 쓴다(크로미움이 없으니).
- **시간 예산**: `GN_REPORT_TIMEOUT`(기본 15분) — [[#시간 예산 · 단계]].
- **파일 자리**(환경변수, 이미지에 기본값): `JAENAN_ROOT=/app`(그 아래 `template/`, `samples` 는 `sample=` 재현용) · `GN_STATIC=/app/server/static` · `GN_WEBUI=/app/webui/static` · `OUTPUT_DIR=/output` · `CONFIG_DIR=/config`.
- **키**: `-v <api_keys.txt>:/app/api_keys.txt:ro` — `keys.rs` 가 `<뿌리>/api_keys.txt` 를 읽는다. 지도 서버는 그 파일의 `GN_URL`(운영 `http://172.17.0.1:8002`) · `GN_API_KEY`. 감시는 `GN_MONITOR_URL`(deploy.sh 가 `http://host.docker.internal:8002` 로 넘긴다).
- **같은 config 파일**: `server_token.txt` · `emergency_prefs.json` · `launcher_prefs.json` · `bot_prefs.json` · `bot_seen.json` · `telegram_bot_token.txt` · `telegram_receiver.json` · `telegram_relay.sqlite3` · `settings_meta.json` · `requests.json` · `logo.json` · `logos/` · `watch_service.json` · `watch_state.sqlite3` · `watch_media/` · `wiki/` · `wiki_requests/` · `wiki_admins.json` · `wiki_admin_secret` · `wiki_upload_token.txt` — 꼴이 같아 파이썬 판 ↔ Rust 판을 오가도 산다.
- **NAS 에서만 볼 수 있는 것**: 실제 기상청 · 지도 서버 `/api/kma/pass` 로 보고서 23가지가 만들어지는지, 텔레그램 봇 · relay, 감시 알림, 위키 자동 올리기(`/wiki_src`). 한글 파일 모양은 PC(한글)에서 열어 본다.
- 확인 못 한 것: 개발 PC(claude-dev)에 docker 가 없어 `Dockerfile` 빌드는 돌려 보지 못했다(Rust 빌드 · 시험은 됨).
