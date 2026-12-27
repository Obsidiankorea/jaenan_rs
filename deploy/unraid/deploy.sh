#!/bin/bash
# 언레이드에서 보고서 서버 Rust 판(gn-report-server) 올리기·갱신 — 받기(GitHub) → 이미지 빌드 → 보고서가 끝나길 기다려 갈아끼우기
# → /health 확인 → 안 뜨면 앞 이미지로 스스로 되돌린다.
#
#   bash /mnt/user/appdata/jaenan-weather-rs/repo/deploy/unraid/deploy.sh
#   bash …/deploy.sh --to <해시>     앞 판으로 되돌리기 — 남아 있는 이미지를 받기 · 빌드 없이 바로 켠다(해시 없이 --to 만 치면 남은 것을 보인다).
#                                    안 뜨면 지금 판으로 돌아오고, 1분 갱신은 다음 push 때까지 덮지 않는다(docs/DEPLOY.md '되돌리기')
#
# 두 모양(docs/DEPLOY.md):
#   나란히(기본)  : 컨테이너 jaenan-weather-rs 가 :8766 — 파이썬 판(jaenan-weather :8765)은 그대로 둔다.
#                   설정 · 출력은 제 폴더($D/config · $D/output). 키는 파이썬 판 api_keys.txt 를 **읽기 전용**으로 붙인다.
#                   처음 한 번 파이썬 판 config 에서 서버 토큰 · 그림 설정 · 로고만 베낀다 —
#                   텔레그램 봇 토큰 · 감시 설정은 베끼지 않는다(같은 봇을 둘이 받으면 서로 메시지를 빼앗고, 감시 알림이 두 번 간다).
#   갈아탄 뒤     : 표지 $D/cutover.on 이 있으면 :8765 에 파이썬 판 config · output 을 그대로 붙여 띄운다(꼴이 같다 — docs/서버 Rust 이관.md).
#                   파이썬 판 컨테이너는 멈추고 지우지 않는다(되돌릴 자리). 켜고 끄기는 docs/DEPLOY.md '갈아타기'.
#
# 폴더(/mnt/user/appdata/jaenan-weather-rs):
#   repo/    저장소 받은 것(여기서 고치지 않는다 — ff-only)
#   config/  나란히 모양의 설정(server_token.txt …)   output/ 만든 보고서(하루 지나면 서버가 지운다)
# ⚠️ 키 · 토큰은 이미지에 굽지 않는다 — 실행할 때 붙인다(.dockerignore). 이 스크립트는 키를 읽거나 찍지 않는다.
# ⚠️ 저장소가 비공개라 받을 때 claude-dev 의 GitHub 열쇠를 **읽기만** 빌린다(gngsmap_rs 와 같은 법 — 저장하지 않는다).
set -euo pipefail
# ── 저장소 주소 — 이 한 곳만 고친다(처음 받을 때만 쓰고, 그 뒤는 받아 둔 폴더의 origin) ──
REPO=${REPO:-https://github.com/Obsidiankorea/jaenan_rs.git}
D=${DEPLOY_D:-/mnt/user/appdata/jaenan-weather-rs}  # DEPLOY_D 는 시험(test.sh)만 바꾼다
PY=${PY:-/mnt/user/appdata/jaenan-weather}          # 파이썬 판 폴더(키 · 갈아탄 뒤 설정)
PYNAME=jaenan-weather                              # 파이썬 판 컨테이너
NAME=jaenan-weather-rs
CRED=${CRED:-/mnt/user/appdata/claude-dev/home/.git-credentials}
# 위키 원본(Hermes knowledge 볼트) — 있으면 읽기 전용으로(파이썬 판 deploy.sh 와 같은 폴더)
WIKI_SRC=${WIKI_SRC:-/mnt/user/appdata/hermes-agent/knowledge/재난}
# 열쇠는 **읽기만** — store 도우미를 그대로 쓰면 인증 뒤 파일을 다시 써서 주인이 root 가 되고 claude-dev(dev)가 못 읽는다
HELPER="!f() { test \"\$1\" = get && git credential-store --file='$CRED' get; }; f"
G=(git -c safe.directory='*' -c credential.helper= -c "credential.helper=$HELPER")

die() { echo "[deploy] ✗ $*" >&2; exit 1; }
left() { docker images "$NAME" --format '{{.Tag}}  {{.CreatedAt}}' | grep -v '^latest ' || true; }   # 남아 있는 이미지(새것부터)

TO=
case "${1:-}" in
  "") ;;
  --to)
    TO=${2:-}; TO=${TO#"$NAME:"}
    [ -n "$TO" ] || { echo "[deploy] 켤 수 있는 판(새것부터) — bash $0 --to <해시>"; left; exit 2; }
    [ "$TO" != latest ] || die "latest 가 아니라 해시로 고른다(latest 는 다음 빌드가 옮겨 간다) — 최신 판으로 가려면 인자 없이"
    docker image inspect "$NAME:$TO" >/dev/null 2>&1 || { left >&2; die "이미지 $NAME:$TO 가 없다 — 위에 남은 것 가운데서 고른다"; } ;;
  *) die "모르는 인자: $1 (없음 = 최신 판 올리기, --to <해시> = 앞 판으로)" ;;
