#!/usr/bin/env bash
# PC 앱 맥(Apple Silicon) 설치 묶음 — deploy/windows/pack.ps1 의 맥 짝. 서명 · 공증 없음(애플 개발자 인증서 없이)
#
#   deploy/mac/pack.sh            빌드 → dist/rust_pack_mac → Velopack(채널 osx) → dist/릴리즈_mac
#   TEST=1 deploy/mac/pack.sh     테스트판 — 채널 osx-test(프리릴리즈 test 에 붙는다)
#
# 올리기는 하지 않는다 — GitHub Actions(windows.yml)가 윈도 릴리즈를 만든 뒤 같은 태그에 gh release upload 로 붙인다.
# 판 이름 · semver 는 윈도와 같다(마지막 커밋 시각). 설치하면 /Applications/기상재난관리.app — 쓰는 자리는
# ~/Library/Application Support/JaenanGisang(app/src/home.rs). 서명이 없어 처음 열 때 '확인되지 않은 개발자' — 우클릭 › 열기.
# 필요한 것: rustup · .NET 8 SDK + vpk(dotnet tool install -g vpk --version 1.2.161) · git · sips · iconutil(맥 기본)
set -euo pipefail
cd "$(dirname "$0")/../.."
BASE=$(pwd)
PACK="$BASE/dist/rust_pack_mac"
OUT="$BASE/dist/릴리즈_mac"

# 판 이름은 늘 KST(pack.ps1 과 같다) — 테스트판(TEST=1)은 빌드 시각
if [ "${TEST:-}" = 1 ]; then
  VER=$(TZ=Asia/Seoul date +v%Y.%m.%d.%H%M)
else
  VER=$(TZ=Asia/Seoul git log -1 --format=%cd --date=format-local:v%Y.%m.%d.%H%M)
fi
IFS=. read -r y m d hm <<<"${VER#v}"
SEMVER="$((10#$y)).$((10#$m)).$((10#$d * 10000 + 10#$hm))"

echo "[빌드] cargo build --release --locked -p jaenan-app ($VER)"
cargo build --release --locked -p jaenan-app
TARGET=${CARGO_TARGET_DIR:-$BASE/target}

rm -rf "$PACK" && mkdir -p "$PACK"
cp "$TARGET/release/JaenanGisang" "$PACK/JaenanGisang"

# 실을 파일 = 윈도와 같다(template — template/samples 빼고 · samples/index.json)
git -c core.quotepath=off ls-files -z template samples | while IFS= read -r -d '' rel; do
  case "$rel" in template/samples/*) continue ;; samples/*.gz) continue ;; esac
  mkdir -p "$PACK/$(dirname "$rel")"
  cp "$rel" "$PACK/$rel"
done
# 켤 때 이 목록대로 앱 묶음 → 쓰는 자리로 옮긴다(home.rs sync_bundle)
(cd "$PACK" && find . -type f ! -name shipped.txt | sed 's|^\./||' | LC_ALL=C sort) >"$PACK/shipped.txt"
echo "[묶음] $PACK — 파일 $(wc -l <"$PACK/shipped.txt" | tr -d ' ')개"

# 아이콘 .icns — app/icons/icon.png 에서
ICONSET="$BASE/dist/icon.iconset"
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s app/icons/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) app/icons/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$BASE/dist/icon.icns"

rm -rf "$OUT"
echo "[설치파일] Velopack $SEMVER(osx) → $OUT"
CHAN=()
[ "${TEST:-}" = 1 ] && CHAN=(--channel osx-test)
vpk pack ${CHAN[@]+"${CHAN[@]}"} --packId JaenanGisang --packVersion "$SEMVER" --packDir "$PACK" \
  --mainExe JaenanGisang --packTitle '기상재난관리' --packAuthors '경상남도' \
  --icon "$BASE/dist/icon.icns" --delta None --outputDir "$OUT" \
  --exclude '(^|[\\/])(api_keys\.txt|wiki_seed\.zip)$'

# 공개 묶음 검사 — 키 · 위키 사본이 이름으로라도 들어 있으면 멈춘다
leak=0
for f in "$OUT"/*; do
  case "$f" in
    *.nupkg | *.zip) unzip -Z1 "$f" | grep -E '(^|/)(api_keys\.txt|wiki_seed\.zip)$' && leak=1 ;;
    *.pkg) pkgutil --payload-files "$f" 2>/dev/null | grep -E '(^|/)(api_keys\.txt|wiki_seed\.zip)$' && leak=1 ;;
  esac
done
[ "$leak" = 0 ] || { echo "묶음에 빼야 할 파일이 들어 있습니다" >&2; exit 1; }
echo '[검사] 묶음에 키 · 위키 사본 없음'
ls -l "$OUT"
