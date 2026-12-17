use super::*;
use crate::testing::{TestDir, fake_mailpit_install, fake_mysql_install};

#[test]
fn definitions_follow_the_junctions_and_the_settings() {
    let t = TestDir::new("services-defs");
    let l = t.layout();
    let p = WorkbenchServices::new(l.clone());
    let e = p.def("mysql").unwrap_err().to_string();
    assert!(e.contains("not installed"), "{e}");
    let dir = fake_mysql_install(&l, "8.4.13.1");
    crate::install::current::switch(&l.mysql_current_link(), &dir).unwrap();
    let e = p.def("mysql").unwrap_err().to_string();
    assert!(e.contains("migrate-laragon"), "{e}");
    let data = l.mysql_data_dir(SERIES);
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("mysql.ibd"), b"x").unwrap();
    fs::write(
        data.join("mysql_upgrade_history"),
        r#"{"upgrade_history":[{"version":"8.4.14"}]}"#,
    )
    .unwrap();
    assert!(
        p.def("mysql")
            .unwrap_err()
            .to_string()
            .contains("newer than 8.4.13.1")
    );
    fs::write(
        data.join("mysql_upgrade_history"),
        r#"{"upgrade_history":[{"version":"8.4.3"}]}"#,
    )
    .unwrap();
    let mut s = appsettings::AppSettings::default();
    s.services.mysql.port = 47306;
    s.services.mailpit.smtp_port = 47025;
    s.services.mailpit.http_port = 47825;
    appsettings::save(&l, &s).unwrap();
    let d = p.def("mysql").unwrap();
    assert_eq!(d.label, "MySQL 8.4.13.1");
    assert_eq!(d.ports, [47306]);
    assert_eq!(d.stop, Stop::Event("mysqld{pid}_shutdown".into()));
    assert!(d.exe.ends_with(r"bin\mysqld.exe"));
    // prepare: my.ini created with the port; a pid file left is noted.
    fs::write(data.join("PC.pid"), "1").unwrap();
    let notes = p.prepare(&d).unwrap();
    assert!(notes[0].starts_with("created "), "{notes:?}");
    assert!(notes[1].contains("not clean"), "{notes:?}");
    assert!(l.mysql_tmp().is_dir());
    assert_eq!(p.mysql_port(), 47306);

    let dir = fake_mailpit_install(&l, "1.34.0");
    crate::install::current::switch(&l.mailpit_current_link(), &dir).unwrap();
    let d = p.def("mailpit").unwrap();
    assert_eq!(d.ports, [47025, 47825]);
    assert_eq!(d.ready_port, Some(47825));
    assert!(d.args.contains(&"127.0.0.1:47025".to_string()));
    assert!(matches!(p.def("redis"), Err(Error::UnknownService { .. })));
}

#[test]
fn postgres_runs_its_cluster_only_on_the_loopback() {
    let t = TestDir::new("services-pg");
    let l = t.layout();
    let p = WorkbenchServices::new(l.clone());
    let e = p.def("postgresql").unwrap_err().to_string();
    assert!(e.contains("not installed"), "{e}");
    let dir = crate::testing::fake_postgres_install(&l, "18.7");
    crate::install::current::switch(&l.postgres_current_link(), &dir).unwrap();
    let e = p.def("postgresql").unwrap_err().to_string();
    assert!(e.contains("wb postgres init"), "{e}");
    let data = l.postgres_data_dir(18);
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("PG_VERSION"), "17\n").unwrap();
    let e = p.def("postgresql").unwrap_err().to_string();
    assert!(e.contains("PostgreSQL 17, not 18"), "{e}");
    fs::write(data.join("PG_VERSION"), "18\n").unwrap();
    assert_eq!(p.postgres_port(), 5432);
    let mut s = appsettings::AppSettings::default();
    s.services.postgresql.port = 47432;
    appsettings::save(&l, &s).unwrap();
    let d = p.def("postgresql").unwrap();
    assert_eq!(d.label, "PostgreSQL 18.7");
    assert_eq!(d.ports, [47432]);
    assert_eq!(d.ready_port, Some(47432));
    assert_eq!(d.stop, Stop::PgSignal(winproc::PG_SIGINT));
    assert!(d.exe.ends_with(r"bin\postgres.exe"));
    let a = d.args.join(" ");
    assert!(a.contains("-p 47432"), "{a}");
    assert!(a.contains("-c listen_addresses=127.0.0.1,::1"), "{a}");
    assert!(a.contains("-c logging_collector=off"), "{a}");
    assert!(a.contains("-c lc_messages=C"), "{a}");
    assert_eq!(d.args[1], data.to_string_lossy());
    assert_eq!(tool_of("postgresql"), Some(Tool::Postgres));
}

