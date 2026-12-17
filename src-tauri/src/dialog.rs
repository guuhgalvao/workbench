//! Native Windows task dialogs (no WebView): the confirmations of
//! "Integrar a este PC" / "Desconectar deste PC" and error messages.
//!
//! Every dialog runs on its own thread, so the tray keeps working while it
//! is open. All the `unsafe` of the app lives in [`show`].

use std::path::Path;
use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager};
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOG_COMMON_BUTTON_FLAGS, TASKDIALOGCONFIG, TD_ERROR_ICON,
    TD_INFORMATION_ICON, TD_WARNING_ICON, TDCBF_CANCEL_BUTTON, TDCBF_OK_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_SIZE_TO_CONTENT, TaskDialogIndirect,
};
use windows::Win32::UI::WindowsAndMessaging::IDCANCEL;
use windows::core::{BOOL, PCWSTR};
use workbench_core::doctor::SYSTEM_PATH_SCRIPT;
use workbench_core::integration::ConflictKind;
use workbench_core::integration::{
    self, ComposerHome, DisconnectPlan, IntegrateOptions, IntegratePlan, JunctionPlan, VarState,
};
use workbench_core::platform::env::ValueKind;
use workbench_core::platform::winapi;

use crate::i18n::t;
use crate::state::{AppState, lock};
use crate::tr;
use crate::tray;

#[derive(Clone, Copy)]
pub enum Icon {
    Info,
    Warning,
    Error,
}

/// What a dialog shows.
struct Spec<'a> {
    title: &'a str,
    instruction: &'a str,
    content: &'a str,
    icon: Icon,
    /// Text of the confirm button; `None` shows only "OK".
    confirm: Option<&'a str>,
    radios: &'a [String],
    default_radio: usize,
    verification: Option<&'a str>,
    /// The label of the button that dismisses, in place of "Cancel".
    cancel: Option<&'a str>,
}

/// What the user answered.
struct Answer {
    confirmed: bool,
    radio: usize,
    verified: bool,
}

const CONFIRM_ID: i32 = 100;
const RADIO_BASE: i32 = 200;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Shows a task dialog and waits for the answer. Blocks the calling thread.
fn show(spec: &Spec) -> windows::core::Result<Answer> {
    let title = wide(spec.title);
    let instruction = wide(spec.instruction);
    let content = wide(spec.content);
    let confirm = spec.confirm.map(wide);
    let verification = spec.verification.map(wide);
    let radio_texts: Vec<Vec<u16>> = spec.radios.iter().map(|r| wide(r)).collect();
    let radios: Vec<TASKDIALOG_BUTTON> = radio_texts
        .iter()
        .enumerate()
        .map(|(i, t)| TASKDIALOG_BUTTON {
            nButtonID: RADIO_BASE + i as i32,
            pszButtonText: PCWSTR(t.as_ptr()),
        })
        .collect();
    let cancel = spec.cancel.map(wide);
    let buttons: Vec<TASKDIALOG_BUTTON> = confirm
        .iter()
        .map(|t| (CONFIRM_ID, t))
        .chain(cancel.iter().map(|t| (IDCANCEL.0, t)))
        .map(|(id, t)| TASKDIALOG_BUTTON {
            nButtonID: id,
            pszButtonText: PCWSTR(t.as_ptr()),
        })
        .collect();
    let common: TASKDIALOG_COMMON_BUTTON_FLAGS = if cancel.is_some() {
        Default::default()
    } else if spec.confirm.is_some() {
        TDCBF_CANCEL_BUTTON
    } else {
        TDCBF_OK_BUTTON
    };
    let mut cfg = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
        dwCommonButtons: common,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(instruction.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: if buttons.is_empty() {
            std::ptr::null()
        } else {
            buttons.as_ptr()
        },
        // Cancel is the default: confirming takes a deliberate click.
        nDefaultButton: if spec.confirm.is_some() { 2 } else { 1 },
        cRadioButtons: radios.len() as u32,
        pRadioButtons: if radios.is_empty() {
            std::ptr::null()
        } else {
            radios.as_ptr()
        },
        nDefaultRadioButton: RADIO_BASE + spec.default_radio as i32,
        pszVerificationText: verification
            .as_ref()
            .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        ..Default::default()
    };
    cfg.Anonymous1.pszMainIcon = match spec.icon {
        Icon::Info => TD_INFORMATION_ICON,
        Icon::Warning => TD_WARNING_ICON,
        Icon::Error => TD_ERROR_ICON,
    };
    let mut button = 0i32;
    let mut radio = 0i32;
    let mut verified = BOOL(0);
    // SAFETY: every pointer in `cfg` points into the vectors above, which
    // outlive the call; the out pointers are valid locals.
    unsafe {
        TaskDialogIndirect(
            &cfg,
            Some(&mut button),
            Some(&mut radio),
            Some(&mut verified),
        )?;
    }
    Ok(Answer {
        confirmed: button == CONFIRM_ID,
        radio: (radio - RADIO_BASE).max(0) as usize,
        verified: verified.as_bool(),
    })
}

