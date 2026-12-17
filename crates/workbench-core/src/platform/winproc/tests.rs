use super::*;
use std::net::TcpListener;

#[test]
fn lists_processes_and_windows_services() {
    let me = std::env::current_exe().unwrap();
    let name = me.file_name().unwrap().to_string_lossy().to_string();
    let found = processes_named(&name).unwrap();
    assert!(found.iter().any(|(pid, _)| *pid == std::process::id()));
    // Every Windows has the Event Log service, running.
    let s = windows_services("eventlog").unwrap();
    assert!(
        s.iter()
            .any(|s| s.name.eq_ignore_ascii_case("EventLog") && s.running)
    );
}

#[test]
fn finds_the_owner_of_a_listening_port() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let all = tcp_listeners().unwrap();
    let me = all
        .iter()
        .find(|x| x.port == port)
        .expect("our listener is listed");
    assert_eq!(me.pid, std::process::id());
    assert_eq!(me.addr, IpAddr::V4(Ipv4Addr::LOCALHOST));
    let exe = process_path(me.pid).unwrap();
    assert_eq!(
        exe.file_name(),
        std::env::current_exe().unwrap().file_name()
    );
    let l6 = TcpListener::bind("[::1]:0").unwrap();
    let p6 = l6.local_addr().unwrap().port();
    assert!(
        tcp_listeners()
            .unwrap()
            .iter()
            .any(|x| x.port == p6 && x.addr == IpAddr::V6(Ipv6Addr::LOCALHOST))
    );
}

#[test]
fn named_events_are_signaled() {
    let name = format!("workbench-test-{}-ev", std::process::id());
    assert!(!signal_event(&name).unwrap(), "nobody created it");
    let ev = NamedEvent::create(&name).unwrap();
    assert!(!ev.wait(Duration::from_millis(10)));
    assert!(signal_event(&name).unwrap());
    assert!(ev.wait(Duration::from_secs(1)));
}

/// Run by the test below: starts `ping` (about 5 s) and exits at once,
/// with `spawn_detached` or, with `WB_DETACHER=std`, with
/// `std::process::Command` (to see the old behavior by hand).
#[test]
#[ignore]
fn detacher() {
    let Ok(mode) = std::env::var("WB_DETACHER") else {
        return;
    };
    let ping = PathBuf::from(std::env::var("SystemRoot").unwrap()).join(r"System32\PING.EXE");
    let args = ["-n", "6", "127.0.0.1"].map(String::from);
    let pid = if mode == "std" {
        std::process::Command::new(&ping)
            .args(&args)
            .spawn()
            .unwrap()
            .id()
    } else {
        spawn_detached(&ping, &args).unwrap()
    };
    println!("spawned {pid}");
}

#[test]
fn a_detached_child_does_not_hold_the_pipes_of_the_caller() {
    let start = std::time::Instant::now();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "platform::winproc::tests::detacher",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("WB_DETACHER", "detached")
        .output()
        .unwrap();
    let elapsed = start.elapsed();
    let text = String::from_utf8_lossy(&out.stdout);
    let pid: u32 = text
        .split("spawned ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no pid in:\n{text}"));
    // The ping still runs, but the output of the caller already ended.
    let ping = Process::open(pid).expect("the ping runs");
    assert!(ping.wait(Duration::ZERO).is_none(), "ping still running");
    let _ = ping.terminate();
    assert!(
        elapsed < Duration::from_secs(4),
        "the caller waited {elapsed:?}"
    );
}

#[test]
fn quotes_arguments_as_windows_reads_them() {
    assert_eq!(quote_arg("--root"), "--root");
    assert_eq!(quote_arg(r"C:\Users\A B\x"), r#""C:\Users\A B\x""#);
    assert_eq!(quote_arg(""), r#""""#);
    assert_eq!(quote_arg(r#"a"b"#), r#""a\"b""#);
    assert_eq!(quote_arg(r"C:\a b\"), r#""C:\a b\\""#);
    assert_eq!(quote_arg(r#"x\"y z"#), r#""x\\\"y z""#);
}