esac

mkdir -p "$D"
# 손으로 되돌리는 동안 1분 갱신이 끼어들지 않게 같은 자물쇠를 잡는다(그냥 배포는 updater.sh 가 이미 잡고 부른다)
if [ -n "$TO" ]; then
  exec 8>"$D/updater.lock"
  flock -w 30 8 || die "지금 자동 갱신이 새 판을 올리는 중이다 — tail -f $D/updater.log 로 끝난 것을 보고 다시 친다"
fi
# ⚠️ 받은 뒤에는 **새로 받은 이 스크립트로 다시** 시작한다 — bash 는 스크립트를 읽어 가며 돌아서, 도는 중에 바뀌면 나머지가 옛 내용으로 돈다
if [ -z "$TO" ] && [ -z "${DEPLOY_PULLED:-}" ]; then
  if [ -d "$D/repo/.git" ]; then "${G[@]}" -C "$D/repo" fetch -q origin main; "${G[@]}" -C "$D/repo" merge -q --ff-only origin/main
  else "${G[@]}" clone -q "$REPO" "$D/repo"
  fi
  # 옛 저장소(재난상황보고서 — 파이썬 판, 코드가 rust/ 아래)를 받은 폴더면 멈춘다
  if [ -d "$D/repo/rust" ] || [ ! -f "$D/repo/server/src/main.rs" ] || [ ! -f "$D/repo/Dockerfile" ]; then
    die "$D/repo 가 이 저장소(jaenan_rs)가 아니다 — docs/DEPLOY.md 대로 다시 받는다"
  fi
  export DEPLOY_PULLED=1
  exec bash "$D/repo/deploy/unraid/deploy.sh" "$@"
fi
V=${TO:-$(git -c safe.directory='*' -C "$D/repo" rev-parse --short HEAD)}

if [ -e "$D/cutover.on" ]; then
  MODE=갈아탄뒤; PORT=${PORT:-8765}; CONF=$PY/config; OUT=$PY/output
else
  MODE=나란히; PORT=${PORT:-8766}; CONF=$D/config; OUT=$D/output
fi
KEYS=${KEYS:-$PY/config/api_keys.txt}
echo "[deploy] 판 $V · $MODE(:$PORT)"
[ -f "$KEYS" ] || die "$KEYS 가 없다(기상청 키) — KEYS=<경로> 로 알려 준다"
mkdir -p "$CONF" "$OUT"

if [ "$MODE" = 나란히 ]; then
  # 처음 한 번만 — 파이썬 판에서 서버 토큰(PC 가 그대로 붙게) · 그림 설정 · 로고. 있으면 건드리지 않는다
  for f in server_token.txt emergency_prefs.json launcher_prefs.json logo.json logos; do
    [ -e "$CONF/$f" ] || [ ! -e "$PY/config/$f" ] || cp -a "$PY/config/$f" "$CONF/$f"
  done
