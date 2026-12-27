#!/bin/bash
# deploy.sh · updater.sh 시험 — PATH 앞에 둔 가짜 docker · curl · sleep 과 임시 폴더 · 임시 git 저장소로만 돈다.
# 진짜 컨테이너 · 이미지 · 바깥은 건드리지 않는다. `cargo test`(server/tests/deploy.rs)가 부르고, 손으로는 bash deploy/unraid/test.sh
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
NAME=jaenan-weather-rs
export FAKE=$T/fake
mkdir -p "$T/bin" "$FAKE/c" "$T/py/config"
: > "$FAKE/images"; : > "$FAKE/calls"; : > "$FAKE/norun"; : > "$FAKE/sick"

# ── 가짜들. 상태: images(꼬리표, 새것부터) · c/<컨테이너>('상태 이미지') · norun(켜기 실패할 꼬리표) · sick(떠도 답 없는 꼬리표)
cat > "$T/bin/docker" <<'D'
#!/bin/bash
S=$FAKE; say() { echo "$*" >> "$S/calls"; }
last=${!#}; tag=${last##*:}
case "$1" in
  container|inspect)
    [ "$1" = container ] && shift
    f=; [ "${2:-}" = --format ] && f=$3
    [ -f "$S/c/$last" ] || { echo "Error: No such container: $last" >&2; exit 1; }
    read -r st im < "$S/c/$last"; run=false; [ "$st" = running ] && run=true
    f=${f//'{{.State.Status}}'/$st}; f=${f//'{{.State.Running}}'/$run}; echo "${f//'{{.Config.Image}}'/$im}" ;;
  image) grep -qx -- "$tag" "$S/images" ;;
  images) while read -r t; do f=${4//'{{.Tag}}'/$t}; echo "${f//'{{.CreatedAt}}'/2026-12-27}"; done < "$S/images" ;;
  build)
    say "build"; [ ! -e "$S/nobuild" ] || { echo "빌드 실패" >&2; exit 1; }
    while [ $# -gt 0 ]; do if [ "$1" = -t ]; then t=${2##*:}; { echo "$t"; grep -vx -- "$t" "$S/images"; } > "$S/i"; mv "$S/i" "$S/images"; shift; fi; shift; done ;;
  rmi) say "rmi $tag"; grep -vx -- "$tag" "$S/images" > "$S/i"; mv "$S/i" "$S/images" ;;
  rm) say "rm $last"; rm -f "$S/c/$last" ;;
  run)
    while [ "$1" != --name ]; do shift; done
    if grep -qx -- "$tag" "$S/norun" || [ -e "$S/once" ]; then rm -f "$S/once"
      say "run $tag 실패"; echo "created $last" > "$S/c/$2"; echo "docker: Error response from daemon: port is already allocated" >&2; exit 125
    fi
    say "run $tag"; echo "running $last" > "$S/c/$2" ;;
  start|stop)
    say "$1 $last"; [ -f "$S/c/$last" ] || { echo "No such container" >&2; exit 1; }
    read -r st im < "$S/c/$last"; [ "$1" = start ] && st=running || st=exited; echo "$st $im" > "$S/c/$last" ;;
  update) [ -f "$S/c/$last" ] ;;
  logs) say "logs"; echo "(가짜 로그)" ;;
  *) echo "가짜 docker 가 모르는 것: $*" >&2; exit 99 ;;
esac
D
cat > "$T/bin/curl" <<'D'
#!/bin/bash
read -r st im < "$FAKE/c/jaenan-weather-rs" 2>/dev/null || exit 7
[ "$st" = running ] && ! grep -qx -- "${im##*:}" "$FAKE/sick" || exit 7
echo '{"ok": true, "engine": "rust", "busy": '"$(cat "$FAKE/busy" 2>/dev/null || echo 0)"'}'
D
printf '#!/bin/bash\necho "$1" >> "$FAKE/slept"\n' > "$T/bin/sleep"
chmod +x "$T/bin/"*
export PATH="$T/bin:$PATH"
[ "$(command -v docker)" = "$T/bin/docker" ] || { echo "가짜 docker 가 앞에 있지 않다 — 그만둔다"; exit 1; }

