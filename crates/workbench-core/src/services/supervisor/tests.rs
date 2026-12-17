//! Supervisor tests with a fake service: this test executable, run again
//! with `WB_FAKE_SERVICE` set, runs [`fake_service`] (ignored in normal
//! runs). It listens on a free high port, writes to stdout and stderr, and
//! stops cleanly on the event `<prefix><pid>_shutdown`, like `mysqld`.

use super::*;
use crate::install::download::FolderTrash;
use crate::testing::TestDir;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};

const PREFIX: &str = "wbfakeservice";

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The fake service (only when run by the tests below).
#[test]
#[ignore]
fn fake_service() {
    let Ok(mode) = std::env::var("WB_FAKE_SERVICE") else {
        return;
    };
    let port: u16 = std::env::var("WB_FAKE_PORT").unwrap().parse().unwrap();
    if mode == "exit-now" {
        eprintln!("fatal: cannot start");
        std::process::exit(2);
    }
    if mode == "monitor" {
        monitor(port);
    }
    if mode == "nginx" {
        nginx_master(port);
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let ev =
        winproc::NamedEvent::create(&format!("{PREFIX}{}_shutdown", std::process::id())).unwrap();
    println!("fake ready on {port}");
    eprintln!("a line on stderr");
    let _ = std::io::stdout().flush();
    if mode.starts_with("tunnel") {
        // Like cloudflared: the URL in a box on stderr, then the edge.
        std::thread::sleep(Duration::from_millis(300));
        eprintln!("INF |  Your quick Tunnel has been created! Visit it at:  |");
        eprintln!("INF |  https://fake-words-here.trycloudflare.com           |");
        std::thread::sleep(Duration::from_millis(300));
        eprintln!("INF Registered tunnel connection connIndex=0 location=ams01");
        eprintln!("INF |  https://other-words.trycloudflare.com  |");
    }
    if mode == "tunnel-drop" {
        std::thread::sleep(Duration::from_millis(1500));
        eprintln!("ERR the connection to the edge was lost");
        std::process::exit(1);
    }
    if mode == "crash" {
        // Crash only once the supervisor has seen it ready (its readiness
        // probe connects to the port); a fixed delay from start raced with a
        // slow runner and became "exited while starting".
        let _ = listener.accept();
        std::thread::sleep(Duration::from_millis(400));
        std::process::exit(3);
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if ev.wait(Duration::from_millis(200)) {
            if mode == "ignore-stop" {
                println!("ignoring the stop");
                continue;
            }
            println!("clean shutdown");
            let _ = std::io::stdout().flush();
            std::process::exit(0);
        }
    }
    std::process::exit(9);
}

/// Like `mysqld` on Windows: a monitor process that runs the server as its
/// child (the child listens) and passes the stop on to it.
fn monitor(port: u16) -> ! {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(FAKE_ARGS)
        .env("WB_FAKE_SERVICE", "serve")
        .env("WB_FAKE_PORT", port.to_string())
        .spawn()
        .unwrap();
    let ev =
        winproc::NamedEvent::create(&format!("{PREFIX}{}_shutdown", std::process::id())).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if ev.wait(Duration::from_millis(200)) {
            let name = format!("{PREFIX}{}_shutdown", child.id());
            let _ = winproc::signal_event(&name);
            let code = child.wait().unwrap().code().unwrap_or(1);
            println!("monitor: the server ended with {code}");
            let _ = std::io::stdout().flush();
            std::process::exit(code);
        }
    }
    std::process::exit(9);
}

/// Like Nginx on Windows: a master whose worker (a child) listens; it
/// reloads on `Global\ngx_reload_<pid>` and quits on `Global\ngx_quit_<pid>`,
/// the events of `nginx -s`.
fn nginx_master(port: u16) -> ! {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(FAKE_ARGS)
        .env("WB_FAKE_SERVICE", "serve")
        .env("WB_FAKE_PORT", port.to_string())
        .spawn()
        .unwrap();
    let pid = std::process::id();
    let quit = winproc::NamedEvent::create(
        &crate::services::NGINX_QUIT.replace("{pid}", &pid.to_string()),
    )
    .unwrap();
    let reload = winproc::NamedEvent::create(
        &crate::services::NGINX_RELOAD.replace("{pid}", &pid.to_string()),
    )
    .unwrap();
    println!("master {pid}, worker {}", child.id());
    let _ = std::io::stdout().flush();
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if reload.wait(Duration::from_millis(100)) {
            println!("reloaded");
            let _ = std::io::stdout().flush();
        }
        if quit.wait(Duration::from_millis(100)) {
            let _ = winproc::signal_event(&format!("{PREFIX}{}_shutdown", child.id()));
            let _ = child.wait();
            println!("quit");
            let _ = std::io::stdout().flush();
            std::process::exit(0);
        }
    }
    std::process::exit(9);
}

