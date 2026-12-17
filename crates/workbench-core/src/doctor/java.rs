//! The Java checks (phase 20, group "Java and Android"): the `current`
//! junction, the user PATH, `JAVA_HOME` (of the user and of the system), the
//! variables that change every JVM, a Gradle daemon of another JDK and, with
//! or without a JDK of Workbench, the Android SDK (read only: it is not
//! managed).

use super::*;
use crate::integration::java_env;
use crate::projects::java_project;
use crate::tools::{self, Tool};

/// The variables that make every `java` print "Picked up …" and change the
/// JVM. Only their names are shown.
const OPTION_VARS: [&str; 3] = ["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS"];

pub(super) fn check(e: &DoctorEnv, out: &mut Vec<Finding>) {
    check_options(e, out);
    check_android(e, out);
    let l = e.layout;
    let Ok(found) = tools::discover(l, Tool::Java) else {
        return;
    };
    if found.installs.is_empty() {
        return;
    }
    for i in &found.installs {
        if let BuildCheck::VersionMismatch { found: v } = &i.check {
            out.push(
                Finding::new(
                    "java-version-mismatch",
                    Severity::Warning,
                    format!("{}: java.exe reports version {v}", i.name),
                )
                .subject(&i.name),
            );
        }
    }
    for ig in &found.ignored {
        out.push(
            Finding::new(
                "java-ignored-folder",
                Severity::Info,
                format!("bin\\java\\{}: ignored ({})", ig.name, ig.reason),
            )
            .subject(&ig.name),
        );
    }
    let link = Tool::Java.current_link(l);
    match junction::read(&link) {
        Ok(LinkState::Missing) => out.push(
            Finding::new(
                "java-junction-missing",
                Severity::Warning,
                format!("{} does not exist", link.display()),
            )
            .subject(link.display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        Ok(LinkState::Junction(target)) if found.find_by_dir(&target).is_some() => {}
        Ok(LinkState::Junction(target)) | Ok(LinkState::Dangling(target)) => out.push(
            Finding::new(
                "java-junction-broken",
                Severity::Warning,
                format!(
                    "{} points to {}, which is not a version in bin\\java",
                    link.display(),
                    target.display()
                ),
            )
            .subject(target.display().to_string())
            .hint("run: wb java use <version>"),
        ),
        Ok(LinkState::NotAJunction) => out.push(
            Finding::new(
                "java-junction-broken",
                Severity::Warning,
                format!("{} exists and is not a junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("move it out of the way by hand"),
        ),
        Err(err) => out.push(Finding::new(
            "java-junction-broken",
            Severity::Warning,
            err.to_string(),
        )),
    }
    let bin = l.java_bin();
    let entries = env::read_path(&e.user)
        .map(|v| v.entries())
        .unwrap_or_default();
    if pathvar::position(&entries, &bin).is_none() {
        out.push(
            Finding::new(
                "java-path-missing",
                Severity::Warning,
                format!("user PATH does not have {}", bin.display()),
            )
            .subject(bin.display().to_string())
            .fixes(&[Fix::Integrate]),
        );
    }
    check_home(e, out);
    check_daemons(e, &found, out);
}

/// `JAVA_HOME` of the user must be `bin\java\current`; one of the system is
/// only a note (the one of the user wins).
fn check_home(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    let want = l.java_current_link();
    let want_text = want.display().to_string();
    let name = tools::java::HOME_VAR;
    match env::read(&e.user, name) {
        Ok(None) => out.push(
            Finding::new(
                "java-home-missing",
                Severity::Warning,
                format!("{name} is not set (expected {want_text})"),
            )
            .subject(name)
            .fixes(&[Fix::Integrate]),
        ),
        Ok(Some(v)) if pathvar::normalize(&v.raw) != pathvar::normalize(&want_text) => out.push(
            Finding::new(
                "java-home-other",
                Severity::Warning,
                format!("{name} is {} (expected {want_text})", v.raw),
            )
            .subject(name)
            .hint(format!("run: wb integrate --replace {name} --apply")),
        ),
        _ => {}
    }
    if let Ok(Some(v)) = env::read(&e.system, name)
        && !pathvar::is_within(&v.raw, &l.java_dir())
    {
        out.push(
            Finding::new(
                "java-system-home",
                Severity::Info,
                format!(
                    "the system has {name}={}: the one of the user wins, until it is removed",
                    v.raw
                ),
            )
            .subject(&v.raw)
            .hint(format!(
                "take it out in an elevated PowerShell (see {})",
                tools::java::SYSTEM_SCRIPT
            )),
        );
    }
}

fn check_options(e: &DoctorEnv, out: &mut Vec<Finding>) {
    for name in OPTION_VARS {
        let set = [&e.user, &e.system]
            .iter()
            .any(|k| matches!(env::read(k, name), Ok(Some(_))));
        if set {
            out.push(
                Finding::new(
                    "java-options-set",
                    Severity::Warning,
                    format!("{name} is set: every Java program reads it"),
                )
                .subject(name),
            );
        }
    }
}

fn check_android(e: &DoctorEnv, out: &mut Vec<Finding>) {
    // The profile is only used to show paths: none is read here.
    let home = java_env::profile_home(e.layout, None);
    let a = java_env::android(&e.user, &e.system, &home);
    let Some(dir) = &a.dir else {
        let app = crate::projects::dirs(e.layout)
            .unwrap_or_default()
            .into_iter()
            .find(|d| java_project::is_android(d));
        if let Some(app) = app {
            let name = app
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(
                Finding::new(
                    "android-home-missing",
                    Severity::Info,
                    format!("{name} is an Android app and ANDROID_HOME is not set"),
                )
                .subject(&name)
                .hint("set it to the folder of the Android SDK (usually C:\\Android\\Sdk)"),
            );
        }
        return;
    };
    let shown = a
        .home_user
        .as_ref()
        .or(a.home_system.as_ref())
        .or(a.sdk_root.as_ref())
        .cloned()
        .unwrap_or_default();
    if !a.valid {
        out.push(
            Finding::new(
                "android-home-invalid",
                Severity::Warning,
                format!("{shown} has no platform-tools nor platforms: not an Android SDK"),
            )
            .subject(shown),
        );
        return;
    }
    if let Some(root) = &a.sdk_root
        && pathvar::normalize(root) != pathvar::normalize(&shown)
    {
        out.push(
            Finding::new(
                "android-sdk-root-differs",
                Severity::Warning,
                format!("ANDROID_SDK_ROOT is {root} and ANDROID_HOME is {shown}"),
            )
            .subject(root)
            .hint("remove ANDROID_SDK_ROOT (it is the old name) or make them equal"),
        );
    }
    if a.platform_tools && !a.adb_in_path {
        out.push(
            Finding::new(
                "android-platform-tools-path",
                Severity::Info,
                format!("the adb of {shown} is not the one in the PATH"),
            )
            .subject(dir.join("platform-tools").display().to_string()),
        );
    }
    if !a.cmdline_tools {
        out.push(
            Finding::new(
                "android-cmdline-tools-missing",
                Severity::Info,
                format!("{shown} has no cmdline-tools\\latest"),
            )
            .subject(shown),
        );
    }
}

/// A daemon of a version that is not the active one keeps running with it.
fn check_daemons(e: &DoctorEnv, found: &tools::Found, out: &mut Vec<Finding>) {
    let Ok(active) = tools::active(e.layout, found) else {
        return;
    };
    let active = active.install().map(|i| i.name.clone());
    for i in &found.installs {
        if active.as_deref() == Some(i.name.as_str()) {
            continue;
        }
        let pids = tools::java::running_from(&i.dir);
        if pids.is_empty() {
            continue;
        }
        let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
        out.push(
            Finding::new(
                "java-gradle-daemon-stale",
                Severity::Info,
                format!(
                    "Java processes of {} are running (PID {}), which is not the active JDK",
                    i.name,
                    pids.join(", ")
                ),
            )
            .subject(&i.name)
            .hint("a Gradle daemon keeps its JDK until it stops: gradlew --stop"),
        );
    }
}
