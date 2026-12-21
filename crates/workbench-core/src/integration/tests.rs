use super::*;
use crate::testing::{TestDir, TestKey, fake_build};

struct World {
    _t: TestDir,
    l: Layout,
    k: TestKey,
}

fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = t.layout();
    fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    fake_build(&l, "php-8.4.27-1-nts-Win32-vs17-x64", None);
    // The tools are optional: their variables only with them installed.
    crate::testing::fake_pnpm_install(&l, "12.0.0");
    std::fs::create_dir_all(l.composer_dir()).unwrap();
    std::fs::write(l.composer_dir().join("composer.phar"), "composer (fake)").unwrap();
    let k = TestKey::new(tag);
    k.set_system_path(r"C:\Windows\System32;C:\Windows", ValueKind::ExpandSz);
    World { _t: t, l, k }
}

#[test]
fn a_tool_that_is_not_installed_gets_no_variables() {
    let w = world("int-optional");
    std::fs::remove_dir_all(w.l.pnpm_dir()).unwrap();
    std::fs::remove_file(w.l.composer_dir().join("composer.phar")).unwrap();
    w.k.set_user_path("", ValueKind::Sz);
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(!plan.composer);
    assert!(plan.vars.is_empty(), "{:?}", plan.vars);
    let out = apply_integrate(&w.l, &plan, &IntegrateOptions::default()).unwrap();
    assert!(!out.composer_home_set && out.vars_set.is_empty());
    assert_eq!(env::read(&w.k.user(), COMPOSER_HOME).unwrap(), None);
    assert_eq!(env::read(&w.k.user(), "PNPM_HOME").unwrap(), None);
    assert!(
        plan_integrate(&w.l, &w.k.user(), &w.k.system())
            .unwrap()
            .is_noop()
    );
    let s = status(&w.l, &w.k.user()).unwrap();
    assert!(!s.items.iter().any(|i| i.name == COMPOSER_HOME));
}