const FAKE_ARGS: [&str; 5] = [
    "services::supervisor::tests::fake_service",
    "--exact",
    "--ignored",
    "--nocapture",
    "--test-threads=1",
];

struct Fake {
    port: u16,
    mode: Mutex<String>,
    stop_timeout: Duration,
    defs: AtomicUsize,
    stop: Mutex<Option<Stop>>,
    keys: Arc<Mutex<Vec<String>>>,
}

impl Provider for Fake {
    fn keys(&self) -> Vec<String> {
        self.keys.lock().unwrap().clone()
    }

    fn label(&self, _: &str) -> String {
        "Fake".into()
    }

    fn def(&self, key: &str) -> Result<ServiceDef> {
        self.defs.fetch_add(1, Ordering::SeqCst);
        let tunnel = self.mode.lock().unwrap().starts_with("tunnel");
        Ok(ServiceDef {
            key: key.into(),
            label: "Fake 1.0".into(),
            exe: std::env::current_exe().unwrap(),
            args: FAKE_ARGS.map(String::from).to_vec(),
            env: vec![
                ("WB_FAKE_SERVICE".into(), self.mode.lock().unwrap().clone()),
                ("WB_FAKE_PORT".into(), self.port.to_string()),
            ],
            cwd: None,
            ports: vec![self.port],
            ready_port: Some(self.port),
            ready_timeout: Duration::from_secs(20),
            stop: self
                .stop
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| Stop::Event(format!("{PREFIX}{{pid}}_shutdown"))),
            stop_timeout: self.stop_timeout,
            ready_line: tunnel.then(|| crate::tools::cloudflared::READY_LINE.to_string()),
            watch: tunnel
                .then_some(crate::tools::cloudflared::public_url as fn(&str) -> Option<String>),
            restart: !tunnel,
        })
    }

    fn prepare(&self, _def: &ServiceDef) -> Result<Vec<String>> {
        Ok(vec!["prepared".into()])
    }
}

fn supervisor(t: &TestDir, mode: &str, policy: Policy) -> (Supervisor, Arc<AtomicUsize>) {
    let (s, c, _) = supervisor_with(t, mode, policy, None);
    (s, c)
}

