#!/bin/bash
# 보고서 서버 Rust 판 자동 배포 — 언레이드 예약 작업이 1분마다 돌린다. GitHub main 이 떠 있는 판과 다르면 deploy.sh.
#
#   설치(한 번): bash /mnt/user/appdata/jaenan-weather-rs/repo/deploy/unraid/updater.sh --install
#   지우기    : bash …/updater.sh --uninstall
#   기록      : /mnt/user/appdata/jaenan-weather-rs/updater.log
#
# 받는 곳은 $D/repo 의 origin(deploy.sh 가 REPO 로 받은 것) — 주소는 여기 따로 적지 않는다.
# 같은 판은 한 번만 해 본다(빌드가 깨진 판을 1분마다 다시 만들지 않게) — 다시 하려면 deploy.sh 를 손으로.
# 되돌린 판(스스로 · 손으로 deploy.sh --to)은 코드가 바뀐 다음 push 까지 덮지 않는다 — 되돌린 까닭이 된 판이 updater.tried 에 있다.
# 나란히(:8766) · 갈아탄 뒤(:8765, 표지 $D/cutover.on)는 deploy.sh 가 고른다 — 표지는 이 스크립트가 건드리지 않는다.
set -uo pipefail

main() {
  local D=${D:-/mnt/user/appdata/jaenan-weather-rs}
  local CRED=${CRED:-/mnt/user/appdata/claude-dev/home/.git-credentials}
  local CRON=${CRON:-/boot/config/plugins/dynamix/jaenan-weather-rs.cron}
  local R=$D/repo NAME=jaenan-weather-rs
  # 열쇠는 읽기만(deploy.sh 와 같은 까닭)
  local HELPER="!f() { test \"\$1\" = get && git credential-store --file='$CRED' get; }; f"
  local G=(git -c safe.directory='*' -c credential.helper= -c "credential.helper=$HELPER" -C "$R")

  case "${1:-}" in
    --install)
      echo "* * * * * bash $R/deploy/unraid/updater.sh >/dev/null 2>&1" > "$CRON"
      update_cron
      echo "[updater] 예약함: $(cat "$CRON")"
      return 0 ;;
    --uninstall)
      rm -f "$CRON"; update_cron; echo "[updater] 예약 지움"; return 0 ;;
  esac

  # 옛 저장소(재난상황보고서 — rust/ 아래에 코드)를 받은 폴더면 아무것도 하지 않는다
  if [ -d "$R/rust" ] || [ ! -f "$R/server/src/main.rs" ]; then
    echo "$(date '+%F %T') $R 가 이 저장소(jaenan_rs)가 아니다 — 배포하지 않는다(docs/DEPLOY.md)" >> "$D/updater.log"
    return 1
  fi

  exec 9>"$D/updater.lock"
  flock -n 9 || return 0                          # 앞 배포가 아직 돈다

  "${G[@]}" fetch -q origin main || { echo "$(date '+%F %T') GitHub 를 못 읽었다" >> "$D/updater.log"; return 1; }
  local new running tried built seen
  new=$("${G[@]}" rev-parse --short origin/main) || return 1
  running=$(docker inspect --format '{{.Config.Image}}' "$NAME" 2>/dev/null); running=${running#*:}
  tried=$(cat "$D/updater.tried" 2>/dev/null)
  built=$tried; [ "$tried" != "$(cat "$D/build.failed" 2>/dev/null)" ] || built=   # 빌드부터 실패한 판은 켜 본 적이 없다 — 글만 바뀐 push 로도 다시 해 본다
  [ "$new" != "$tried" ] && [ "$new" != "$running" ] || return 0
  # 글(docs · README · CLAUDE.md · .claude · .github)과 윈도 설치 묶음만 바뀌었으면 갈아 끼우지 않는다 —
  # 떠 있는 판과도, 이미 켜 본 판과도 견준다(되돌려 둔 동안 글만 올려도 그 이상한 판이 다시 뜨지 않게)
  for seen in "$running" "$built"; do
    if [ -n "$seen" ] && "${G[@]}" diff --quiet "$seen" origin/main -- . \
         ':(exclude)docs' ':(exclude).claude' ':(exclude).github' ':(exclude)README.md' ':(exclude)CLAUDE.md' \
         ':(exclude)deploy/windows' ':(exclude)deploy/installer' 2>/dev/null; then
      return 0
    fi
  done

  echo "$new" > "$D/updater.tried"
  echo "$(date '+%F %T') 배포 시작 $running → $new" >> "$D/updater.log"
  if bash "$R/deploy/unraid/deploy.sh" >> "$D/updater.log" 2>&1; then
    echo "$(date '+%F %T') 배포 끝 $new" >> "$D/updater.log"
  else
    echo "$(date '+%F %T') ⚠ 배포 실패 $new" >> "$D/updater.log"
    return 1
  fi
}

# 한 줄로 끝낸다 — 배포 중 git pull 이 이 파일을 바꿔도 bash 가 더 읽지 않게
main "$@"; exit