/// The question of a loose `Workbench.exe`: the index of the choice, or
/// `None` when cancelled. Blocks the calling thread.
pub fn choose_root(radios: &[String]) -> Option<usize> {
    let texts = &t().first_run;
    let answer = show(&Spec {
        title: &t().window.title,
        instruction: &texts.instruction,
        content: &texts.content,
        icon: Icon::Info,
        confirm: Some(&texts.go),
        radios,
        default_radio: 0,
        verification: None,
        cancel: None,
    });
    answer.ok().filter(|a| a.confirmed).map(|a| a.radio)
}

fn message(title: &str, instruction: &str, content: &str, icon: Icon) {
    let _ = show(&Spec {
        title,
        instruction,
        content,
        icon,
        confirm: None,
        radios: &[],
        default_radio: 0,
        verification: None,
        cancel: None,
    });
}

/// Shows an error and waits for OK (blocks the calling thread).
pub fn error(title: &str, instruction: &str, detail: &str) {
    message(title, instruction, detail, Icon::Error);
}

/// Shows information and waits for OK (blocks the calling thread).
pub fn info(title: &str, instruction: &str, detail: &str) {
    message(title, instruction, detail, Icon::Info);
}

/// Shows an error on its own thread.
pub fn error_async(title: &str, instruction: &str, detail: &str) {
    let (t, i, d) = (
        title.to_string(),
        instruction.to_string(),
        detail.to_string(),
    );
    std::thread::spawn(move || message(&t, &i, &d, Icon::Error));
}

/// Runs `f` on a dialog thread, unless another confirmation is open.
fn on_dialog_thread(app: &AppHandle, f: fn(&AppHandle)) {
    let state = app.state::<AppState>();
    if state.dialog_open.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        f(&app);
        app.state::<AppState>()
            .dialog_open
            .store(false, Ordering::SeqCst);
        tray::refresh(&app);
    });
}

/// "Sair" while a download or an install runs, or a service runs: one
/// confirmation; the queue is cancelled, the services stop cleanly (MySQL
/// through its shutdown event) and, if one does not stop in time, a second
/// dialog asks whether to end it.
pub fn quit_while_busy(app: &AppHandle) {
    on_dialog_thread(app, confirm_quit);
}

/// "Atualizar para …" in the tray menu (phase 24).
pub fn self_update(app: &AppHandle) {
    on_dialog_thread(app, |app| {
        let Some(version) = crate::selfupdate::available(&app.state::<AppState>()) else {
            return;
        };
        let answer = show(&Spec {
            title: &t().window.title,
            instruction: &tr!(t().update.title, version = version),
            content: &t().update.content,
            icon: Icon::Info,
            confirm: Some(&t().update.confirm),
            radios: &[],
            default_radio: 0,
            verification: None,
            cancel: None,
        });
        if answer.is_ok_and(|a| a.confirmed) {
            crate::selfupdate::start_from_tray(app, &version);
        }
    });
}

/// Another root was opened while this one runs (phase 23): one at a time.
pub fn other_root(app: &AppHandle) {
    on_dialog_thread(app, |app| {
        let state = app.state::<AppState>();
        let Some(other) = lock(&state.relaunch).as_ref().map(|r| r.root.clone()) else {
            return;
        };
        let this = state.layout.root.display().to_string();
        let other = other.display().to_string();
        let answer = show(&Spec {
            title: &t().window.title,
            instruction: &tr!(t().roots.title, other = other),
            content: &tr!(t().roots.content, this = this),
            icon: Icon::Info,
            confirm: Some(&tr!(t().roots.switch, other = other)),
            radios: &[],
            default_radio: 0,
            verification: None,
            cancel: Some(&tr!(t().roots.keep, this = this)),
        });
        if !answer.is_ok_and(|a| a.confirmed) {
            lock(&state.relaunch).take();
            return;
        }
        // The same way out as "Sair": the queue and the services stop first.
        let busy = state.jobs.busy()
            || state
                .supervisor
                .get()
                .is_some_and(|s| !s.active().is_empty());
        if busy {
            confirm_quit(app);
        } else {
            app.exit(0);
        }
    });
}

