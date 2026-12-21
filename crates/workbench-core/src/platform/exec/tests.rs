use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;

fn cmd() -> PathBuf {
    PathBuf::from(
        std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into()),
    )
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_program_that_answers_in_time_gives_its_output() {
    let out = RealRunner
        .run_timeout(
            &cmd(),
            &args(&["/c", "echo", "hello"]),
            &[],
            Duration::from_secs(10),
        )
        .unwrap();
    assert_eq!(out.code, 0);
    assert_eq!(out.stdout.trim(), "hello");
}

#[test]
fn a_program_past_the_time_is_ended() {
    let start = Instant::now();
    let r = RealRunner.run_timeout(
        &cmd(),
        &args(&["/c", "ping", "-n", "30", "127.0.0.1"]),
        &[],
        Duration::from_secs(1),
    );
    assert!(r.is_err());
    assert!(
        start.elapsed() < Duration::from_secs(8),
        "{:?}",
        start.elapsed()
    );
}

/// `cmd` ends, but the program it left in the background holds the pipes:
/// the call still ends at the time limit, with the output it has.
#[test]
fn a_program_left_in_the_background_does_not_hold_the_call() {
    let start = Instant::now();
    let r = RealRunner.run_timeout(
        &cmd(),
        &args(&["/c", "start", "/b", "ping", "-n", "30", "127.0.0.1"]),
        &[],
        Duration::from_secs(2),
    );
    assert!(r.is_ok(), "{r:?}");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}
