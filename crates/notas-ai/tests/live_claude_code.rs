//! Real Claude Code CLI check. Run with `cargo test -p notas-ai -- --ignored --nocapture`.
use notas_ai::{claude_code_available, run, Action, Provider};

#[test]
#[ignore]
fn claude_code_fix() {
    if !claude_code_available() {
        eprintln!("claude CLI not installed; skipping");
        return;
    }
    let out = run(
        &Provider::ClaudeCode,
        &Action::Fix,
        "ola mundo esto es una pruba",
        "es",
    );
    eprintln!("{out:?}");
    assert!(out.is_ok());
}
