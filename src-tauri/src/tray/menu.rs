//! The native tray menu, built group by group from the snapshot of the state.

use super::*;
use crate::i18n::t;
use crate::tr;
use workbench_core::appsettings::features::Area;

pub(super) fn build_menu(app: &AppHandle, s: Option<&Snapshot>) -> tauri::Result<Menu<Wry>> {
    // Phase 25: the areas that are off have no group (the snapshot already
    // shows their tools as not installed).
    let areas = app.state::<AppState>().areas();
    let mut items: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
    items.push(Box::new(MenuItem::with_id(
        app,
        "open",
        &t().menu.open,
        true,
        None::<&str>,
    )?));
    if let Some(v) = crate::selfupdate::available(&app.state::<AppState>()) {
        items.push(Box::new(MenuItem::with_id(
            app,
            "self-update",
            tr!(t().menu.update, version = v),
            true,
            None::<&str>,
        )?));
    }
    if s.is_none() {
        items.push(Box::new(MenuItem::with_id(
            app,
            "read-error",
            &t().menu.read_error,
            false,
            None::<&str>,
        )?));
    }
    items.push(Box::new(PredefinedMenuItem::separator(app)?));

    // PHP ▸ versions, then the profile.
    if let Some(s) = s
        && areas.is_on(Area::Php)
    {
        let mut php: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        for b in &s.builds {
            php.push(Box::new(CheckMenuItem::with_id(
                app,
                format!("{PHP_PREFIX}{}", b.name),
                format!("PHP {}  ·  {}", b.version, b.compiler),
                true,
                b.active,
                None::<&str>,
            )?));
        }
        if s.builds.is_empty() {
            php.push(Box::new(MenuItem::with_id(
                app,
                "install-php",
                &t().menu.install_php,
                true,
                None::<&str>,
            )?));
        }
        php.push(Box::new(PredefinedMenuItem::separator(app)?));
        php.push(Box::new(MenuItem::with_id(
            app,
            "profile",
            &t().menu.php_profile,
            true,
            None::<&str>,
        )?));
        php.push(Box::new(MenuItem::with_id(
            app,
            "composer-page",
            &t().menu.composer_page,
            true,
            None::<&str>,
        )?));
        let refs: Vec<&dyn IsMenuItem<Wry>> = php.iter().map(|i| i.as_ref()).collect();
        let title = match &s.active {
            Some(v) => format!("PHP {v}"),
            None => "PHP".to_string(),
        };
        items.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
    }

    // Node ▸ versions, then pnpm ▸ versions (only when something is installed).
    if let Some(s) = s
        && (!s.node.versions.is_empty()
            || !s.pnpm.versions.is_empty()
            || !s.yarn.versions.is_empty()
            || !s.bun.versions.is_empty()
            || !s.deno.versions.is_empty())
    {
        let mut node: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        for v in &s.node.versions {
            node.push(Box::new(CheckMenuItem::with_id(
                app,
                format!("{NODE_PREFIX}{}", v.name),
                format!("Node {}", v.version),
                true,
                v.active,
                None::<&str>,
            )?));
        }
        if s.node.versions.is_empty() {
            node.push(Box::new(MenuItem::with_id(
                app,
                "no-node",
                &t().menu.no_node,
                false,
                None::<&str>,
            )?));
        }
        if !s.pnpm.versions.is_empty() {
            let mut pnpm: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
            for v in &s.pnpm.versions {
                pnpm.push(Box::new(CheckMenuItem::with_id(
                    app,
                    format!("{PNPM_PREFIX}{}", v.name),
                    format!("pnpm {}", v.version),
                    true,
                    v.active,
                    None::<&str>,
                )?));
            }
            pnpm.push(Box::new(PredefinedMenuItem::separator(app)?));
            pnpm.push(Box::new(MenuItem::with_id(
                app,
                "pnpm-page",
                &t().menu.pnpm_versions,
                true,
                None::<&str>,
            )?));
            let refs: Vec<&dyn IsMenuItem<Wry>> = pnpm.iter().map(|i| i.as_ref()).collect();
            let title = match &s.pnpm.active {
                Some(v) => format!("pnpm {v}"),
                None => "pnpm".to_string(),
            };
            node.push(Box::new(PredefinedMenuItem::separator(app)?));
            node.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
        }
        // Phase 19: Yarn, Bun and Deno, each with its versions and its screen.
        for (snap, prefix, label, page, more) in [
            (
                &s.yarn,
                YARN_PREFIX,
                "Yarn",
                "yarn-page",
                &t().menu.yarn_versions,
            ),
            (
                &s.bun,
                BUN_PREFIX,
                "Bun",
                "bun-page",
                &t().menu.bun_versions,
            ),
            (
                &s.deno,
                DENO_PREFIX,
                "Deno",
                "deno-page",
                &t().menu.deno_versions,
            ),
        ] {
            if snap.versions.is_empty() {
                continue;
            }
            let mut sub: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
            for v in &snap.versions {
                sub.push(Box::new(CheckMenuItem::with_id(
                    app,
                    format!("{prefix}{}", v.name),
                    format!("{label} {}", v.version),
                    true,
                    v.active,
                    None::<&str>,
                )?));
            }
            sub.push(Box::new(PredefinedMenuItem::separator(app)?));
            sub.push(Box::new(MenuItem::with_id(
                app,
                page,
                more,
                true,
                None::<&str>,
            )?));
            let refs: Vec<&dyn IsMenuItem<Wry>> = sub.iter().map(|i| i.as_ref()).collect();
            let title = match &snap.active {
                Some(v) => format!("{label} {v}"),
                None => label.to_string(),
            };
            node.push(Box::new(PredefinedMenuItem::separator(app)?));
            node.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
        }
        node.push(Box::new(PredefinedMenuItem::separator(app)?));
        node.push(Box::new(MenuItem::with_id(
            app,
            "node-page",
            &t().menu.node_versions,
            true,
            None::<&str>,
        )?));
        let refs: Vec<&dyn IsMenuItem<Wry>> = node.iter().map(|i| i.as_ref()).collect();
        let title = match &s.node.active {
            Some(v) => format!("Node {v}"),
            None => "Node".to_string(),
        };
        items.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
    }

    // Python ▸ versions, then uv ▸ versions (phase 14, only when something
    // is installed).
    if let Some(s) = s
        && (!s.python.versions.is_empty() || !s.uv.versions.is_empty())
    {
        let mut py: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        for v in &s.python.versions {
            py.push(Box::new(CheckMenuItem::with_id(
                app,
                format!("{PYTHON_PREFIX}{}", v.name),
                format!("Python {}", v.version),
                true,
                v.active,
                None::<&str>,
            )?));
        }
        if s.python.versions.is_empty() {
            py.push(Box::new(MenuItem::with_id(
                app,
                "no-python",
                &t().menu.no_python,
                false,
                None::<&str>,
            )?));
        }
        if !s.uv.versions.is_empty() {
            let mut uv: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
            for v in &s.uv.versions {
                uv.push(Box::new(CheckMenuItem::with_id(
                    app,
                    format!("{UV_PREFIX}{}", v.name),
                    format!("uv {}", v.version),
                    true,
                    v.active,
                    None::<&str>,
                )?));
            }
            uv.push(Box::new(PredefinedMenuItem::separator(app)?));
            uv.push(Box::new(MenuItem::with_id(
                app,
                "uv-page",
                &t().menu.uv_versions,
                true,
                None::<&str>,
            )?));
            let refs: Vec<&dyn IsMenuItem<Wry>> = uv.iter().map(|i| i.as_ref()).collect();
            let title = match &s.uv.active {
                Some(v) => format!("uv {v}"),
                None => "uv".to_string(),
            };
            py.push(Box::new(PredefinedMenuItem::separator(app)?));
            py.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
        }
        py.push(Box::new(PredefinedMenuItem::separator(app)?));
        py.push(Box::new(MenuItem::with_id(
            app,
            "python-page",
            &t().menu.python_versions,
            true,
            None::<&str>,
        )?));
        let refs: Vec<&dyn IsMenuItem<Wry>> = py.iter().map(|i| i.as_ref()).collect();
        let title = match &s.python.active {
            Some(v) => format!("Python {v}"),
            None => "Python".to_string(),
        };
        items.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
    }

    // Java ▸ versions (phase 20, only when a JDK is installed).
    if let Some(s) = s
        && !s.java.versions.is_empty()
    {
        let mut java: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        for v in &s.java.versions {
            java.push(Box::new(CheckMenuItem::with_id(
                app,
                format!("{JAVA_PREFIX}{}", v.name),
                format!("Java {}", v.version),
                true,
                v.active,
                None::<&str>,
            )?));
        }
        java.push(Box::new(PredefinedMenuItem::separator(app)?));
        java.push(Box::new(MenuItem::with_id(
            app,
            "java-page",
            &t().menu.java_versions,
            true,
            None::<&str>,
        )?));
        let refs: Vec<&dyn IsMenuItem<Wry>> = java.iter().map(|i| i.as_ref()).collect();
        let title = match &s.java.active {
            Some(v) => format!("Java {v}"),
            None => "Java".to_string(),
        };
        items.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
    }

    // Sites ▸ (phase 9, with Nginx installed): each site opens, and (phase
    // 13) is shared on a public URL; the shared ones come first.
    if let Some(s) = s
        && !s.nginx.versions.is_empty()
    {
        let running = s.services.iter().any(|x| {
            x.key == "nginx" && x.state == workbench_core::services::supervisor::State::Running
        });
        let tunnel = |name: &str| {
            let k = workbench_core::web::share::key(name);
            s.services.iter().find(|x| x.key == k).cloned()
        };
        let mut sites: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        let mut shared = 0;
        for (name, _) in &s.sites {
            if let Some(tun) = tunnel(name)
                && tun.state.is_active()
            {
                shared += 1;
                let label = match &tun.found {
                    Some(url) => tr!(t().menu.copy_url, url = url, site = name),
                    None => tr!(t().menu.sharing, site = name),
                };
                sites.push(Box::new(MenuItem::with_id(
                    app,
                    format!("{SITE_COPY}{name}"),
                    label,
                    tun.found.is_some(),
                    None::<&str>,
                )?));
            }
        }
        if shared > 0 {
            sites.push(Box::new(PredefinedMenuItem::separator(app)?));
        }
        for (name, url) in &s.sites {
            let tun = tunnel(name);
            let active = tun.as_ref().is_some_and(|x| x.state.is_active());
            let mut sub: Vec<Box<dyn IsMenuItem<Wry>>> = vec![Box::new(MenuItem::with_id(
                app,
                format!("{SITE_OPEN}{name}"),
                tr!(t().menu.open_site, url = url.trim_end_matches('/')),
                running,
                None::<&str>,
            )?)];
            if active {
                sub.push(Box::new(MenuItem::with_id(
                    app,
                    format!("{SITE_COPY}{name}"),
                    &t().menu.copy_public_url,
                    tun.as_ref().is_some_and(|x| x.found.is_some()),
                    None::<&str>,
                )?));
                sub.push(Box::new(MenuItem::with_id(
                    app,
                    format!("{SITE_UNSHARE}{name}"),
                    &t().menu.stop_sharing,
                    true,
                    None::<&str>,
                )?));
            } else if areas.is_on(Area::Share) {
                sub.push(Box::new(MenuItem::with_id(
                    app,
                    format!("{SITE_SHARE}{name}"),
                    &t().menu.share,
                    running,
                    None::<&str>,
                )?));
            }
            let refs: Vec<&dyn IsMenuItem<Wry>> = sub.iter().map(|i| i.as_ref()).collect();
            let title = if active {
                tr!(t().menu.site_shared, site = name)
            } else {
                name.clone()
            };
            sites.push(Box::new(Submenu::with_items(app, title, true, &refs)?));
        }
        if !s.sites.is_empty() {
            sites.push(Box::new(PredefinedMenuItem::separator(app)?));
        }
        sites.push(Box::new(MenuItem::with_id(
            app,
            "projects-page",
            &t().menu.projects,
            true,
            None::<&str>,
        )?));
        sites.push(Box::new(MenuItem::with_id(
            app,
            "new-project-page",
            &t().menu.new_project,
            true,
            None::<&str>,
        )?));
        sites.push(Box::new(MenuItem::with_id(
            app,
            "sites-page",
            &t().menu.sites_page,
            true,
            None::<&str>,
        )?));
        let refs: Vec<&dyn IsMenuItem<Wry>> = sites.iter().map(|i| i.as_ref()).collect();
        items.push(Box::new(Submenu::with_items(
            app,
            &t().menu.sites,
            true,
            &refs,
        )?));
    }

    // Sites without Nginx: they wait for it (phase 23).
    if let Some(s) = s
        && s.nginx.versions.is_empty()
        && !s.sites.is_empty()
    {
        let install = MenuItem::with_id(
            app,
            "install-nginx",
            &t().menu.install_nginx,
            true,
            None::<&str>,
        )?;
        items.push(Box::new(Submenu::with_items(
            app,
            &t().menu.sites,
            true,
            &[&install as &dyn IsMenuItem<Wry>],
        )?));
    }

    // Serviços ▸ (only when MySQL, PostgreSQL, Mailpit or Nginx is installed)
    if let Some(s) = s
        && (!s.mysql.versions.is_empty()
            || !s.postgresql.versions.is_empty()
            || !s.mailpit.versions.is_empty()
            || !s.nginx.versions.is_empty())
    {
        let mut svc: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        for st in &s.services {
            let installed = match st.key.as_str() {
                "mysql" => !s.mysql.versions.is_empty(),
                "postgresql" => !s.postgresql.versions.is_empty(),
                "mailpit" => !s.mailpit.versions.is_empty(),
                "nginx" => !s.nginx.versions.is_empty(),
                _ => true,
            };
            if !installed {
                continue;
            }
            let state = service_state_text(st);
            let mut sub: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
            if st.state.is_active() {
                sub.push(Box::new(MenuItem::with_id(
                    app,
                    format!("{SVC_STOP}{}", st.key),
                    &t().menu.stop,
                    st.state != workbench_core::services::supervisor::State::Stopping,
                    None::<&str>,
                )?));
                sub.push(Box::new(MenuItem::with_id(
                    app,
                    format!("{SVC_RESTART}{}", st.key),
                    &t().menu.restart,
                    st.state == workbench_core::services::supervisor::State::Running,
                    None::<&str>,
                )?));
            } else {
                sub.push(Box::new(MenuItem::with_id(
                    app,
                    format!("{SVC_START}{}", st.key),
                    &t().menu.start,
                    true,
                    None::<&str>,
                )?));
            }
            sub.push(Box::new(MenuItem::with_id(
                app,
                format!("{SVC_LOG}{}", st.key),
                &t().menu.view_log,
                true,
                None::<&str>,
            )?));
            let refs: Vec<&dyn IsMenuItem<Wry>> = sub.iter().map(|i| i.as_ref()).collect();
            svc.push(Box::new(Submenu::with_items(
                app,
                format!("{} — {state}", st.label),
                true,
                &refs,
            )?));
        }
        {
            // The DNS of the local domains: part of the tray (phase 10).
            let dns = app.state::<AppState>().dns.state();
            let on = !matches!(dns, crate::dns::DnsState::Off);
            let toggle = MenuItem::with_id(
                app,
                if on { "dns-off" } else { "dns-on" },
                if on {
                    &t().menu.turn_off
                } else {
                    &t().menu.turn_on
                },
                true,
                None::<&str>,
            )?;
            let page = MenuItem::with_id(app, "dns-page", &t().menu.dns_page, true, None::<&str>)?;
            svc.push(Box::new(Submenu::with_items(
                app,
                crate::dns::menu_text(&dns),
                true,
                &[&toggle, &page],
            )?));
        }
        svc.push(Box::new(PredefinedMenuItem::separator(app)?));
        svc.push(Box::new(MenuItem::with_id(
            app,
            "svc-start-all",
            &t().menu.start_all,
            true,
            None::<&str>,
        )?));
        svc.push(Box::new(MenuItem::with_id(
            app,
            "svc-stop-all",
            &t().menu.stop_all,
            s.services.iter().any(|x| x.state.is_active()),
            None::<&str>,
        )?));
        for w in &s.windows {
            svc.push(Box::new(MenuItem::with_id(
                app,
                format!("win-svc:{}", w.name),
                tr!(
                    t().menu.windows_service,
                    name = w.display,
                    state = if w.running {
                        &t().menu.running
                    } else {
                        &t().menu.stopped
                    }
                ),
                false,
                None::<&str>,
            )?));
        }
        svc.push(Box::new(PredefinedMenuItem::separator(app)?));
        svc.push(Box::new(MenuItem::with_id(
            app,
            "services-page",
            &t().menu.services_page,
            true,
            None::<&str>,
        )?));
        let refs: Vec<&dyn IsMenuItem<Wry>> = svc.iter().map(|i| i.as_ref()).collect();
        items.push(Box::new(Submenu::with_items(
            app,
            &t().menu.services,
            true,
            &refs,
        )?));
    }

    // Ferramentas ▸
    let has_active = s.is_some_and(|s| s.active.is_some());
    let mut tools: Vec<Box<dyn IsMenuItem<Wry>>> = vec![
        Box::new(MenuItem::with_id(
            app,
            "terminal",
            &t().menu.terminal,
            has_active,
            None::<&str>,
        )?),
        Box::new(MenuItem::with_id(
            app,
            "root-folder",
            &t().menu.root_folder,
            true,
            None::<&str>,
        )?),
    ];
    if areas.is_on(Area::Git) {
        tools.push(Box::new(MenuItem::with_id(
            app,
            "git-page",
            &t().menu.git_page,
            true,
            None::<&str>,
        )?));
    }
    if let Some(s) = s
        && !s.mailpit.versions.is_empty()
    {
        let running = s.services.iter().any(|x| {
            x.key == "mailpit" && x.state == workbench_core::services::supervisor::State::Running
        });
        tools.push(Box::new(MenuItem::with_id(
            app,
            "mailbox",
            &t().menu.mailbox,
            running,
            None::<&str>,
        )?));
    }
    let refs: Vec<&dyn IsMenuItem<Wry>> = tools.iter().map(|i| i.as_ref()).collect();
    items.push(Box::new(Submenu::with_items(
        app,
        &t().menu.tools,
        true,
        &refs,
    )?));
    items.push(Box::new(PredefinedMenuItem::separator(app)?));

    // A root that was never configured (phase 23).
    let state = app.state::<crate::state::AppState>();
    if workbench_core::setup::needed(&state.layout) {
        items.push(Box::new(MenuItem::with_id(
            app,
            "setup",
            &t().menu.setup,
            true,
            None::<&str>,
        )?));
    }
    let (can_integrate, can_disconnect) = s
        .map(|s| (s.integration.can_integrate, s.integration.can_disconnect))
        .unwrap_or((false, false));
    items.push(Box::new(MenuItem::with_id(
        app,
        "integrate",
        &t().menu.integrate,
        can_integrate,
        None::<&str>,
    )?));
    items.push(Box::new(MenuItem::with_id(
        app,
        "disconnect",
        &t().menu.disconnect,
        can_disconnect,
        None::<&str>,
    )?));
    items.push(Box::new(PredefinedMenuItem::separator(app)?));
    items.push(Box::new(MenuItem::with_id(
        app,
        "quit",
        &t().menu.quit,
        true,
        None::<&str>,
    )?));
    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|i| i.as_ref()).collect();
    Menu::with_items(app, &refs)
}

fn service_state_text(s: &workbench_core::services::supervisor::ServiceStatus) -> String {
    use workbench_core::services::supervisor::State;
    match &s.state {
        State::Stopped => t().menu.state_stopped.clone(),
        State::Starting => t().menu.state_starting.clone(),
        State::Running if !s.conflicts.is_empty() => t().menu.state_conflict.clone(),
        State::Running => t().menu.state_running.clone(),
        State::Stopping => t().menu.state_stopping.clone(),
        State::Restarting { attempt, of } => {
            tr!(t().menu.state_restarting, attempt = attempt, of = of)
        }
        State::Failed { .. } => t().menu.state_failed.clone(),
    }
}