fi
if [ ! -s "$CONF/server_token.txt" ]; then
  (umask 077; head -c 48 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 32 > "$CONF/server_token.txt")
  echo "[deploy] API 토큰을 새로 만들었다: $CONF/server_token.txt"
fi
[ -f "$CONF/emergency_prefs.json" ] || echo '{}' > "$CONF/emergency_prefs.json"

[ -n "$TO" ] || docker build -q -t "$NAME:$V" -t "$NAME:latest" --build-arg APP_VERSION="$V" "$D/repo" >/dev/null ||
  { echo "$V" > "$D/build.failed"; die "이미지 만들기 실패($V) — 돌던 판은 그대로다"; }

# 안 뜨면 되돌릴 앞 판 — 지금 **돌고 있는** 것, 아니면(켜지다 만 것 · 꺼 둔 것) 마지막으로 잘 뜬 판($D/deploy.good). 이제 켤 판은 뺀다
prev() {
  local c
  for c in "$(docker container inspect --format '{{.State.Status}} {{.Config.Image}}' "$NAME" 2>/dev/null | sed -n 's/^running //p')" \
           "$NAME:$(cat "$D/deploy.good" 2>/dev/null)"; do
    [ "$c" != "$NAME:$V" ] && docker image inspect "$c" >/dev/null 2>&1 && { echo "$c"; return 0; }
  done
  return 0
}
good() { echo "${1#*:}" > "$D/deploy.good"; }

busy() { curl -fsS --max-time 5 "http://127.0.0.1:$1/health" 2>/dev/null | grep -o '"busy": *[0-9]*' | grep -o '[0-9]*$' || echo 0; }
# 만들거나 차례를 기다리는 보고서가 있으면 끝날 때까지(최대 20분) — 갈아 끼우면 만들던 보고서가 끊긴다.
# 손으로 되돌릴 때(--to)는 1분만 — 새 판이 보고서를 만들다 매달려 되돌리는 것일 수 있다
wait_idle() {
  local n i max=240
  [ -z "$TO" ] || max=12
  for i in $(seq 1 "$max"); do
    n=$(busy "$1")
    [ "${n:-0}" -gt 0 ] || return 0
    [ "$i" = 1 ] && echo "[deploy] :$1 에서 보고서 $n개를 만드는 중 — 끝나면 갈아 끼운다(길어도 $((max * 5 / 60))분)"
    sleep 5
  done
  echo "[deploy] ⚠ $((max * 5 / 60))분을 기다려도 바쁘다 — 그래도 갈아 끼운다"
}
wait_idle "$PORT"
PREV=$(prev)
[ -z "$PREV" ] || [ -s "$D/deploy.good" ] || good "$PREV"   # 처음 한 번 — 앞 판의 이름을 남겨 둔다(새 판 · 앞 판이 다 안 켜져도 찾아가게)
if [ "$MODE" = 갈아탄뒤 ] && [ "$(docker inspect --format '{{.State.Running}}' "$PYNAME" 2>/dev/null)" = true ]; then
  # 파이썬 판이 :8765 를 잡고 있으면 멈춘다(지우지 않는다 — 되돌릴 자리). 언레이드가 다시 켜지 않게 restart 도 끈다
  echo "[deploy] 파이썬 판($PYNAME)을 멈춘다 — 되돌리기는 docs/DEPLOY.md"
  docker update --restart no "$PYNAME" >/dev/null
  docker stop "$PYNAME" >/dev/null
fi

WIKI_V=()
[ -d "$WIKI_SRC" ] && WIKI_V=(-v "$WIKI_SRC:/wiki_src:ro")
run() {
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  docker run -d --name "$NAME" --restart always --memory "${MEMORY:-6g}" -p "$PORT:8765" \
    -e TZ=Asia/Seoul -e GN_REPORT_TIMEOUT="${GN_REPORT_TIMEOUT:-20}" \
    --add-host host.docker.internal:host-gateway \
    -e GN_MONITOR_URL="${GN_MONITOR_URL:-http://host.docker.internal:8002}" \
    -v "$CONF:/config" -v "$OUT:/output" \
    -v "$KEYS:/app/api_keys.txt:ro" \
    ${WIKI_V[@]+"${WIKI_V[@]}"} \
    -l net.unraid.docker.webui="http://[IP]:[PORT:8765]/watch" \
    "$1" >/dev/null
}
healthy() {
  local i
  for i in $(seq 1 30); do
    if curl -fsS --max-time 3 "http://127.0.0.1:$PORT/health" 2>/dev/null | grep -q '"engine": *"rust"'; then return 0; fi
    sleep 1
  done
  return 1
}

