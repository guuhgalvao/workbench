//! `Workbench.exe`: resident in the tray with a native menu. No window at
//! start; "Abrir Workbench" creates the React window and closing destroys it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accent;
mod actions;
mod admin;
mod cleanup;
mod clipboard;
mod clis;
mod commands;
mod databases;
mod dialog;
mod dns;
mod features;
mod firstrun;
mod gituser;
mod i18n;
mod instance;
mod jobs;
mod newproject;
mod picker;
mod postgres;
mod profile;
mod projects;
mod selfupdate;
mod services;
mod session;
mod setup;
mod share;
mod shell;
mod sqlite;
mod state;
mod tools;
mod transfer;
mod tray;
mod versions;
mod watch;
mod web;
mod window;

use tauri::{Manager, RunEvent};

fn main() {
    // The elevated side (phase 23): no tray, no window, and before the
    // single instance plugin, which would hand it over to the running app.
    let args = state::split_flags(std::env::args());
    if args.get(1).map(String::as_str) == Some(workbench_core::admin::ARG_ADMIN) {
        std::process::exit(workbench_core::admin::elevated_main(&args[2..]));
    }
    workbench_core::admin::remember_own_exe();
    // The guardian of an update (phase 24): the copy of the Workbench in use
    // that swaps the files after the tray exits. No tray either.
    if args.get(1).map(String::as_str) == Some(workbench_core::selfupdate::ARG_GUARD) {
        std::process::exit(selfupdate::guard(&args[2..]));
    }
    // A loose executable asks where the root is, before anything is written.
    if firstrun::run(&args) {
        return;
    }
    let state = match state::AppState::from_args(args.iter().cloned()) {
        Ok(s) => s,
        Err(e) => {
            dialog::error(&i18n::t().window.title, &i18n::t().main.bad_args, &e);
            return;
        }
    };
    // The language of the tray and of the dialogs (phase 17), before any.
    i18n::set(
        &workbench_core::appsettings::load(&state.layout)
            .map(|s| s.language)
            .unwrap_or_else(|_| workbench_core::appsettings::SYSTEM_LANGUAGE.to_string()),
    );
    // An update under way or cut (phase 24): the guardian has the word.
    match selfupdate::on_start(&state.layout) {
        Some(how) => *state::lock(&state.startup) = Some(how),
        None => return,
    }
    // The folders of the app (`app_data_dir` and the like) live in the root,
    // wherever it is: the place is not written in `tauri.conf.json`.
    let data_app = state.layout.root.join(r"data\app");
    let mut context = tauri::generate_context!();
    context.config_mut().app.app_directories_override =
        Some(tauri::utils::config::AppDirectoriesOverride::Root(data_app));
    let app = tauri::Builder::default()
        // Must be the first plugin: a second copy hands over to this one
        // (`instance`), then exits.
        .plugin(tauri_plugin_single_instance::init(instance::second))
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::use_version,
            commands::doctor,
            commands::get_conflicts,
            commands::get_build_details,
            commands::open_folder,
            commands::edit_ini,
            commands::open_terminal,
            commands::plan_fix,
            commands::apply_fix,
            commands::get_root,
            commands::get_autostart,
            commands::set_autostart,
            commands::get_app_info,
            commands::get_accent,
            selfupdate::get_self_update,
            selfupdate::check_self_update,
            selfupdate::set_self_update_settings,
            selfupdate::dismiss_self_update,
            selfupdate::plan_self_update,
            selfupdate::apply_self_update,
            selfupdate::rollback_self_update,
            commands::window_ready,
            commands::show_window,
            setup::get_setup,
            setup::plan_setup,
            setup::start_setup,
            setup::new_setup_password,
            setup::finish_setup,
            setup::discard_setup,
            transfer::get_export,
            transfer::save_export,
            transfer::pick_import_file,
            transfer::plan_import,
            transfer::start_import,
            admin::plan_admin,
            admin::apply_admin,
            versions::get_catalog,
            versions::get_jobs,
            versions::install_version,
            versions::cancel_job,
            versions::retry_job,
            versions::dismiss_job,
            versions::plan_update,
            versions::apply_update,
            versions::plan_remove,
            versions::apply_remove,
            versions::get_extensions,
            versions::plan_ini_edit,
            versions::apply_ini_edit,
            profile::get_profile,
            profile::check_profile_draft,
            profile::plan_profile_save,
            profile::apply_profile_save,
            profile::plan_profile_apply_all,
            profile::plan_promote,
            profile::apply_profile_apply_all,
            profile::plan_migration,
            profile::apply_migration,
            profile::get_app_settings,
            profile::set_app_settings,
            profile::set_language,
            profile::set_theme,
            profile::set_dashboard,
            features::get_features,
            features::set_feature,
            clis::get_clis,
            clis::get_cli_account,
            clis::get_cli_catalog,
            clis::get_cli_latest,
            clis::get_docker,
            clis::install_cli,
            clis::update_cli,
            clis::plan_cli_remove,
            clis::apply_cli_remove,
            clis::open_cli_link,
            clis::open_cli_folder,
            clis::plan_cli_unpath,
            clis::apply_cli_unpath,
            clis::open_apps_settings,
            profile::set_package_manager,
            tools::get_tool_catalog,
            tools::use_tool_version,
            tools::install_tool_version,
            tools::plan_tool_update,
            tools::apply_tool_update,
            tools::plan_tool_remove,
            tools::apply_tool_remove,
            tools::delete_package,
            tools::open_tool_folder,
            tools::get_tool_paths,
            tools::get_java_env,
            tools::get_composer_info,
            shell::get_shell_hook,
            shell::plan_shell_hook,
            shell::apply_shell_hook,
            gituser::get_git_user,
            gituser::plan_git_config,
            gituser::plan_git_ignore,
            gituser::plan_git_repair,
            gituser::apply_git_plan,
            gituser::cancel_git_plan,
            gituser::git_ssh_new,
            gituser::git_ssh_add,
            gituser::copy_git_public_key,
            gituser::open_ssh_folder,
            tools::python_venvs_using,
            tools::open_tool_terminal,
            tools::pick_project,
            tools::yarn_which,
            tools::detect_project,
            tools::open_project_terminal,
            services::get_services,
            web::get_web,
            share::get_shares,
            share::start_share,
            share::stop_share,
            share::copy_text,
            share::open_share,
            newproject::plan_new_project,
            newproject::start_new_project,
            newproject::resume_new_project,
            newproject::discard_new_project,
            newproject::get_new_projects,
            projects::get_projects,
            projects::open_project_folder,
            projects::open_project_code,
            projects::set_project_node,
            projects::run_project_dev,
            projects::run_project_compose,
            projects::plan_project_pin,
            projects::apply_project_pin,
            projects::plan_project_delete,
            projects::start_project_delete,
            web::get_site_icons,
            web::plan_site_change,
            web::apply_site_change,
            web::web_reload,
            web::test_nginx,
            web::check_sites,
            web::ssl_init,
            web::ssl_trust,
            web::ssl_renew,
            web::write_ca_bundle,
            web::open_site,
            web::open_site_folder,
            web::open_site_terminal,
            web::open_nginx_file,
            services::start_service,
            services::stop_service,
            services::restart_service,
            services::start_all_services,
            services::stop_all_services,
            services::get_service_log,
            services::open_service_log,
            services::set_service_autostart,
            services::get_mysql_info,
            services::plan_mysql_migrate,
            services::apply_mysql_migrate,
            services::apply_mysql_init,
            services::mysql_backup,
            services::mysql_compare,
            services::mysql_remember_password,
            services::mysql_forget_password,
            services::mysql_set_root_password,
            services::open_mysql_terminal,
            services::open_mysql_config,
            services::get_mail_info,
            services::get_mail_counter,
            services::open_mailbox,
            dns::get_dns,
            dns::set_dns_enabled,
            dns::test_dns_name,
            cleanup::get_cleanup,
            cleanup::start_clean_scan,
            cleanup::apply_clean,
            cleanup::set_cleanup_settings,
            cleanup::open_cleanup_folder,
            postgres::get_postgres_info,
            postgres::apply_postgres_init,
            postgres::set_postgres_port,
            postgres::install_postgis,
            postgres::postgres_remember_password,
            postgres::postgres_forget_password,
            postgres::set_postgres_password,
            postgres::postgres_backup,
            postgres::open_postgres_terminal,
            postgres::open_postgres_backups,
            databases::get_databases,
            databases::unlock_databases,
            databases::plan_create_db,
            databases::apply_create_db,
            databases::start_db_import,
            databases::start_db_export,
            databases::start_db_backup,
            databases::start_db_wipe,
            sqlite::get_sqlite_files,
            sqlite::open_sqlite_backups,
            sqlite::pick_sqlite_sql_file,
            sqlite::start_sqlite_backup,
            sqlite::start_sqlite_export,
            sqlite::start_sqlite_import,
            sqlite::start_sqlite_wipe,
            databases::set_db_user_per_database,
            databases::get_db_user_password,
            databases::reset_db_user_password,
            databases::grant_db_user_all,
            databases::drop_db_user,
            databases::pick_sql_file,
            databases::pick_export_file,
            databases::check_project_connections,
            databases::open_db_backups,
            databases::open_file_folder
        ])
        .setup(|app| {
            tray::create(app.handle())?;
            watch::start(app.handle());
            accent::watch(app.handle());
            jobs::start(app.handle());
            services::start(app.handle());
            dns::start(app.handle());
            session::start(app.handle());
            selfupdate::watch(app.handle());
            tray::refresh(app.handle());
            let state = app.state::<state::AppState>();
            actions::set_fresh_environment(!state.is_test());
            // A real root from before `data\root.json`: written when it is the
            // integrated one.
            if state.layout.is_real() {
                let _ = workbench_core::integration::root_repair::record_if_integrated(
                    &state.layout,
                    &state.user,
                );
            }
            // "Iniciar com o Windows" written before `--tray`: add it, so the
            // logon keeps starting in the tray.
            let _ = workbench_core::platform::autostart::upgrade(
                &state.run,
                &state.layout.workbench_exe(),
            );
            // Opened by the user: the window too. With Windows (or by `wb`):
            // the tray only.
            if !state.start_in_tray {
                // A root that was never configured opens on the assistant.
                if workbench_core::setup::needed(&state.layout) {
                    *state::lock(&state.start_page) = Some("setup".into());
                }
                window::open(app.handle());
            }
            Ok(())
        })
        .build(context);
    let app = match app {
        Ok(a) => a,
        Err(e) => {
            dialog::error(
                &i18n::t().window.title,
                &i18n::t().main.start_failed,
                &e.to_string(),
            );
            return;
        }
    };
    app.run(|app, event| match event {
        // Closing the last window asks to exit with no code: stay in the
        // tray. "Sair" calls app.exit(0), which has a code and goes through.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        // The caches of WebView2 marked on the Cleanup screen.
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } if label == window::LABEL => cleanup::window_closed(app),
        RunEvent::Exit => instance::relaunch(app),
        _ => {}
    });
}