# ── 임시 저장소(origin) + 운영 폴더 꼴
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t GIT_CONFIG_GLOBAL=/dev/null
O=$T/origin; git init -q -b main "$O"; mkdir -p "$O/deploy/unraid" "$O/server/src" "$O/docs"
cp "$H/deploy.sh" "$H/updater.sh" "$O/deploy/unraid/"; touch "$O/Dockerfile"
push() { echo "$RANDOM$RANDOM" >> "$O/$1"; git -C "$O" add -A; git -C "$O" commit -q -m "$1"; git -C "$O" rev-parse --short HEAD; }
CODE=server/src/main.rs
export DEPLOY_D=$T/d REPO=$O PY=$T/py CRED=$T/none WIKI_SRC=$T/none D=$T/d
mkdir -p "$DEPLOY_D"; touch "$DEPLOY_D/cutover.on"; echo x > "$PY/config/api_keys.txt"
deploy() { bash "$DEPLOY_D/repo/deploy/unraid/deploy.sh" "$@" > "$T/out" 2>&1; }
tick() { bash "$DEPLOY_D/repo/deploy/unraid/updater.sh" > "$T/out" 2>&1; }   # 1분 갱신 한 바퀴

n=0; bad=0
is() { n=$((n+1)); [ "$2" = "$3" ] && return; bad=$((bad+1)); echo "✗ $1"; echo "   바람: $3"; echo "   나온: $2"; sed 's/^/   | /' "$T/out"; }
has() { n=$((n+1)); grep -qF -- "$2" "$T/out" "$DEPLOY_D/updater.log" 2>/dev/null && return; bad=$((bad+1)); echo "✗ $1 — 글이 없다: $2"; sed 's/^/   | /' "$T/out"; }
now() { cat "$FAKE/c/$NAME" 2>/dev/null; }
calls() { sed "s/ $NAME\$//" "$FAKE/calls" | paste -sd, -; : > "$FAKE/calls"; }   # 부른 차례(바꾸는 것만), 읽고 비운다

# 1. 정상 — 처음 올리기, 그다음 갱신
A=$(push $CODE); bash "$H/deploy.sh" > "$T/out" 2>&1; is "처음 올리기 끝값" $? 0
is "처음 올리기 차례" "$(calls)" "build,rm,run $A"
B=$(push $CODE); tick; is "갱신 끝값" $? 0
is "갱신 차례" "$(calls)" "build,rm,run $B"; is "떠 있는 판" "$(now)" "running $NAME:$B"
is "잘 뜬 판을 적어 둔다" "$(cat "$DEPLOY_D/deploy.good")" "$B"
tick; is "바뀐 것이 없으면 아무것도 안 한다" "$(calls)" ""

# 2. 켜기 실패 — docker run 이 실패해도 앞 판으로
C=$(push $CODE); echo "$C" > "$FAKE/norun"; tick; is "켜기 실패 끝값" $? 1
is "켜기 실패 차례" "$(calls)" "build,rm,run $C 실패,rm,run $B"; is "앞 판이 떠 있다" "$(now)" "running $NAME:$B"
has "켜기 실패를 적는다" "켜기 실패($NAME:$C)"; has "되돌렸다고 적는다" "앞 판으로 되돌렸다($NAME:$B)"
tick; is "되돌린 판을 1분 뒤 다시 덮지 않는다" "$(calls)" ""

# 3. 떴는데 건강하지 않음
E=$(push $CODE); echo "$E" > "$FAKE/sick"; tick; is "답 없음 끝값" $? 1
is "답 없음 차례" "$(calls)" "build,rm,run $E,logs,rm,run $B"; is "앞 판이 떠 있다(답 없음)" "$(now)" "running $NAME:$B"
push docs/a.md > /dev/null; tick; is "글만 올려도 그 판을 다시 올리지 않는다" "$(calls)" ""

# 4. 앞 판도 못 켠 뒤(컨테이너는 켜지다 만 채) 손으로 다시 — 되돌릴 판은 마지막으로 잘 뜬 판이다
F=$(push $CODE); printf '%s\n' "$F" "$B" > "$FAKE/norun"; tick; has "서버가 없다고 적는다" "지금 서버가 없다"
is "앞 판을 세 번 해 본다" "$(calls)" "build,rm,run $F 실패,rm,run $B 실패,rm,run $B 실패,rm,run $B 실패"
is "켜지다 만 컨테이너" "$(now)" "created $NAME:$B"
echo "created $NAME:$F" > "$FAKE/c/$NAME"; : > "$FAKE/norun"; G_=$(push $CODE); echo "$G_" > "$FAKE/sick"; deploy
is "켜지다 만 판이 아니라 잘 뜬 판으로" "$(calls)" "build,rm,run $G_,logs,rm,run $B"; is "되돌린 뒤" "$(now)" "running $NAME:$B"