/// A supervisor whose fake stops with `stop`, and whose list of keys can change.
fn supervisor_with(
    t: &TestDir,
    mode: &str,
    policy: Policy,
    stop: Option<Stop>,
) -> (Supervisor, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
    let changes = Arc::new(AtomicUsize::new(0));
    let c = changes.clone();
    let keys = Arc::new(Mutex::new(vec!["fake".to_string()]));
    let s = Supervisor::new(
        Box::new(Fake {
            port: free_port(),
            mode: Mutex::new(mode.into()),
            stop_timeout: Duration::from_secs(10),
            defs: AtomicUsize::new(0),
            stop: Mutex::new(stop),
            keys: keys.clone(),
        }),
        t.path.join(r"data\logs"),
        Arc::new(FolderTrash {
            dir: t.path.join("trash"),
        }),
        policy,
        Box::new(move |_| {
            c.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    (s, changes, keys)
}

fn wait_for(
    s: &Supervisor,
    timeout: Duration,
    f: impl Fn(&ServiceStatus) -> bool,
) -> ServiceStatus {
    let start = Instant::now();
    loop {
        let st = s.status_of("fake");
        if f(&st) {
            return st;
        }
        assert!(start.elapsed() < timeout, "timed out; last status {st:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn log_text(st: &ServiceStatus) -> String {
    fs::read_to_string(&st.log).unwrap_or_default()
}

#[test]
fn starts_logs_and_stops_cleanly() {
    let t = TestDir::new("svc-clean");
    let (s, changes) = supervisor(&t, "serve", Policy::default());
    assert_eq!(s.status_of("fake").state, State::Stopped);
    let st = s.start("fake").unwrap();
    assert_eq!(st.state, State::Running);
    let pid = st.pid.unwrap();
    assert!(winproc::is_running(pid));
    assert!(st.since.is_some());
    assert!(st.conflicts.is_empty(), "{:?}", st.conflicts);
    assert!(changes.load(Ordering::SeqCst) >= 2);
    // Starting again leaves it as it is.
    assert_eq!(s.start("fake").unwrap().pid, Some(pid));

    let st = wait_for(&s, Duration::from_secs(5), |st| {
        log_text(st).contains("a line on stderr")
    });
    assert_eq!(st.log, t.path.join(r"data\logs\fake.log"));
    let out = s.stop("fake").unwrap();
    assert!(out.was_running && !out.forced, "{out:?}");
    let st = s.status_of("fake");
    assert_eq!(st.state, State::Stopped);
    assert_eq!(st.pid, None);
    assert!(!winproc::is_running(pid));
    let log = log_text(&st);
    for want in [
        "== prepared",
        "== starting Fake 1.0",
        "fake ready on",
        "== running",
        "== stop requested",
        "clean shutdown",
        "== exited with code 0",
    ] {
        assert!(log.contains(want), "{want} not in:\n{log}");
    }
    assert!(s.log_tail("fake", 2).unwrap().len() == 2);
    // Stopping a stopped service is fine.
    assert!(!s.stop("fake").unwrap().was_running);
    assert!(matches!(
        s.start("other"),
        Err(Error::UnknownService { .. })
    ));
}

#[test]
fn the_child_of_a_monitor_process_is_not_a_conflict() {
    let t = TestDir::new("svc-monitor");
    let (s, _) = supervisor(&t, "monitor", Policy::default());
    let st = s.start("fake").unwrap();
    let monitor = st.pid.unwrap();
    let port = st.ports[0];
    // The listener is the child, in the job: not a conflict.
    let owners = port_owners(port, Some(monitor)).unwrap();
    assert_eq!(owners.len(), 1, "{owners:?}");
    assert!(s.inner.job.contains(owners[0].pid));
    assert!(st.conflicts.is_empty(), "{:?}", st.conflicts);
    // A process out of the job on the same port is one.
    if let Ok(_other) = TcpListener::bind(("::1", port)) {
        let st = s.status_of("fake");
        assert_eq!(st.conflicts.len(), 1, "{:?}", st.conflicts);
        assert_eq!(st.conflicts[0].pid, std::process::id());
    }
    let out = s.stop("fake").unwrap();
    assert!(!out.forced, "{out:?}");
    let log = log_text(&s.status_of("fake"));
    assert!(log.contains("clean shutdown"), "{log}");
    assert!(log.contains("monitor: the server ended with 0"), "{log}");
    assert!(!winproc::is_running(owners[0].pid));
}

#[test]
fn a_busy_port_refuses_the_start_and_names_the_process() {
    let t = TestDir::new("svc-busy");
    let (s, _) = supervisor(&t, "serve", Policy::default());
    let port = s.status_of("fake").ports.first().copied();
    assert_eq!(port, None, "ports are known after the first definition");
    // Find the port of the provider and take it.
    let def = s.inner.provider.def("fake").unwrap();
    let _taken = TcpListener::bind(("127.0.0.1", def.ports[0])).unwrap();
    let err = s.start("fake").unwrap_err();
    let me = std::env::current_exe().unwrap();
    let text = err.to_string();
    assert!(matches!(err, Error::PortBusy { .. }), "{text}");
    assert!(
        text.contains(&format!("PID {}", std::process::id())),
        "{text}"
    );
    assert!(
        text.contains(&me.file_name().unwrap().to_string_lossy().to_string()),
        "{text}"
    );
    assert!(matches!(s.status_of("fake").state, State::Failed { .. }));
    let log = log_text(&s.status_of("fake"));
    assert!(log.contains("== not started: port"), "{log}");
}

#[test]
fn a_tunnel_shows_its_first_url_and_is_not_restarted() {
    let t = TestDir::new("svc-tunnel");
    let (s, _) = supervisor(&t, "tunnel", Policy::default());
    // Running only after the line of the edge, with the first URL.
    let st = s.start("fake").unwrap();
    assert_eq!(st.state, State::Running);
    assert_eq!(
        st.found.as_deref(),
        Some("https://fake-words-here.trycloudflare.com")
    );
    let json = serde_json::to_string(&st).unwrap();
    assert!(json.contains("\"found\""), "{json}");
    s.stop("fake").unwrap();
    let st = s.status_of("fake");
    assert_eq!(st.state, State::Stopped);
    assert_eq!(st.found, None);

    // A tunnel that drops fails, without a restart (it would get another URL).
    let t = TestDir::new("svc-tunnel-drop");
    let (s, _) = supervisor(&t, "tunnel-drop", Policy::default());
    s.start("fake").unwrap();
    let st = wait_for(&s, Duration::from_secs(20), |st| {
        matches!(st.state, State::Failed { .. })
    });
    assert_eq!(st.restarts, 0);
    assert_eq!(st.found, None);
    let log = log_text(&st);
    assert!(log.contains("connection to the edge was lost"), "{log}");
    assert_eq!(log.matches("== starting").count(), 1, "{log}");
}

#[test]
fn a_crash_restarts_up_to_the_limit_then_fails() {
    let t = TestDir::new("svc-crash");
    let policy = Policy {
        max_restarts: 2,
        window: Duration::from_secs(60),
        backoff: vec![Duration::from_millis(100)],
        ..Policy::default()
    };
    let (s, _) = supervisor(&t, "crash", policy);
    s.start("fake").unwrap();
    let st = wait_for(&s, Duration::from_secs(40), |st| {
        matches!(st.state, State::Failed { .. })
    });
    let State::Failed { message } = &st.state else {
        unreachable!()
    };
    assert!(message.contains("3 times"), "{message}");
    assert_eq!(st.restarts, 2);
    let log = log_text(&st);
    assert!(log.contains("restart 1 in"), "{log}");
    assert!(log.contains("restart 2 in"), "{log}");
    assert_eq!(log.matches("== starting").count(), 3, "{log}");
    // A stop clears the failure.
    s.stop("fake").unwrap();
    assert_eq!(s.status_of("fake").state, State::Stopped);
}

#[test]
fn an_exit_while_starting_fails_without_restart() {
    let t = TestDir::new("svc-exitnow");
    let (s, _) = supervisor(&t, "exit-now", Policy::default());
    let err = s.start("fake").unwrap_err().to_string();
    assert!(err.contains("exited with code 2 while starting"), "{err}");
    let st = s.status_of("fake");
    assert!(log_text(&st).contains("fatal: cannot start"));
    assert_eq!(st.restarts, 0);
}

#[test]
fn a_stop_that_is_ignored_is_forced_after_the_timeout() {
    let t = TestDir::new("svc-force");
    let changes = Arc::new(AtomicUsize::new(0));
    let s = Supervisor::new(
        Box::new(Fake {
            port: free_port(),
            mode: Mutex::new("ignore-stop".into()),
            stop_timeout: Duration::from_millis(600),
            defs: AtomicUsize::new(0),
            stop: Mutex::new(None),
            keys: Arc::new(Mutex::new(vec!["fake".to_string()])),
        }),
        t.path.join("logs"),
        Arc::new(FolderTrash {
            dir: t.path.join("trash"),
        }),
        Policy::default(),
        Box::new(move |_| {
            changes.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    let pid = s.start("fake").unwrap().pid.unwrap();
    let out = s.stop("fake").unwrap();
    assert!(out.forced, "{out:?}");
    assert!(!winproc::is_running(pid));
    let log = log_text(&s.status_of("fake"));
    assert!(log.contains("ignoring the stop"), "{log}");
    assert!(log.contains("== ended without a clean stop"), "{log}");
    assert_eq!(s.status_of("fake").state, State::Stopped);
}

#[test]
fn closing_the_job_ends_its_processes() {
    let port = free_port();
    let job = Job::new().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "services::supervisor::tests::fake_service",
            "--exact",
            "--ignored",
            "--test-threads=1",
        ])
        .env("WB_FAKE_SERVICE", "serve")
        .env("WB_FAKE_PORT", port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(winproc::CREATE_SUSPENDED | winproc::CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    job.adopt(&child).unwrap();
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "fake did not start"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let p = Process::open(child.id()).unwrap();
    assert_eq!(p.wait(Duration::ZERO), None);
    drop(job);
    assert!(p.wait(Duration::from_secs(5)).is_some(), "the job ended it");
    let _ = child.wait();
}

#[test]
fn the_log_rotates_to_the_recycle_bin() {
    let t = TestDir::new("svc-log");
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let policy = Policy {
        log_max_bytes: 300,
        log_keep: 2,
        ..Policy::default()
    };
    let mut log = ServiceLog::new(&t.path.join("logs"), "mysql", &policy, Arc::new(trash));
    for i in 0..40 {
        log.line(&format!("line {i:02} of the log"));
    }
    let dir = t.path.join("logs");
    assert!(dir.join("mysql.log").is_file());
    assert!(dir.join("mysql.1.log").is_file());
    assert!(dir.join("mysql.2.log").is_file());
    assert!(!dir.join("mysql.3.log").exists());
    assert!(fs::read_dir(t.path.join("trash")).unwrap().count() > 0);
    for f in ["mysql.log", "mysql.1.log", "mysql.2.log"] {
        assert!(fs::metadata(dir.join(f)).unwrap().len() <= 300);
    }
    let last = tail(&dir.join("mysql.log"), 1);
    assert!(last[0].ends_with("line 39 of the log"), "{last:?}");
}

#[test]
fn a_terminate_ends_the_whole_tree() {
    // php-cgi.exe with PHP_FCGI_CHILDREN, Nginx with its worker: ending the
    // first process alone would leave the others running.
    let t = TestDir::new("svc-tree");
    let (s, _, _) = supervisor_with(&t, "monitor", Policy::default(), Some(Stop::Terminate));
    let st = s.start("fake").unwrap();
    let pid = st.pid.unwrap();
    let start = Instant::now();
    let kids = loop {
        let k = winproc::descendants(pid).unwrap();
        if !k.is_empty() || start.elapsed() > Duration::from_secs(10) {
            break k;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // The server child (and its console host, when Windows gives it one).
    assert!(!kids.is_empty());
    let out = s.stop("fake").unwrap();
    assert!(out.was_running && !out.forced);
    let start = Instant::now();
    while kids.iter().any(|k| winproc::is_running(*k)) {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "a child is still running: {kids:?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn nginx_reloads_and_quits_by_its_events() {
    let t = TestDir::new("svc-nginx");
    let (s, _, _) = supervisor_with(
        &t,
        "nginx",
        Policy::default(),
        Some(Stop::Event(crate::services::NGINX_QUIT.into())),
    );
    assert!(
        !s.signal("fake", crate::services::NGINX_RELOAD).unwrap(),
        "not running"
    );
    let st = s.start("fake").unwrap();
    assert!(
        st.conflicts.is_empty(),
        "the worker is ours: {:?}",
        st.conflicts
    );
    // The master creates its events right after the worker: wait for them.
    let start = Instant::now();
    while !s.signal("fake", crate::services::NGINX_RELOAD).unwrap() {
        assert!(start.elapsed() < Duration::from_secs(10), "no reload event");
        std::thread::sleep(Duration::from_millis(50));
    }
    wait_for(&s, Duration::from_secs(5), |st| {
        log_text(st).contains("reloaded")
    });
    let out = s.stop("fake").unwrap();
    assert!(out.was_running && !out.forced, "{out:?}");
    let st = s.status_of("fake");
    assert!(log_text(&st).contains("quit"), "{}", log_text(&st));
}

#[test]
fn a_service_that_leaves_the_list_stays_until_stopped() {
    let t = TestDir::new("svc-dynamic");
    let (s, _, keys) = supervisor_with(&t, "serve", Policy::default(), None);
    s.start("fake").unwrap();
    keys.lock().unwrap().clear();
    let st = s.status();
    assert_eq!(st.len(), 1, "still running, still listed");
    assert_eq!(st[0].state, State::Running);
    assert!(s.active().contains(&"fake".to_string()));
    s.stop("fake").unwrap();
    assert!(s.status().is_empty());
    assert!(matches!(s.start("fake"), Err(Error::UnknownService { .. })));
}

/// The web stack with fake processes: `nginx` is a fake master with its
/// worker, each `php-x.y` group a fake server on its own port.
struct FakeWeb {
    layout: crate::layout::Layout,
    ports: Mutex<HashMap<String, u16>>,
}

impl Provider for FakeWeb {
    fn keys(&self) -> Vec<String> {
        let mut k = vec!["nginx".to_string()];
        k.extend(crate::web::needed_groups(&self.layout).unwrap());
        k
    }

    fn label(&self, key: &str) -> String {
        key.into()
    }

    fn def(&self, key: &str) -> Result<ServiceDef> {
        let port = *self
            .ports
            .lock()
            .unwrap()
            .entry(key.to_string())
            .or_insert_with(free_port);
        let nginx = key == "nginx";
        Ok(ServiceDef {
            key: key.into(),
            label: key.into(),
            exe: std::env::current_exe().unwrap(),
            args: FAKE_ARGS.map(String::from).to_vec(),
            env: vec![
                (
                    "WB_FAKE_SERVICE".into(),
                    if nginx { "nginx" } else { "serve" }.into(),
                ),
                ("WB_FAKE_PORT".into(), port.to_string()),
            ],
            cwd: None,
            ports: vec![port],
            ready_port: Some(port),
            ready_timeout: Duration::from_secs(20),
            stop: if nginx {
                Stop::Event(crate::services::NGINX_QUIT.into())
            } else {
                Stop::Terminate
            },
            stop_timeout: Duration::from_secs(10),
            ready_line: None,
            watch: None,
            restart: true,
        })
    }
}

#[test]
fn changing_the_php_of_a_site_leaves_the_other_groups_running() {
    use crate::web::sites::{self, SiteEntry};
    let t = TestDir::new("svc-web");
    let l = t.layout();
    for name in [
        "php-8.4.28-nts-Win32-vs17-x64",
        "php-8.5.13-nts-Win32-vs17-x64",
    ] {
        crate::testing::fake_build(&l, name, None);
    }
    crate::install::current::switch(
        &l.current_link(),
        &l.php_dir().join("php-8.4.28-nts-Win32-vs17-x64"),
    )
    .unwrap();
    std::fs::create_dir_all(l.www_dir().join(r"a\public")).unwrap();
    std::fs::create_dir_all(l.www_dir().join(r"b\public")).unwrap();
    let s = Supervisor::new(
        Box::new(FakeWeb {
            layout: l.clone(),
            ports: Mutex::new(HashMap::new()),
        }),
        t.path.join(r"data\logs"),
        Arc::new(FolderTrash {
            dir: t.path.join("trash"),
        }),
        Policy::default(),
        Box::new(|_| {}),
    )
    .unwrap();

    let r = crate::web::start(&s, &l).unwrap();
    assert_eq!(r.started, ["php-8.4", "nginx"]);
    let pid84 = s.status_of("php-8.4").pid.unwrap();
    wait_until(|| log_of(&s, "nginx").contains("master"));

    // b moves to 8.5: its group starts, Nginx reloads, 8.4 keeps running.
    let mut f = sites::load(&l).unwrap();
    f.sites.insert(
        "b".into(),
        SiteEntry {
            php: Some("8.5".into()),
            ..SiteEntry::default()
        },
    );
    sites::save(&l, &f).unwrap();
    let r = crate::web::reconcile(&s, &l).unwrap();
    assert_eq!(r.started, ["php-8.5"]);
    assert!(r.reloaded && r.stopped.is_empty(), "{r:?}");
    assert_eq!(s.status_of("php-8.4").pid, Some(pid84), "not restarted");
    wait_until(|| log_of(&s, "nginx").contains("reloaded"));

    // a moves too: 8.4 is no longer used and stops after the reload.
    f.sites.insert("a".into(), f.sites["b"].clone());
    sites::save(&l, &f).unwrap();
    let r = crate::web::reconcile(&s, &l).unwrap();
    assert_eq!(r.stopped, ["php-8.4"]);
    assert!(r.started.is_empty());
    assert!(
        !s.status().iter().any(|st| st.key == "php-8.4"),
        "gone from the list"
    );

    let stopped = crate::web::stop(&s).unwrap();
    assert_eq!(stopped, ["nginx", "php-8.5"]);
    assert!(s.active().is_empty());
}

fn log_of(s: &Supervisor, key: &str) -> String {
    fs::read_to_string(s.status_of(key).log).unwrap_or_default()
}

fn wait_until(f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}