fn confirm_quit(app: &AppHandle) {
    let state = app.state::<AppState>();
    let sup = state.supervisor.get().cloned();
    let running: Vec<String> = sup
        .as_ref()
        .map(|s| {
            s.status()
                .into_iter()
                .filter(|x| x.state.is_active())
                .map(|x| x.label)
                .collect()
        })
        .unwrap_or_default();
    let mut content = String::new();
    if state.jobs.busy() {
        let what = state
            .jobs
            .running_text()
            .unwrap_or_else(|| t().quit.queue_default.clone());
        content.push_str(&tr!(t().quit.queue, what = what));
        content.push_str("\n\n");
    }
    if !running.is_empty() {
        content.push_str(&tr!(t().quit.running, services = running.join(", ")));
    }
    let answer = show(&Spec {
        title: &t().window.title,
        instruction: if running.is_empty() {
            &t().quit.title
        } else {
            &t().quit.title_services
        },
        content: content.trim_end(),
        icon: Icon::Warning,
        confirm: Some(if running.is_empty() {
            &t().quit.confirm
        } else {
            &t().quit.confirm_services
        }),
        radios: &[],
        default_radio: 0,
        verification: None,
        cancel: None,
    });
    if !answer.is_ok_and(|a| a.confirmed) {
        return;
    }
    state.jobs.cancel_all();
    state.jobs.wait_idle(std::time::Duration::from_secs(15));
    if let Some(s) = &sup {
        let left = s.stop_all_clean(std::time::Duration::from_secs(60));
        if !left.is_empty() {
            let force = show(&Spec {
                title: &t().window.title,
                instruction: &t().quit.late_title,
                content: &tr!(t().quit.late, services = left.join(", ")),
                icon: Icon::Warning,
                confirm: Some(&t().quit.late_confirm),
                radios: &[],
                default_radio: 0,
                verification: None,
                cancel: None,
            });
            if !force.is_ok_and(|a| a.confirmed) {
                return;
            }
            for k in &left {
                let _ = s.kill(k);
            }
        }
    }
    app.exit(0);
}