# 5. 손으로 되돌리기(--to) — 받기 · 빌드 없이, 1분 갱신이 덮지 않게
: > "$FAKE/sick"; I=$(push $CODE); tick; calls > /dev/null; is "새 판" "$(now)" "running $NAME:$I"
deploy --to; is "--to 만 치면 목록" $? 2; has "목록에 앞 판" "$B  "; is "목록은 아무것도 안 바꾼다" "$(calls)" ""
deploy --to 0000000; is "없는 이미지" $? 1; is "없는 이미지는 아무것도 안 바꾼다" "$(calls)" ""; is "그대로 떠 있다" "$(now)" "running $NAME:$I"
deploy --too; is "모르는 인자" $? 1; is "모르는 인자는 아무것도 안 바꾼다" "$(calls)" ""
push docs/b.md > /dev/null; git -C "$DEPLOY_D/repo" fetch -q origin main
deploy --to "$B"; is "되돌리기 끝값" $? 0; is "되돌리기 차례" "$(calls)" "rm,run $B"; is "되돌린 판" "$(now)" "running $NAME:$B"
tick; is "1분 뒤에도 그대로" "$(calls)" ""
push docs/c.md > /dev/null; tick; is "글만 올려도 그대로" "$(calls)" ""
echo "$I" > "$FAKE/sick"; deploy --to "$I"; is "되돌릴 판이 답이 없으면" $? 1; is "지금 판으로 돌아온다" "$(calls)" "rm,run $I,logs,rm,run $B"
J=$(push $CODE); tick; is "코드가 바뀐 push 는 다시 올린다" "$(now)" "running $NAME:$J"

# 5-2. 같은 판을 다시 올리다 켜기만 한 번 실패 — 잘 떴던 그 판을 다시 켠다. --to latest 는 받지 않는다. 빌드부터 실패한 판은 글만 올려도 다시
calls > /dev/null; touch "$FAKE/once"; deploy; is "같은 판 켜기 한 번 실패" "$(calls)" "build,rm,run $J 실패,rm,run $J"; is "다시 떠 있다" "$(now)" "running $NAME:$J"
deploy --to latest; is "latest 는 안 받는다" $? 1; is "latest 는 아무것도 안 바꾼다" "$(calls)" ""
touch "$FAKE/nobuild"; push $CODE > /dev/null; tick; is "빌드 실패는 떠 있는 판을 안 건드린다" "$(calls)" "build"; is "그대로 떠 있다(빌드 실패)" "$(now)" "running $NAME:$J"
tick; is "같은 판은 다시 안 한다" "$(calls)" ""
rm "$FAKE/nobuild"; J=$(push docs/d.md); tick; is "글만 올려도 다시 만든다" "$(calls | sed 's/,rmi .*//')" "build,rm,run $J"
# 5-3. deploy.good 이 없던 나스(처음 한 번) — 새 판 · 앞 판이 다 안 켜져도 앞 판의 이름은 남는다
rm "$DEPLOY_D/deploy.good"; L=$(push $CODE); printf '%s\n' "$L" "$J" > "$FAKE/norun"; tick; is "앞 판 이름을 남긴다" "$(cat "$DEPLOY_D/deploy.good")" "$J"
: > "$FAKE/norun"; J=$(push $CODE); tick; is "다시 올라간다" "$(now)" "running $NAME:$J"; calls > /dev/null
# 5-4. 보고서를 만들다 매달린 서버 — --to 는 1분만 기다린다
Q=$J; J=$(push $CODE); tick; echo 1 > "$FAKE/busy"; : > "$FAKE/slept"; deploy --to "$Q"; is "매달려도 되돌린다" "$(now)" "running $NAME:$Q"; is "기다린 초" "$(awk '{s+=$1} END{print s+0}' "$FAKE/slept")" 60
echo 0 > "$FAKE/busy"; J=$(push $CODE); tick; calls > /dev/null

# 6. 이미지 정리 — 지금 판 · latest · 앞 판 + 셋
for _ in 1 2 3 4 5; do K=$(push $CODE); tick; done
is "남기는 이미지 수" "$(wc -l < "$FAKE/images" | tr -d ' ')" 6; is "지금 판은 남는다" "$(sed -n 1,2p "$FAKE/images" | sort | paste -sd, -)" "$(printf '%s\n' "$K" latest | sort | paste -sd, -)"

[ "$bad" = 0 ] && { echo "모두 맞음 — $n 가지"; exit 0; }
echo "$bad / $n 가지 틀림"; exit 1
