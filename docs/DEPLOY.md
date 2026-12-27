---
title: 배포 — 언레이드(Tower) 보고서 서버 Rust 판
updated: 2026-12-27
tags: [jaenan_rs, 배포, 언레이드, 갱신, 갈아타기]
aliases: [DEPLOY, 서버 배포]
---

# 배포 — 언레이드(Tower) 보고서 서버 Rust 판

보고서 서버 Rust 판(`gn-report-server`)을 언레이드에 컨테이너 **`jaenan-weather-rs`** 로 올린다. 처음에는 파이썬 판(`jaenan-weather` :8765) **옆에 나란히**
:8766 으로 띄워 견주고, 다 보면 :8765 를 Rust 판으로 갈아 끼운다. 서버가 무엇을 하는지는 [[서버 Rust 이관]].
아래 명령은 언레이드 터미널(root)에서 사람이 한다.

> [!tip] 새 판이 이상해 급히 되돌릴 때는 [[#되돌리기 — 바로 앞 판으로]] 의 두 줄

```sh
export D=/mnt/user/appdata/jaenan-weather-rs     # Rust 판 폴더(repo · config · output · 기록)
export PY=/mnt/user/appdata/jaenan-weather       # 파이썬 판 폴더(키 · 갈아탄 뒤 설정) — 건드리지 않는다
```

| | 나란히(처음) | 갈아탄 뒤(표지 `$D/cutover.on`) |
|---|---|---|
| 포트 | **8766** | **8765** |
| 파이썬 판 `jaenan-weather` | 그대로 :8765 | 멈춤(지우지 않음 · `--restart no`) |
| `/config` | `$D/config`(처음 한 번 `$PY/config` 에서 `server_token.txt` · 그림 설정 · 로고만 베낀다) | `$PY/config` 그대로(꼴이 같다) |
| `/output` | `$D/output` | `$PY/output` |
| 키 `/app/api_keys.txt` | `$PY/config/api_keys.txt` **읽기 전용**(`KEYS=<경로>` 로 바꿀 수 있다) | 같음 |
| 위키 `/wiki_src` | `/mnt/user/appdata/hermes-agent/knowledge/재난` 이 있으면 **읽기 전용** | 같음 |
| 텔레그램 봇 · 감시 | **꺼짐** — 봇 토큰 · `watch_service.json` 을 베끼지 않는다 | 파이썬 판 설정 그대로 켜짐 |

> [!warning] 나란히 돌 때 봇 토큰을 Rust 쪽 `$D/config` 에 넣지 않는다
> 같은 텔레그램 봇을 두 서버가 롱 폴링하면 서로 메시지를 빼앗는다(409). 감시(`watch_service.json`)도 켜면 알림이 두 번 간다.
> 봇 · 감시는 갈아탄 뒤에 파이썬 판 설정으로 Rust 판이 이어받는다.

`deploy.sh` 가 하는 일: 받기(ff-only) → 이미지 빌드(`jaenan-weather-rs:<해시>`, 빌드 문맥 = 저장소 뿌리) → 만들던 보고서가 끝나길(`/health` 의 `busy`, 최대 20분) 기다림 →
컨테이너 갈아 끼움(`--restart always` · `--memory 6g` (환경변수 MEMORY 로 바꿈) · 보고서 하나의 시간 예산 20분(`GN_REPORT_TIMEOUT`)) → 30초 안에 `/health` 가 `"engine":"rust"` 로 답하는지 → **켜지지 않거나 답이 없으면 앞 이미지로 스스로 되돌린다**
(되돌린 판도 답하는지 보고, 안 되면 세 번까지 켜 본다). 되돌릴 판은 그때 돌고 있던 것, 돌고 있지 않았으면 마지막으로 잘 뜬 판(`$D/deploy.good`)이다.
`updater.sh` 는 1분마다 GitHub `main` 을 보고 바뀌었으면 `deploy.sh`(글 · `.github` · 윈도 묶음만 바뀌면 건너뛴다, 같은 판은 한 번만 해 본다. 빌드부터 실패한 판은 글만 바뀐 push 로도 다시 해 본다).
이미지는 지금 판 · 바로 앞 판에 더해 셋을 남긴다. 두 스크립트의 시험은 `bash deploy/unraid/test.sh`(가짜 docker — `cargo test` 도 부른다).

## 0. 먼저(개발 PC — claude-dev)

1. GitHub 에 **비공개** 저장소 `Obsidiankorea/jaenan_rs` 를 만들고 올린다(`git remote add origin https://github.com/Obsidiankorea/jaenan_rs.git && git push -u origin main`).
   다른 이름으로 만들었으면 `deploy/unraid/deploy.sh` 맨 위 **`REPO=` 한 줄**만 고친다(저장소 주소는 이 한 곳에만 있다 — updater.sh 는 `$D/repo` 의 `origin` 을 쓴다).
2. 언레이드가 빌리는 GitHub 열쇠(`/mnt/user/appdata/claude-dev/home/.git-credentials`)가 새 저장소도 읽을 수 있는지 확인한다
   (같은 계정 · 조직이면 보통 된다. 토큰 권한이 저장소별이면 새 저장소를 더한다).

## 1. 새 저장소를 읽을 수 있나(바꾸는 것 없음)

```sh
CRED=/mnt/user/appdata/claude-dev/home/.git-credentials
HELPER="!f() { test \"\$1\" = get && git credential-store --file='$CRED' get; }; f"
git -c credential.helper= -c "credential.helper=$HELPER" ls-remote https://github.com/Obsidiankorea/jaenan_rs.git main
```

해시 한 줄이 나와야 한다. 401 · 403 · 'not found' 면 0-2 로 돌아간다.

> [!note] 열쇠는 **읽기만** 빌린다
> 위 `HELPER` 는 `get` 만 답한다 — 인증 뒤 파일을 다시 쓰지 않는다(store 도우미를 그대로 쓰면 주인이 root 로 바뀌어 claude-dev 가 못 읽는다). 열쇠를 다른 곳에 저장하지 않는다.
> 명령에 토큰을 적지 않는다.

## 2. 받기 · 처음 띄우기(나란히 :8766)

```sh
mkdir -p $D
git -c credential.helper= -c "credential.helper=$HELPER" clone -q https://github.com/Obsidiankorea/jaenan_rs.git $D/repo
ls $D/repo                          # Cargo.toml · Dockerfile · core · reports · hwp · server · app · webui · template · deploy · docs — rust/ 가 없어야 한다
bash $D/repo/deploy/unraid/deploy.sh
```

- 첫 빌드는 몇 분 걸린다(rust:1-trixie 에서 `cargo build --release`). 파이썬 판은 그대로 돈다.
- 확인:
  ```sh
  curl -s http://127.0.0.1:8766/health          # "engine":"rust" · "busy":0 · 판
  docker ps --filter name=jaenan-weather          # jaenan-weather(:8765, 파이썬) · jaenan-weather-rs(:8766)
  docker logs jaenan-weather-rs 2>&1 | head -30   # 키 값은 찍히지 않는다(가린다)
  ```
- 보고서 하나 만들어 보기(토큰은 `$D/config/server_token.txt` — 파이썬 판에서 베낀 것이라 PC 앱 토큰과 같다. 화면에 찍지 말고 변수로):
  ```sh
  T=$(cat $D/config/server_token.txt); curl -s -H "Authorization: Bearer $T" "http://127.0.0.1:8766/api/run/temp" | head -c 300; unset T
  ```
- PC 앱에서 견주기: 설정 › 연결의 서버 주소를 잠깐 `http://<Tower>:8766` 으로 바꿔 보고서를 만들어 보고 되돌린다.

## 3. 1분 갱신 걸기

```sh
bash $D/repo/deploy/unraid/updater.sh --install
cat /boot/config/plugins/dynamix/jaenan-weather-rs.cron   # * * * * * bash /mnt/user/appdata/jaenan-weather-rs/repo/deploy/unraid/updater.sh …
tail -f $D/updater.log                                   # push 뒤 1~2분 안에 '배포 시작 … → …' · '배포 끝'
```

지우기: `bash $D/repo/deploy/unraid/updater.sh --uninstall`. 같은 판을 다시 해 보려면 `bash $D/repo/deploy/unraid/deploy.sh` 를 손으로.

## 4. 갈아타기 — :8765 를 Rust 판으로(나중에)

나란히 돌려 보고서 23가지 · 텔레그램 없이 볼 수 있는 것을 다 본 뒤([[서버 Rust 이관#배포 메모 (Dockerfile)]] 'NAS 에서만 볼 수 있는 것').

```sh
# 0) 파이썬 판이 따로 자동 갱신(예약 작업)되고 있으면 먼저 끈다 — 다시 :8765 를 잡지 않게
ls /boot/config/plugins/dynamix/*.cron                 # jaenan-weather 쪽 예약이 있으면 지운다(그리고 update_cron)
# 1) 표지를 두고 배포 — 보고서가 끝나길 기다려 파이썬 판을 멈추고(지우지 않는다) Rust 판을 :8765 에 $PY/config · $PY/output 으로 띄운다
touch $D/cutover.on
bash $D/repo/deploy/unraid/deploy.sh
curl -s http://127.0.0.1:8765/health                   # "engine":"rust"
docker ps -a --filter name=jaenan-weather              # jaenan-weather-rs Up(:8765) · jaenan-weather Exited
```

- 텔레그램 봇 · 감시 · 위키 · 기능개선요청 · 로고 · 설정은 파이썬 판 `config/` 그대로 이어받는다(파일 꼴이 같다 — [[서버 Rust 이관#배포 메모 (Dockerfile)]] '같은 config 파일').
- PC 앱 · 텔레그램 · `report.gisang.day`(:8765 를 보는 것)는 그대로 둔다 — 주소가 같다.
- 안 뜨면 deploy.sh 가 앞 Rust 이미지로, 앞 Rust 판이 없으면 파이썬 판(남아 있을 때)을 다시 켠다.
- 나란히 쓰던 `$D/config` · `$D/output` 은 그대로 남는다(지워도 된다).

### 되돌리기 — 바로 앞 판으로

새 판이 떴는데 보고서가 이상할 때. 나스에 남아 있는 이미지를 켜므로 받기 · 빌드가 없고 몇 초면 된다(만들던 보고서가 있으면 1분까지만 기다리고 바꾼다).

```sh
bash /mnt/user/appdata/jaenan-weather-rs/repo/deploy/unraid/deploy.sh --to           # 남아 있는 판(새것부터) — 보기만
bash /mnt/user/appdata/jaenan-weather-rs/repo/deploy/unraid/deploy.sh --to <해시>    # 그 판으로 켠다
docker ps --filter name=jaenan-weather-rs                                            # 이미지 해시가 고른 것인지
```

- 고른 판이 뜨지 않으면 지금 판으로 스스로 돌아온다. 설정 · 출력 폴더는 그대로다.
- **1분 갱신은 덮지 않는다** — 코드가 바뀐 다음 push 때 그 새 판을 올린다(글만 바뀐 push 는 건너뛴다). 그 뒤에도 묶어 두려면 `updater.sh --uninstall`, 풀 때 `--install`.
- 다시 최신 판으로: `bash …/deploy.sh`(해시 없이).
- 목록에 없는 더 옛 판은 `main` 에서 그 커밋을 되돌려(`git revert`) 올린다 — 1분 갱신이 다시 만든다.

> [!warning] 파이썬 판으로는 돌아갈 수 없다
> 파이썬 판 컨테이너(`jaenan-weather`)와 이미지는 지웠다(2026-12-27 에 없는 것을 확인). 표지 `$D/cutover.on` 을 지우면 다음 배포가 :8765 가 아니라 나란히(:8766)로 뜨므로 **지우지 않는다**.

### 며칠 뒤 정리(갈아탄 채 문제 없으면)

```sh
docker rm jaenan-weather                    # 파이썬 판 컨테이너(멈춰 있던 것)
docker rmi $(docker images jaenan-weather -q) 2>/dev/null
```

`$PY/repo`(옛 저장소 받은 것)와 `$PY/keys` 는 옛 기록으로 남겨도 되고 지워도 된다 — `$PY/config` · `$PY/output` 은 **Rust 판이 쓰므로 지우지 않는다**.

## 문제가 생기면

| 보이는 것 | 볼 곳 |
|---|---|
| `[deploy] ✗ … 가 이 저장소(jaenan_rs)가 아니다` | `$D/repo` 에 옛 저장소를 받았다 — `mv $D/repo $D/repo.old` 뒤 2 를 다시 |
| `$PY/config/api_keys.txt 가 없다` | 키 자리가 다르면 `KEYS=/경로/api_keys.txt bash $D/repo/deploy/unraid/deploy.sh` |
| `/health 가 30초 안에 답하지 않았다` · `켜기 실패` | 앞 판으로 되돌아가 있다 — 까닭은 `$D/updater.log` 의 그 자리(새 컨테이너의 로그 30줄 · docker 글) |
| `앞 판도 뜨지 않는다 — 지금 서버가 없다` | `docker logs jaenan-weather-rs` 로 까닭을 고친 뒤 [[#되돌리기 — 바로 앞 판으로]] |
| 1분 갱신이 안 돈다 | `tail $D/updater.log` · `cat $D/updater.tried`(같은 판은 한 번만) |
| :8766 이 다른 것과 겹친다 | `PORT=8767 bash $D/repo/deploy/unraid/deploy.sh`(1분 갱신은 기본 포트를 쓴다 — 바꾸려면 deploy.sh 의 기본값을 고친다) |