# 앞 판 켜기 — 포트가 덜 풀렸거나 도커가 잠깐 오류면 조금 뒤 두 번 더
back() {
  local i
  for i in 1 2 3; do
    run "$1" && healthy && return 0
    [ "$i" = 3 ] || sleep 5
  done
  return 1
}

# 손으로 되돌린 판을 1분 갱신이 다시 덮지 않게 — 지금 올라와 있는 최신 판은 '해 본 판'으로 적는다(다음 push 부터 다시 올린다)
if [ -n "$TO" ]; then
  git -c safe.directory='*' -C "$D/repo" rev-parse --short origin/main > "$D/updater.tried" ||
    echo "[deploy] ⚠ $D/repo 의 origin/main 을 못 읽었다 — 1분 갱신이 다시 덮을 수 있다(막기: updater.sh --uninstall)" >&2
fi
# ⚠️ run 은 if 안에서 — 켜기(docker run)가 실패해도 set -e 로 끝나지 않고 아래 되돌리기로 간다
if ! run "$NAME:$V"; then
  echo "[deploy] ⚠ 켜기 실패($NAME:$V) — 까닭은 바로 위 docker 글" >&2
elif healthy; then
  good "$NAME:$V"
  echo "[deploy] 떴다 — http://$(hostname):$PORT/health"
  if [ -n "$TO" ]; then
    echo "[deploy] $V 로 바꿨다${PREV:+(전에는 ${PREV#*:})} — 다음 push 때까지 이 판이다. 그 뒤에도 묶어 두려면: bash $D/repo/deploy/unraid/updater.sh --uninstall"
    exit 0
  fi
  # 옛 판 이미지 정리 — 지금 판 · latest · 바로 앞 판에 더해 새것부터 셋을 남긴다(잇달아 올린 판이 다 이상해도 --to 로 갈 자리)
  docker images "$NAME" --format '{{.Tag}}' | grep -vx -e "$V" -e latest -e "${PREV#*:}" | tail -n +4 | xargs -r -I{} docker rmi -f "$NAME:{}" >/dev/null 2>&1 || true
  exit 0
else
  echo "[deploy] ⚠ /health 가 30초 안에 답하지 않았다 — 로그:" >&2
  docker logs --tail 30 "$NAME" >&2 || true
fi
# 같은 판을 다시 올리다 켜기만 실패한 것이면(되돌릴 앞 판이 없다) 잘 떴던 그 판을 다시 켜 본다
[ -n "$PREV" ] || [ "$(cat "$D/deploy.good" 2>/dev/null)" != "$V" ] || PREV=$NAME:$V
if [ -n "$PREV" ]; then
  echo "[deploy] 되돌린다 → $PREV" >&2
  if back "$PREV"; then good "$PREV"; echo "[deploy] 앞 판으로 되돌렸다($PREV)" >&2
  else echo "[deploy] ✗ 앞 판도 뜨지 않는다 — 지금 서버가 없다. docker logs $NAME · bash $D/repo/deploy/unraid/deploy.sh --to" >&2; fi
elif [ "$MODE" = 갈아탄뒤 ] && docker container inspect "$PYNAME" >/dev/null 2>&1; then
  echo "[deploy] 되돌릴 Rust 판이 없다 — 파이썬 판을 다시 켠다" >&2
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  docker update --restart always "$PYNAME" >/dev/null 2>&1 && docker start "$PYNAME" >/dev/null 2>&1 || true
else
  echo "[deploy] ✗ 되돌릴 판이 없다 — 남은 이미지: bash $D/repo/deploy/unraid/deploy.sh --to" >&2
fi
exit 1