fn kind_text(exists: bool, kind: ValueKind) -> String {
    if exists {
        tr!(t().integrate.kind_kept, kind = kind)
    } else {
        t().integrate.kind_new.clone()
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

fn system_path_text(plan: &IntegratePlan) -> String {
    if plan.system_path.is_empty() {
        return String::new();
    }
    let mut s = format!("\n\n{}\n", t().integrate.system_path);
    for c in &plan.system_path {
        let what = match c.kind {
            ConflictKind::Php => &t().integrate.conflict_php,
            ConflictKind::Composer => &t().integrate.conflict_composer,
            ConflictKind::Node => &t().integrate.conflict_node,
            ConflictKind::Git => &t().integrate.conflict_git,
            ConflictKind::Yarn => &t().integrate.conflict_yarn,
            ConflictKind::Java => &t().integrate.conflict_java,
        };
        s.push_str(&format!("  • {} — {what}\n", c.entry));
    }
    let node = plan
        .system_path
        .iter()
        .any(|c| matches!(c.kind, ConflictKind::Node));
    let git = plan
        .system_path
        .iter()
        .any(|c| matches!(c.kind, ConflictKind::Git));
    let php = plan
        .system_path
        .iter()
        .any(|c| matches!(c.kind, ConflictKind::Php | ConflictKind::Composer));
    if php {
        s.push_str(&tr!(t().integrate.remove_php, script = SYSTEM_PATH_SCRIPT));
        s.push('\n');
    }
    if git {
        s.push_str(&tr!(
            t().integrate.remove_git,
            script = workbench_core::tools::git::SYSTEM_SCRIPT
        ));
        s.push('\n');
    }
    if plan
        .system_path
        .iter()
        .any(|c| matches!(c.kind, ConflictKind::Yarn))
    {
        s.push_str(&tr!(
            t().integrate.remove_yarn,
            script = workbench_core::tools::yarn::SYSTEM_SCRIPT
        ));
        s.push('\n');
    }
    if plan
        .system_path
        .iter()
        .any(|c| matches!(c.kind, ConflictKind::Java))
    {
        s.push_str(&tr!(
            t().integrate.remove_java,
            script = workbench_core::tools::java::SYSTEM_SCRIPT
        ));
        s.push('\n');
    }
    if node {
        s.push_str(&tr!(
            t().integrate.remove_nvm,
            script = workbench_core::tools::nvm::SYSTEM_SCRIPT
        ));
        s.push('\n');
    }
    s
}

fn integrate_text(state: &AppState, plan: &IntegratePlan) -> String {
    let mut s = String::new();
    if plan.path.is_noop() {
        s.push_str(&t().integrate.path_ok);
        s.push('\n');
    } else {
        s.push_str(&tr!(
            t().integrate.path_add,
            kind = kind_text(plan.path_exists, plan.path.current.kind)
        ));
        s.push('\n');
        for e in &plan.path.added {
            s.push_str(&format!("  + {e}\n"));
        }
        for (old, new) in &plan.path.replaced {
            s.push_str(&format!(
                "  {}\n",
                tr!(t().integrate.path_replace, old = old, new = new)
            ));
        }
    }
    let want = state.layout.composer_home();
    let want = want.display();
    let line = match &plan.composer_home {
        ComposerHome::Missing => tr!(t().integrate.composer_set, path = want),
        ComposerHome::Ours { .. } => tr!(t().integrate.composer_ours, path = want),
        ComposerHome::Other { value } => {
            tr!(t().integrate.composer_other, value = value.raw, path = want)
        }
    };
    s.push('\n');
    if plan.composer {
        s.push_str(&format!("{line}\n"));
    }
    for v in &plan.vars {
        let line = match &v.state {
            VarState::Missing => tr!(t().integrate.var_set, name = v.name, value = v.ours),
            VarState::Ours { .. } => tr!(t().integrate.var_ours, name = v.name, value = v.ours),
            VarState::Obsolete { value } => tr!(
                t().integrate.var_obsolete,
                name = v.name,
                old = value.raw,
                value = v.ours
            ),
            VarState::Other { value } => tr!(
                t().integrate.var_other,
                name = v.name,
                old = value.raw,
                value = v.ours
            ),
        };
        s.push_str(&line);
        s.push('\n');
    }
    for (link, j) in [
        (state.layout.node_current_link(), &plan.node_junction),
        (state.layout.pnpm_current_link(), &plan.pnpm_junction),
        (state.layout.python_current_link(), &plan.python_junction),
        (state.layout.uv_current_link(), &plan.uv_junction),
        (
            workbench_core::tools::Tool::Composer.current_link(&state.layout),
            &plan.composer_junction,
        ),
        (
            workbench_core::tools::Tool::Git.current_link(&state.layout),
            &plan.git_junction,
        ),
        (
            workbench_core::tools::Tool::Yarn.current_link(&state.layout),
            &plan.yarn_junction,
        ),
        (state.layout.bun_current_link(), &plan.bun_junction),
        (state.layout.deno_current_link(), &plan.deno_junction),
        (state.layout.java_current_link(), &plan.java_junction),
        (state.layout.sqlite_current_link(), &plan.sqlite_junction),
        (state.layout.mysql_current_link(), &plan.mysql_junction),
        (state.layout.mailpit_current_link(), &plan.mailpit_junction),
        (state.layout.nginx_current_link(), &plan.nginx_junction),
        (
            state.layout.postgres_current_link(),
            &plan.postgres_junction,
        ),
    ] {
        if let JunctionPlan::Create { default, .. } = j {
            s.push_str(&tr!(
                t().integrate.junction_create,
                link = link.display(),
                version = default
            ));
            s.push('\n');
        }
    }
    let link = state.layout.current_link();
    let link = link.display();
    let line = match &plan.junction {
        JunctionPlan::Present { target } => tr!(
            t().integrate.junction_present,
            link = link,
            target = file_name(target)
        ),
        JunctionPlan::Create { .. } => tr!(t().integrate.junction_choose, link = link),
        JunctionPlan::NoBuilds => tr!(t().integrate.junction_no_builds, link = link),
        JunctionPlan::Broken { .. } => tr!(t().integrate.junction_broken, link = link),
    };
    s.push_str(&format!("\n{line}"));
    s.push_str(&format!(
        "\n\n{}",
        tr!(
            t().integrate.backup,
            path = state.layout.backup_dir().display()
        )
    ));
    s.push_str(&system_path_text(plan));
    s
}

/// "Integrar a este PC…": plan, confirmation, application.
pub fn integrate(app: &AppHandle) {
    on_dialog_thread(app, run_integrate);
}

fn run_integrate(app: &AppHandle) {
    let state = app.state::<AppState>();
    let title = t().integrate.title.as_str();
    let plan = match integration::plan_integrate(&state.layout, &state.user, &state.system) {
        Ok(p) => p,
        Err(e) => {
            return message(
                title,
                &t().integrate.plan_failed,
                &e.to_string(),
                Icon::Error,
            );
        }
    };
    if plan.is_noop() {
        return message(
            title,
            &t().integrate.already,
            &format!("{}{}", t().integrate.nothing, system_path_text(&plan)),
            Icon::Info,
        );
    }
    let candidates: Vec<String> = match &plan.junction {
        JunctionPlan::Create { candidates, .. } => candidates.clone(),
        _ => Vec::new(),
    };
    let radios: Vec<String> = candidates.clone();
    let mut others: Vec<String> = Vec::new();
    if plan.composer && matches!(plan.composer_home, ComposerHome::Other { .. }) {
        others.push("COMPOSER_HOME".into());
    }
    others.extend(
        plan.vars
            .iter()
            .filter(|v| matches!(v.state, VarState::Other { .. }))
            .map(|v| v.name.clone()),
    );
    let verification = match &plan.composer_home {
        ComposerHome::Other { value } if plan.composer && others.len() == 1 => Some(tr!(
            t().integrate.replace_composer,
            value = value.raw,
            path = state.layout.composer_home().display()
        )),
        _ if !others.is_empty() => {
            Some(tr!(t().integrate.replace_others, names = others.join(", ")))
        }
        _ => None,
    };
    let content = integrate_text(&state, &plan);
    let answer = match show(&Spec {
        title,
        instruction: &t().integrate.question,
        content: &content,
        icon: if plan.system_path.is_empty() {
            Icon::Info
        } else {
            Icon::Warning
        },
        confirm: Some(&t().integrate.confirm),
        radios: &radios,
        default_radio: 0,
        verification: verification.as_deref(),
        cancel: None,
    }) {
        Ok(a) => a,
        Err(e) => {
            return message(
                title,
                &t().integrate.dialog_failed,
                &e.to_string(),
                Icon::Error,
            );
        }
    };
    if !answer.confirmed {
        return;
    }
    let opts = IntegrateOptions {
        version: candidates.get(answer.radio).cloned(),
        replace_composer_home: answer.verified,
        replace: if answer.verified { others } else { Vec::new() },
        ..Default::default()
    };
    let out = match integration::apply_integrate(&state.layout, &plan, &opts) {
        Ok(o) => o,
        Err(e) => {
            return message(title, &t().integrate.failed, &e.to_string(), Icon::Error);
        }
    };
    if out.changed_environment() && !plan.path.key.is_test() {
        let _ = winapi::broadcast_environment_change();
    }
    let mut done = String::new();
    for e in &out.path_added {
        done.push_str(&format!("+ {e}\n"));
    }
    for (old, new) in &out.path_replaced {
        done.push_str(&format!("{old} → {new}\n"));
    }
    if out.composer_home_set {
        done.push_str(&tr!(
            t().integrate.done_composer,
            path = state.layout.composer_home().display()
        ));
        done.push('\n');
    }
    if let Some(kept) = &out.composer_home_kept {
        done.push_str(&tr!(t().integrate.done_composer_kept, value = kept));
        done.push('\n');
    }
    for v in &out.vars_set {
        done.push_str(&tr!(t().integrate.done_var_set, name = v));
        done.push('\n');
    }
    for (name, value) in &out.vars_kept {
        done.push_str(&tr!(
            t().integrate.done_var_kept,
            name = name,
            value = value
        ));
        done.push('\n');
    }
    for j in [
        &out.junction_created,
        &out.node_junction_created,
        &out.pnpm_junction_created,
        &out.python_junction_created,
        &out.uv_junction_created,
        &out.composer_junction_created,
        &out.git_junction_created,
        &out.mysql_junction_created,
        &out.mailpit_junction_created,
        &out.nginx_junction_created,
        &out.postgres_junction_created,
    ]
    .into_iter()
    .flatten()
    {
        done.push_str(&tr!(t().integrate.done_junction, target = file_name(j)));
        done.push('\n');
    }
    if let Some(b) = &out.backup {
        done.push_str(&format!(
            "\n{}",
            tr!(t().integrate.done_backup, path = b.display())
        ));
    }
    if done.is_empty() {
        done.push_str(&t().integrate.done_nothing);
    } else if out.changed_environment() {
        done.push_str(&format!("\n\n{}", t().integrate.done_terminals));
    }
    message(title, &t().integrate.done, &done, Icon::Info);
}

fn disconnect_text(state: &AppState, plan: &DisconnectPlan) -> String {
    let mut s = String::new();
    if plan.path.is_noop() {
        s.push_str(&t().disconnect.path_none);
        s.push('\n');
    } else {
        s.push_str(&tr!(
            t().disconnect.path_remove,
            kind = kind_text(plan.path_exists, plan.path.current.kind)
        ));
        s.push('\n');
        for e in &plan.path.removed {
            s.push_str(&format!("  − {e}\n"));
        }
        s.push_str(&t().disconnect.path_rest);
        s.push('\n');
    }
    let line = match &plan.composer_home {
        ComposerHome::Missing => t().disconnect.composer_missing.clone(),
        ComposerHome::Ours { value } => tr!(t().disconnect.composer_ours, value = value.raw),
        ComposerHome::Other { value } => tr!(t().disconnect.composer_other, value = value.raw),
    };
    s.push_str(&format!("\n{line}\n"));
    for v in &plan.vars {
        match &v.state {
            VarState::Missing => {}
            VarState::Ours { value } | VarState::Obsolete { value } => {
                s.push_str(&tr!(
                    t().disconnect.var_ours,
                    name = v.name,
                    value = value.raw
                ));
                s.push('\n');
            }
            VarState::Other { value } => {
                s.push_str(&tr!(
                    t().disconnect.var_other,
                    name = v.name,
                    value = value.raw
                ));
                s.push('\n');
            }
        }
    }
    s.push_str(&format!(
        "\n{}",
        tr!(
            t().disconnect.untouched,
            root = state.layout.root.display(),
            backup = state.layout.backup_dir().display()
        )
    ));
    s
}

/// "Desconectar deste PC…": plan, confirmation, application.
pub fn disconnect(app: &AppHandle) {
    on_dialog_thread(app, run_disconnect);
}

fn run_disconnect(app: &AppHandle) {
    let state = app.state::<AppState>();
    let title = t().disconnect.title.as_str();
    let plan = match integration::plan_disconnect(&state.layout, &state.user) {
        Ok(p) => p,
        Err(e) => {
            return message(
                title,
                &t().integrate.plan_failed,
                &e.to_string(),
                Icon::Error,
            );
        }
    };
    if plan.is_noop() {
        return message(
            title,
            &t().disconnect.not_integrated,
            &t().integrate.nothing,
            Icon::Info,
        );
    }
    let content = disconnect_text(&state, &plan);
    let answer = match show(&Spec {
        title,
        instruction: &t().disconnect.question,
        content: &content,
        icon: Icon::Warning,
        confirm: Some(&t().disconnect.confirm),
        radios: &[],
        default_radio: 0,
        verification: None,
        cancel: None,
    }) {
        Ok(a) => a,
        Err(e) => {
            return message(
                title,
                &t().integrate.dialog_failed,
                &e.to_string(),
                Icon::Error,
            );
        }
    };
    if !answer.confirmed {
        return;
    }
    let out = match integration::apply_disconnect(&state.layout, &plan) {
        Ok(o) => o,
        Err(e) => return message(title, &t().disconnect.failed, &e.to_string(), Icon::Error),
    };
    if out.changed_environment() && !plan.path.key.is_test() {
        let _ = winapi::broadcast_environment_change();
    }
    let mut done = String::new();
    for e in &out.path_removed {
        done.push_str(&format!("− {e}\n"));
    }
    if out.composer_home_removed {
        done.push_str(&t().disconnect.done_composer);
        done.push('\n');
    }
    if let Some(b) = &out.backup {
        done.push_str(&format!(
            "\n{}",
            tr!(t().integrate.done_backup, path = b.display())
        ));
    }
    done.push_str(&format!("\n\n{}", t().integrate.done_terminals));
    message(title, &t().disconnect.done, &done, Icon::Info);
}
