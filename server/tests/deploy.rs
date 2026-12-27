//! 배포 스크립트(`deploy/unraid/deploy.sh` · `updater.sh`) — 켜기 실패 · 답 없음 · 정상 · 되돌리기를 가짜 docker 로 돌려 본다.
//! 진짜 컨테이너 · 바깥은 건드리지 않는다(`deploy/unraid/test.sh` 머리글).
#![cfg(target_os = "linux")]

#[test]
fn deploy_scripts_roll_back() {
    let sh = concat!(env!("CARGO_MANIFEST_DIR"), "/../deploy/unraid/test.sh");
    let o = std::process::Command::new("bash")
        .arg(sh)
        .output()
        .expect("bash");
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}