fn ours(l: &Layout) -> Vec<String> {
    l.integration_entries()
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn backups(l: &Layout) -> usize {
    std::fs::read_dir(l.backup_dir())
        .map(|r| r.count())
        .unwrap_or(0)
}

#[test]
fn node_extra_ca_certs_follows_the_local_ca() {
    let w = world("int-nodeca");
    let ca = crate::web::ssl::ca_crt(&w.l);
    // No CA yet: the variable is not planned.
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(!plan.vars.iter().any(|v| v.name == NODE_EXTRA_CA_CERTS));

    std::fs::create_dir_all(ca.parent().unwrap()).unwrap();
    std::fs::write(&ca, "-----BEGIN CERTIFICATE-----\n").unwrap();
    // Someone else's value stays without confirmation.
    w.k.set_user_value(NODE_EXTRA_CA_CERTS, r"C:\other\ca.pem", ValueKind::Sz);
    integrate(&w, &IntegrateOptions::default());
    assert_eq!(
        env::read(&w.k.user(), NODE_EXTRA_CA_CERTS)
            .unwrap()
            .unwrap()
            .raw,
        r"C:\other\ca.pem"
    );
    integrate(
        &w,
        &IntegrateOptions {
            replace: vec!["node_extra_ca_certs".into()],
            ..Default::default()
        },
    );
    let v = env::read(&w.k.user(), NODE_EXTRA_CA_CERTS)
        .unwrap()
        .unwrap();
    assert_eq!(v.raw, ca.to_string_lossy());
    assert_eq!(v.kind, ValueKind::Sz);
    assert!(
        plan_integrate(&w.l, &w.k.user(), &w.k.system())
            .unwrap()
            .vars
            .iter()
            .any(|v| v.name == NODE_EXTRA_CA_CERTS && v.is_ours())
    );

    // Disconnecting takes ours out, even after the CA is gone.
    std::fs::remove_file(&ca).unwrap();
    let d = plan_disconnect(&w.l, &w.k.user()).unwrap();
    assert!(
        d.removed_vars()
            .iter()
            .any(|v| v.name == NODE_EXTRA_CA_CERTS)
    );
    apply_disconnect(&w.l, &d).unwrap();
    assert_eq!(env::read(&w.k.user(), NODE_EXTRA_CA_CERTS).unwrap(), None);
}

fn integrate(w: &World, opts: &IntegrateOptions) -> IntegrateOutcome {
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    apply_integrate(&w.l, &plan, opts).unwrap()
}

#[test]
fn empty_path_gets_everything_and_a_second_run_changes_nothing() {
    let w = world("int-empty");
    w.k.set_user_path("", ValueKind::Sz);
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert_eq!(plan.path.added, ours(&w.l));
    assert_eq!(plan.composer_home, ComposerHome::Missing);
    assert!(matches!(
        &plan.junction,
        JunctionPlan::Create { default, candidates }
            if default == "php-8.4.27-1-nts-Win32-vs17-x64" && candidates.len() == 2
    ));
    assert!(!plan.is_noop());

    let out = apply_integrate(&w.l, &plan, &IntegrateOptions::default()).unwrap();
    assert!(out.changed_environment());
    let path = env::read_path(&w.k.user()).unwrap();
    assert_eq!(path.raw, ours(&w.l).join(";"));
    assert_eq!(path.kind, ValueKind::Sz);
    let home = env::read(&w.k.user(), COMPOSER_HOME).unwrap().unwrap();
    assert_eq!(home.kind, ValueKind::Sz);
    assert!(is_our_composer_home(&w.l, &home));
    assert_eq!(
        junction::read(&w.l.current_link()).unwrap(),
        LinkState::Junction(w.l.php_dir().join("php-8.4.27-1-nts-Win32-vs17-x64"))
    );
    let b = backup::read_env_backup(out.backup.as_ref().unwrap()).unwrap();
    assert_eq!(b.values[0].1.as_ref().unwrap().raw, "");
    assert_eq!(b.values[1].1, None);

    // Second run: nothing to do, nothing written, no new backup.
    let again = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(again.is_noop());
    let out = apply_integrate(&w.l, &again, &IntegrateOptions::default()).unwrap();
    assert!(out.backup.is_none() && !out.changed_environment());
    assert!(out.junction_created.is_none());
    assert_eq!(backups(&w.l), 1);
    assert_eq!(env::read_path(&w.k.user()).unwrap(), path);
}

#[test]
fn disconnect_removes_only_what_integrate_added() {
    let w = world("int-disconnect");
    let rest = r"%USERPROFILE%\bin;;C:\Program Files\x\;C:\Users\x\AppData\Local\pnpm";
    w.k.set_user_path(rest, ValueKind::ExpandSz);
    let out = integrate(
        &w,
        &IntegrateOptions {
            version: Some("8.3".into()),
            ..Default::default()
        },
    );
    assert_eq!(
        out.junction_created.unwrap(),
        w.l.php_dir().join("php-8.3.36-1-nts-Win32-vs16-x64")
    );
    assert_eq!(
        env::read_path(&w.k.user()).unwrap().raw,
        format!("{};{rest}", ours(&w.l).join(";"))
    );
    assert!(status(&w.l, &w.k.user()).unwrap().can_disconnect);

    let plan = plan_disconnect(&w.l, &w.k.user()).unwrap();
    assert_eq!(plan.path.removed, ours(&w.l));
    assert!(plan.removes_composer_home());
    let out = apply_disconnect(&w.l, &plan).unwrap();
    assert!(out.composer_home_removed && out.backup.is_some());

    let path = env::read_path(&w.k.user()).unwrap();
    assert_eq!(path.raw, rest);
    assert_eq!(path.kind, ValueKind::ExpandSz);
    assert_eq!(env::read(&w.k.user(), COMPOSER_HOME).unwrap(), None);
    // The junction stays.
    assert!(matches!(
        junction::read(&w.l.current_link()).unwrap(),
        LinkState::Junction(_)
    ));
    // Nothing left: a second disconnect is a no-op.
    let again = plan_disconnect(&w.l, &w.k.user()).unwrap();
    assert!(again.is_noop());
    assert!(apply_disconnect(&w.l, &again).unwrap().backup.is_none());
    let s = status(&w.l, &w.k.user()).unwrap();
    assert!(s.can_integrate && !s.can_disconnect);
}

#[test]
fn another_composer_home_is_kept_without_confirmation() {
    let w = world("int-home");
    w.k.set_user_path(r"C:\a", ValueKind::Sz);
    w.k.set_user_value(
        COMPOSER_HOME,
        r"C:\Users\x\AppData\Roaming\Composer",
        ValueKind::Sz,
    );

    let out = integrate(&w, &IntegrateOptions::default());
    assert_eq!(
        out.composer_home_kept.as_deref(),
        Some(r"C:\Users\x\AppData\Roaming\Composer")
    );
    assert!(!out.composer_home_set);
    assert_eq!(
        env::read(&w.k.user(), COMPOSER_HOME).unwrap().unwrap().raw,
        r"C:\Users\x\AppData\Roaming\Composer"
    );
    // Still something to integrate: the other COMPOSER_HOME.
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(!plan.is_noop());
    assert!(matches!(plan.composer_home, ComposerHome::Other { .. }));
    // Disconnect does not remove a COMPOSER_HOME that is not ours.
    let d = plan_disconnect(&w.l, &w.k.user()).unwrap();
    assert!(!d.removes_composer_home());

    let out = apply_integrate(
        &w.l,
        &plan,
        &IntegrateOptions {
            replace_composer_home: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(out.composer_home_set && out.path_added.is_empty());
    let b = backup::read_env_backup(out.backup.as_ref().unwrap()).unwrap();
    assert_eq!(
        b.values[1].1.as_ref().unwrap().raw,
        r"C:\Users\x\AppData\Roaming\Composer"
    );
    assert!(
        plan_integrate(&w.l, &w.k.user(), &w.k.system())
            .unwrap()
            .is_noop()
    );
}

#[test]
fn refuses_changes_after_the_plan_and_hklm() {
    let w = world("int-race");
    w.k.set_user_path(r"C:\a", ValueKind::Sz);
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    w.k.set_user_path(r"C:\b", ValueKind::Sz);
    assert!(matches!(
        apply_integrate(&w.l, &plan, &IntegrateOptions::default()),
        Err(Error::PathChanged { .. })
    ));

    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    w.k.set_user_value(COMPOSER_HOME, r"C:\x", ValueKind::Sz);
    assert!(matches!(
        apply_integrate(&w.l, &plan, &IntegrateOptions::default()),
        Err(Error::EnvChanged { .. })
    ));
    // Nothing was written, no backup, no junction.
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, r"C:\b");
    assert_eq!(backups(&w.l), 0);
    assert_eq!(
        junction::read(&w.l.current_link()).unwrap(),
        LinkState::Missing
    );

    let mut hklm = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    hklm.path.key = EnvKey::system();
    assert!(matches!(
        apply_integrate(&w.l, &hklm, &IntegrateOptions::default()),
        Err(Error::SystemWriteForbidden { .. })
    ));
    let mut hklm = plan_disconnect(&w.l, &w.k.user()).unwrap();
    hklm.path.key = EnvKey::system();
    assert!(matches!(
        apply_disconnect(&w.l, &hklm),
        Err(Error::SystemWriteForbidden { .. })
    ));
}

#[test]
fn node_and_pnpm_entries_variables_and_junctions() {
    let w = world("int-node");
    // Today's PC: the PHP entries are there, pnpm points at %LOCALAPPDATA%.
    let php: Vec<String> = ours(&w.l)[..4].to_vec();
    let rest = r"C:\Users\x\AppData\Local\pnpm;C:\Users\x\bin";
    w.k.set_user_path(&format!("{};{rest}", php.join(";")), ValueKind::Sz);
    w.k.set_user_value(
        COMPOSER_HOME,
        &w.l.composer_home().to_string_lossy(),
        ValueKind::Sz,
    );
    w.k.set_user_value("PNPM_HOME", r"C:\Users\x\AppData\Local\pnpm", ValueKind::Sz);
    crate::platform::junction::switch(
        &w.l.current_link(),
        &w.l.php_dir().join("php-8.4.27-1-nts-Win32-vs17-x64"),
    )
    .unwrap();
    // Without Node or pnpm installed, their junctions are not needed.
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert_eq!(plan.node_junction, JunctionPlan::NoBuilds);
    let s = status(&w.l, &w.k.user()).unwrap();
    assert!(
        !s.items
            .iter()
            .any(|i| i.name.contains(r"bin\node\current (junction)"))
    );

    crate::testing::fake_node_install(&w.l, "24.22.3", &[]);
    crate::testing::fake_node_install(&w.l, "26.13.1", &[]);
    crate::testing::fake_pnpm_install(&w.l, "12.22.0");
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    // The new entries go at the start, in order; the others stay.
    assert_eq!(plan.path.added, ours(&w.l)[4..].to_vec());
    assert!(matches!(
        &plan.vars[0],
        VarPlan { name, state: VarState::Other { .. }, .. } if name == "PNPM_HOME"
    ));
    assert!(matches!(plan.vars[1].state, VarState::Missing));
    assert!(
        matches!(&plan.node_junction, JunctionPlan::Create { default, .. }
        if default == "node-v26.13.1-win-x64")
    );

    // Without confirmation, the other PNPM_HOME stays.
    let out = apply_integrate(
        &w.l,
        &plan,
        &IntegrateOptions {
            node_version: Some("24".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        out.vars_kept,
        [(
            "PNPM_HOME".to_string(),
            r"C:\Users\x\AppData\Local\pnpm".to_string()
        )]
    );
    assert_eq!(
        out.vars_set,
        ["pnpm_config_cache_dir", "pnpm_config_state_dir"]
    );
    assert_eq!(
        out.node_junction_created.unwrap(),
        w.l.node_dir().join("node-v24.22.3-win-x64")
    );
    assert!(out.pnpm_junction_created.is_some());
    let path = env::read_path(&w.k.user()).unwrap();
    assert_eq!(
        path.raw,
        format!("{};{};{rest}", ours(&w.l)[4..].join(";"), php.join(";"))
    );
    let b = backup::read_env_backup(out.backup.as_ref().unwrap()).unwrap();
    assert_eq!(b.values.len(), 5);

    // With confirmation, PNPM_HOME is replaced; then nothing is left.
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(!plan.is_noop());
    apply_integrate(
        &w.l,
        &plan,
        &IntegrateOptions {
            replace: vec!["pnpm_home".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        plan_integrate(&w.l, &w.k.user(), &w.k.system())
            .unwrap()
            .is_noop()
    );

    // Disconnect removes our variables and entries, and the rest stays.
    let d = plan_disconnect(&w.l, &w.k.user()).unwrap();
    assert_eq!(d.removed_vars().len(), 3);
    let out = apply_disconnect(&w.l, &d).unwrap();
    assert_eq!(out.vars_removed.len(), 3);
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, rest);
    assert_eq!(env::read(&w.k.user(), "PNPM_HOME").unwrap(), None);
}

#[test]
fn the_obsolete_pnpm_entry_is_replaced() {
    let w = world("int-obsolete");
    let old = w.l.pnpm_home().to_string_lossy().into_owned();
    let new = w.l.pnpm_global_bin().to_string_lossy().into_owned();
    let all = ours(&w.l);
    // This PC on 2026-11-20: the entries before the one that replaces it,
    // then the old one (and the entries of the later phases, so nothing else
    // is added). The position is looked up: new entries shift it.
    let at = all.iter().position(|p| *p == new).unwrap();
    let (before, after) = (all[..at].join(";"), all[at + 1..].join(";"));
    w.k.set_user_path(&format!(r"{before};{old};{after};C:\a"), ValueKind::Sz);
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert_eq!(plan.path.replaced, [(old.clone(), new.clone())]);
    assert!(plan.path.added.is_empty(), "replaced in place, not added");
    let out = apply_integrate(&w.l, &plan, &IntegrateOptions::default()).unwrap();
    assert_eq!(out.path_replaced.len(), 1);
    assert_eq!(
        env::read_path(&w.k.user()).unwrap().raw,
        format!(r"{before};{new};{after};C:\a")
    );
    // Disconnect removes an obsolete entry too.
    w.k.set_user_path(&format!(r"{old};C:\a"), ValueKind::Sz);
    let d = plan_disconnect(&w.l, &w.k.user()).unwrap();
    assert_eq!(d.path.removed, [old]);
}

#[test]
fn a_variable_in_the_old_place_is_moved_without_confirmation() {
    let w = world("int-oldvar");
    let old = w.l.data_dir().join("pnpm-cache");
    let new = w.l.pnpm_cache().to_string_lossy().into_owned();
    w.k.set_user_value(
        "pnpm_config_cache_dir",
        &old.to_string_lossy(),
        ValueKind::Sz,
    );
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    let v = plan
        .vars
        .iter()
        .find(|v| v.name == "pnpm_config_cache_dir")
        .unwrap();
    assert!(matches!(v.state, VarState::Obsolete { .. }));
    assert!(!v.is_ours() && v.is_workbench());
    let out = apply_integrate(&w.l, &plan, &IntegrateOptions::default()).unwrap();
    assert!(out.vars_kept.is_empty());
    assert!(out.vars_set.iter().any(|n| n == "pnpm_config_cache_dir"));
    assert_eq!(
        env::read(&w.k.user(), "pnpm_config_cache_dir")
            .unwrap()
            .unwrap()
            .raw,
        new
    );
    // Disconnecting takes the old value out too; another value stays.
    w.k.set_user_value(
        "pnpm_config_cache_dir",
        &old.to_string_lossy(),
        ValueKind::Sz,
    );
    w.k.set_user_value("pnpm_config_state_dir", r"C:\elsewhere", ValueKind::Sz);
    let d = plan_disconnect(&w.l, &w.k.user()).unwrap();
    let removed: Vec<&str> = d.removed_vars().iter().map(|v| v.name.as_str()).collect();
    assert!(removed.contains(&"pnpm_config_cache_dir"));
    assert!(!removed.contains(&"pnpm_config_state_dir"));
}

#[test]
fn missing_path_value_is_created_as_expand_sz() {
    let w = world("int-nopath");
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(!plan.path_exists);
    let out = apply_integrate(&w.l, &plan, &IntegrateOptions::default()).unwrap();
    let path = env::read_path(&w.k.user()).unwrap();
    assert_eq!(path.kind, ValueKind::ExpandSz);
    assert_eq!(path.raw, ours(&w.l).join(";"));
    let b = backup::read_env_backup(out.backup.as_ref().unwrap()).unwrap();
    assert_eq!(b.values[0].1, None);
}

#[test]
fn system_path_php_is_reported_and_unknown_version_writes_nothing() {
    let w = world("int-system");
    w.k.set_user_path(r"C:\a", ValueKind::Sz);
    w.k.set_system_path(
        &format!(
            r"C:\Windows;{}",
            w.l.php_dir()
                .join("php-8.3.36-1-nts-Win32-vs16-x64")
                .display()
        ),
        ValueKind::Sz,
    );
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert_eq!(plan.system_path.len(), 1);
    assert_eq!(plan.system_path[0].kind, ConflictKind::Php);
    assert!(
        plan.system_path[0]
            .entry
            .ends_with("php-8.3.36-1-nts-Win32-vs16-x64")
    );

    assert!(matches!(
        apply_integrate(
            &w.l,
            &plan,
            &IntegrateOptions {
                version: Some("7.4".into()),
                ..Default::default()
            }
        ),
        Err(Error::VersionNotFound { .. })
    ));
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, r"C:\a");
    assert_eq!(backups(&w.l), 0);
}

#[test]
fn yarn_junction_and_launchers_with_integrate_and_disconnect() {
    let w = world("int-yarn");
    let rest = r"C:\Users\x\bin";
    w.k.set_user_path(rest, ValueKind::Sz);
    // Without Yarn: no junction, no launchers (bin\yarn stays in the PATH
    // plan, like bin\pnpm\current).
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert_eq!(plan.yarn_junction, JunctionPlan::NoBuilds);
    assert!(!plan.yarn_launchers);
    assert!(
        plan.path
            .added
            .contains(&w.l.yarn_dir().to_string_lossy().into_owned())
    );
    assert!(
        plan.path
            .added
            .contains(&w.l.yarn_global_bin().to_string_lossy().into_owned())
    );

    crate::testing::fake_yarn_install(&w.l, "1.22.22");
    crate::testing::fake_yarn_install(&w.l, "4.19.0");
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(plan.yarn_launchers);
    assert!(
        matches!(&plan.yarn_junction, JunctionPlan::Create { default, .. } if default == "yarn-4.19.0")
    );
    let out = apply_integrate(
        &w.l,
        &plan,
        &IntegrateOptions {
            yarn_version: Some("1".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        out.yarn_junction_created.unwrap(),
        w.l.yarn_dir().join("yarn-1.22.22")
    );
    assert_eq!(
        out.yarn_launchers_written,
        ["yarn.cmd", "yarnpkg.cmd", "yarn"]
    );
    // No YARN_* in the user environment: they are set per run by the launcher.
    for v in ["YARN_CACHE_FOLDER", "YARN_GLOBAL_FOLDER", "YARN_PREFIX"] {
        assert_eq!(env::read(&w.k.user(), v).unwrap(), None);
    }
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(!plan.yarn_launchers);
    assert!(!matches!(plan.yarn_junction, JunctionPlan::Create { .. }));

    // Disconnect takes the entries away; the versions and launchers stay.
    let d = plan_disconnect(&w.l, &w.k.user()).unwrap();
    apply_disconnect(&w.l, &d).unwrap();
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, rest);
    assert!(w.l.yarn_dir().join("yarn.cmd").is_file());
}

/// A managed CLI (phase 25): its PATH entry and its variables only while it
/// is installed; `disconnect` takes them out even after it is gone, and a
/// removal takes only the variables that have the Workbench value.
#[test]
fn a_managed_cli_gets_its_entry_and_variables_only_while_installed() {
    const VAR: &str = "GH_NO_UPDATE_NOTIFIER";
    let w = world("int-cli");
    w.k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    let gh = crate::clis::find("gh").unwrap();
    let entry = crate::clis::path_entry(&w.l, gh)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let has_var = |vars: &[VarPlan]| vars.iter().any(|v| v.name == VAR);

    // Not installed: nothing of it.
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert!(!plan.path.added.contains(&entry));
    assert!(!has_var(&plan.vars));
    let s = status(&w.l, &w.k.user()).unwrap();
    assert!(!s.items.iter().any(|i| i.name == entry));

    // Installed: the entry, after the ones of Workbench, and the variable.
    crate::testing::fake_cli_install(&w.l, "gh", "2.108.0");
    let plan = plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    assert_eq!(plan.path.added.last(), Some(&entry));
    assert!(has_var(&plan.vars));
    apply_integrate(&w.l, &plan, &IntegrateOptions::default()).unwrap();
    assert!(
        env::read_path(&w.k.user())
            .unwrap()
            .entries()
            .contains(&entry)
    );
    assert_eq!(env::read(&w.k.user(), VAR).unwrap().unwrap().raw, "1");
    let s = status(&w.l, &w.k.user()).unwrap();
    assert!(s.items.iter().any(|i| i.name == entry && i.present));
    assert_eq!(
        cli_vars(&w.l, gh, &w.k.user()).unwrap(),
        vec![VAR.to_string()]
    );

    // A value of the person is not the Workbench's: it stays on a removal.
    w.k.set_user_value(VAR, "0", ValueKind::Sz);
    assert!(cli_vars(&w.l, gh, &w.k.user()).unwrap().is_empty());
    w.k.set_user_value(VAR, "1", ValueKind::Sz);
    let before = backups(&w.l);
    remove_cli_vars(&w.l, &w.k.user(), &[VAR.to_string()]).unwrap();
    assert_eq!(env::read(&w.k.user(), VAR).unwrap(), None);
    assert_eq!(backups(&w.l), before + 1, "a backup before");
    remove_cli_vars(&w.l, &w.k.user(), &[]).unwrap();
    assert_eq!(backups(&w.l), before + 1, "nothing to remove, no backup");

    // Gone (the folder and the junction): `integrate` no longer adds it, and
    // `disconnect` still takes the entry and the variable out.
    w.k.set_user_value(VAR, "1", ValueKind::Sz);
    let bin = crate::clis::install::bin_dir(&w.l, "gh");
    std::fs::remove_dir(crate::clis::install::current_link(&w.l, "gh")).unwrap();
    std::fs::remove_dir_all(&bin).unwrap();
    let s = status(&w.l, &w.k.user()).unwrap();
    assert!(!s.items.iter().any(|i| i.name == entry));
    let plan = plan_disconnect(&w.l, &w.k.user()).unwrap();
    assert!(plan.path.removed.contains(&entry));
    assert!(plan.vars.iter().any(|v| v.name == VAR && v.is_workbench()));
    apply_disconnect(&w.l, &plan).unwrap();
    assert!(
        !env::read_path(&w.k.user())
            .unwrap()
            .entries()
            .contains(&entry)
    );
    assert_eq!(env::read(&w.k.user(), VAR).unwrap(), None);
}