#[test]
fn nginx_and_the_php_groups_of_the_sites() {
    let t = TestDir::new("services-web");
    let l = t.layout();
    let p = WorkbenchServices {
        layout: l.clone(),
        runner: Box::new(crate::testing::FakeTool),
    };
    assert_eq!(keys(&l), ["mysql", "postgresql", "mailpit", "nginx"]);
    let e = p.def("nginx").unwrap_err().to_string();
    assert!(e.contains("not installed"), "{e}");
    let dir = crate::testing::fake_nginx_install(&l, "1.30.8");
    crate::install::current::switch(&l.nginx_current_link(), &dir).unwrap();
    for name in [
        "php-8.4.28-nts-Win32-vs17-x64",
        "php-8.5.13-nts-Win32-vs17-x64",
    ] {
        let d = crate::testing::fake_build(&l, name, None);
        fs::write(d.join("php-cgi.exe"), b"").unwrap();
    }
    crate::install::current::switch(
        &l.current_link(),
        &l.php_dir().join("php-8.4.28-nts-Win32-vs17-x64"),
    )
    .unwrap();
    fs::create_dir_all(l.www_dir().join(r"a\public")).unwrap();
    assert_eq!(
        keys(&l),
        ["mysql", "postgresql", "mailpit", "nginx", "php-8.4"]
    );
    let mut s = appsettings::AppSettings::default();
    s.web.http_port = 47080;
    s.web.https_port = 47443;
    s.web.php_port_base = 47000;
    appsettings::save(&l, &s).unwrap();

    let d = p.def("nginx").unwrap();
    assert_eq!(d.label, "Nginx 1.30.8");
    assert_eq!(d.ports, [47080, 47443]);
    assert_eq!(d.ready_port, Some(47080));
    assert_eq!(d.stop, Stop::Event(NGINX_QUIT.into()));
    assert_eq!(d.args[0], "-p");
    assert!(d.args[1].ends_with("/tmp/nginx/"), "{:?}", d.args);
    assert!(d.args[3].ends_with("/etc/nginx/nginx.conf"), "{:?}", d.args);
    assert_eq!(d.args[4], "-e");
    // prepare: the folders and the configuration of the sites.
    let notes = p.prepare(&d).unwrap();
    assert!(notes[0].contains("etc\\nginx updated"), "{notes:?}");
    assert!(l.nginx_conf_dir().join(r"sites\a.conf").is_file());
    assert!(l.nginx_prefix().join(r"temp\client_body").is_dir());
    assert!(p.prepare(&d).unwrap().is_empty(), "up to date");

    let g = p.def("php-8.4").unwrap();
    assert_eq!(g.label, "PHP 8.4.28 (sites)");
    assert!(g.exe.ends_with("php-cgi.exe"));
    assert_eq!(g.args, ["-b", "127.0.0.1:47084"]);
    assert_eq!(g.ports, [47084]);
    assert!(g.env.contains(&("PHP_FCGI_CHILDREN".into(), "4".into())));
    assert!(
        g.env
            .contains(&("PHP_FCGI_MAX_REQUESTS".into(), "500".into()))
    );
    assert_eq!(p.label("php-8.5"), "PHP 8.5 (sites)");
    assert!(
        p.def("php-7.4")
            .unwrap_err()
            .to_string()
            .contains("not installed")
    );
}

#[test]
fn reads_whether_laragon_starts_its_mysql() {
    let t = TestDir::new("services-laragon");
    let ini = t.path.join("laragon.ini");
    assert!(!laragon_starts_mysql(&ini));
    fs::write(
        &ini,
        "[apache]\r\nUse=0\r\n[mysql]\r\nUse=-1\r\nMYSQL_ROOT_PASSWORD=x\r\n",
    )
    .unwrap();
    assert!(laragon_starts_mysql(&ini));
    fs::write(&ini, "[mysql]\r\nUse=0\r\n").unwrap();
    assert!(!laragon_starts_mysql(&ini));
}
