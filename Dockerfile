# 보고서 서버 Rust 판(gn-report-server) — 파이썬 없이. docs/서버 Rust 이관.md
#   docker build -f Dockerfile.rust -t jaenan-weather-rs --build-arg APP_VERSION=$(git rev-parse --short HEAD) .
#
# 파이썬 Dockerfile 과 달리: python · node · rhwp 실행 파일 · @rhwp/core(wasm) · 크로미움이 없다.
#   - 한글 파일은 rhwp 상자(rust/hwp)로, 종합 · 움짤 그림은 reports::quick 이 직접 그린다(HTML → 크로미움 안 씀)
#   - 글꼴만 있으면 된다 — 그림 글꼴은 나눔고딕(ab_glyph 가 /usr/share/fonts/truetype/nanum 을 읽는다)
# 빌드 문맥은 저장소 뿌리(파이썬 판과 같다). 새 저장소로 들어내면 rust/ · template/ · server/static · webui/static 자리만 맞춘다.

# rustc 판은 작업공간 rust-version(1.93) 이상 — 잠금 파일의 상자들이 더 새 rustc 를 바랄 수 있어 1 줄의 최신을 쓴다
FROM rust:1-trixie AS build
ENV CARGO_TERM_COLOR=never
WORKDIR /src
COPY rust/ rust/
# app(Tauri) 은 작업공간에 있지만 -p 로 서버만 만든다(GTK · WebKit 없이)
RUN cd rust && cargo build --release --locked -p gn-report-server \
 && cp target/release/gn-report-server /gn-report-server

FROM debian:trixie-slim
# 한국 시각 — 기상청 조회가 '지금(한국)' 기준이다
ENV TZ=Asia/Seoul \
    JAENAN_ROOT=/app OUTPUT_DIR=/output CONFIG_DIR=/config SERVER_TOKEN_FILE=/config/server_token.txt \
    EMERGENCY_PREFS_PATH=/config/emergency_prefs.json LAUNCHER_PREFS_PATH=/config/launcher_prefs.json \
    GN_STATIC=/app/server/static GN_WEBUI=/app/webui/static BIND=0.0.0.0:8765 RUST_LOG=info
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates tzdata fonts-nanum \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /gn-report-server /usr/local/bin/gn-report-server
# 서식 · 아이콘 · 로고 · 지점표 · 격자 · 태풍 브리핑 틀 · sample= 저장본(보고서가 여는 것 — template/ 아래만). 로컬 판 서식(pyhwpx — 버림)은 빼고
COPY template/ template/
RUN rm -rf "template/로컬"
COPY server/static/ server/static/
COPY webui/static/ webui/static/
ARG APP_VERSION=dev
ENV APP_VERSION=${APP_VERSION}
EXPOSE 8765
CMD ["gn-report-server"]
