//! What this PC has for Java builds (phase 20), for `wb java env`, `wb java
//! which`, the screen Java and the Doctor: the `JAVA_HOME` of the user and of
//! the system, the Android SDK and the Gradle folder. Read only. Paths inside
//! the profile are shown as `%USERPROFILE%`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::layout::Layout;
use crate::platform::env::{self, EnvKey};
use crate::platform::{pathvar, winproc};
use crate::projects::java_project::{self, Source};
use crate::tools::{self, Tool, java};
use crate::util::semver::Version;

/// A `JAVA_HOME` value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JdkHome {
    /// The value, for showing.
    pub path: String,
    /// The version of its `release` file.
    pub version: Option<String>,
    /// Inside `bin\java` of Workbench.
    pub ours: bool,
    /// The folder is there.
    pub exists: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidEnv {
    /// `ANDROID_HOME` of the user and of the system, and `ANDROID_SDK_ROOT`.
    pub home_user: Option<String>,
    pub home_system: Option<String>,
    pub sdk_root: Option<String>,
    /// The SDK folder a build uses.
    #[serde(skip)]
    pub dir: Option<PathBuf>,
    /// It has `platform-tools` or `platforms`.
    pub valid: bool,
    pub platform_tools: bool,
    /// `adb.exe` of this SDK is the one the PATH finds first.
    pub adb_in_path: bool,
    /// `cmdline-tools\latest`.
    pub cmdline_tools: bool,
    pub platforms: Vec<String>,
    pub build_tools: Vec<String>,
    pub ndk: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GradleEnv {
    /// `GRADLE_USER_HOME`, or its default in the profile.
    pub user_home: String,
    #[serde(skip)]
    pub dir: PathBuf,
    /// The variable is set.
    pub set: bool,
    /// The distributions the wrappers downloaded (`gradle-9.4.1-bin`).
    pub dists: Vec<String>,
}

/// A `java.exe` that is running (a Gradle daemon, for one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JavaProcess {
    pub pid: u32,
    /// The folder of its JDK.
    pub home: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaEnv {
    pub user: Option<JdkHome>,
    pub system: Option<JdkHome>,
    /// What Gradle uses: the `JAVA_HOME` of the user wins over the system one.
    pub effective: Option<JdkHome>,
    /// Entries of the system PATH with a `java.exe`: they win over the user
    /// PATH.
    pub system_path: Vec<String>,
    pub android: AndroidEnv,
    pub gradle: GradleEnv,
}

/// The profile a run looks at: `over` (the hidden `--home`), the real one for
/// the real root, and `tmp\home` for any other root.
pub fn profile_home(layout: &Layout, over: Option<&Path>) -> PathBuf {
    match over {
        Some(h) => h.to_path_buf(),
        None if !layout.is_real() => layout.tmp_dir().join("home"),
        None => std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| layout.tmp_dir().join("home")),
    }
}

/// `%NAME%` of the environment of this process; unknown names stay.
fn expand(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => out.push_str(&rest[start..start + end + 2]),
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The value of a variable, expanded; `None` when absent or empty.
fn value(key: &EnvKey, name: &str) -> Option<String> {
    let v = env::read(key, name).ok().flatten()?;
    let v = expand(v.raw.trim());
    (!v.is_empty()).then_some(v)
}

/// A path for showing: the profile as `%USERPROFILE%`.
fn shown(path: &str, home: &Path) -> String {
    let home = home.display().to_string();
    if !home.is_empty() && pathvar::is_within(path, Path::new(&home)) {
        let n = pathvar::normalize(&home).len();
        return format!(
            "%USERPROFILE%{}",
            path.replace('/', "\\").get(n..).unwrap_or("")
        );
    }
    path.to_string()
}

fn jdk(layout: &Layout, home: &Path, raw: Option<String>) -> Option<JdkHome> {
    let raw = raw?;
    let dir = Path::new(raw.trim_end_matches('\\'));
    let version = java::read_release(dir)
        .and_then(|r| r.get("JAVA_VERSION").cloned())
        .and_then(|v| java::parse_java_version(&v))
        .map(|v| v.to_string());
    Some(JdkHome {
        path: shown(&raw, home),
        version,
        ours: pathvar::is_within(&raw, &layout.java_dir()),
        exists: dir.join(r"bin\java.exe").is_file(),
    })
}

fn names(dir: &Path) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// The Android SDK of the environment.
pub fn android(user: &EnvKey, system: &EnvKey, home: &Path) -> AndroidEnv {
    let home_user = value(user, "ANDROID_HOME");
    let home_system = value(system, "ANDROID_HOME");
    let sdk_root = value(user, "ANDROID_SDK_ROOT").or_else(|| value(system, "ANDROID_SDK_ROOT"));
    let dir = home_user
        .clone()
        .or_else(|| home_system.clone())
        .or_else(|| sdk_root.clone())
        .map(PathBuf::from);
    let mut out = AndroidEnv {
        home_user: home_user.map(|v| shown(&v, home)),
        home_system: home_system.map(|v| shown(&v, home)),
        sdk_root: sdk_root.map(|v| shown(&v, home)),
        dir: dir.clone(),
        ..Default::default()
    };
    let Some(sdk) = dir else {
        return out;
    };
    out.platform_tools = sdk.join("platform-tools").is_dir();
    out.valid = out.platform_tools || sdk.join("platforms").is_dir();
    out.cmdline_tools = sdk.join(r"cmdline-tools\latest").is_dir();
    out.platforms = names(&sdk.join("platforms"));
    out.build_tools = names(&sdk.join("build-tools"));
    out.ndk = names(&sdk.join("ndk"));
    // The system PATH comes before the user PATH.
    let entries = [system, user]
        .into_iter()
        .filter_map(|k| env::read_path(k).ok())
        .flat_map(|v| v.entries());
    for e in entries {
        let e = expand(e.trim());
        if !e.is_empty() && Path::new(&e).join("adb.exe").is_file() {
            out.adb_in_path = pathvar::is_within(&e, &sdk);
            break;
        }
    }
    out
}

fn gradle(user: &EnvKey, system: &EnvKey, home: &Path) -> GradleEnv {
    let set = value(user, "GRADLE_USER_HOME").or_else(|| value(system, "GRADLE_USER_HOME"));
    let dir = set
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".gradle"));
    GradleEnv {
        user_home: shown(&dir.display().to_string(), home),
        set: set.is_some(),
        dists: names(&dir.join(r"wrapper\dists")),
        dir,
    }
}

/// The bytes of `caches`, `wrapper\dists` and `jdks` of the Gradle folder
/// (large: only when asked).
pub fn gradle_sizes(g: &GradleEnv) -> [u64; 3] {
    ["caches", r"wrapper\dists", "jdks"]
        .map(|n| crate::cleanup::walk::measure(&g.dir.join(n), false, &|| false).bytes)
}

/// Everything, for `wb java env` and the screen.
pub fn read(layout: &Layout, user: &EnvKey, system: &EnvKey, home: &Path) -> JavaEnv {
    let u = jdk(layout, home, value(user, java::HOME_VAR));
    let s = jdk(layout, home, value(system, java::HOME_VAR));
    let system_path = env::read_path(system)
        .map(|v| v.entries())
        .unwrap_or_default()
        .into_iter()
        .filter(|e| {
            crate::integration::has_java_exe(e) && !pathvar::is_within(e, &layout.java_dir())
        })
        .collect();
    JavaEnv {
        effective: u.clone().or_else(|| s.clone()),
        user: u,
        system: s,
        system_path,
        android: android(user, system, home),
        gradle: gradle(user, system, home),
    }
}

/// The running `java.exe` and `javaw.exe`, with the folder of their JDK.
pub fn processes(home: &Path) -> Vec<JavaProcess> {
    ["java.exe", "javaw.exe"]
        .iter()
        .filter_map(|n| winproc::processes_named(n).ok())
        .flatten()
        .filter_map(|(pid, path)| {
            let path = path?;
            let jdk = path.parent()?.parent()?;
            Some(JavaProcess {
                pid,
                home: shown(&jdk.display().to_string(), home),
            })
        })
        .collect()
}

/// What `wb java which` says of a folder.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Which {
    pub folder: PathBuf,
    /// `17` or `17+`, where it came from and the file.
    pub wants: Option<String>,
    pub source: Option<Source>,
    pub file: Option<PathBuf>,
    /// The text of a version file that is not a version.
    pub unknown: Option<String>,
    /// The installed JDK that fits.
    pub installed: Option<String>,
    pub gradle: Option<String>,
    /// What Gradle uses (`JAVA_HOME`).
    pub jdk: Option<JdkHome>,
    /// `jdk` fits what the project asks.
    pub fits: Option<bool>,
    /// The Gradle of the wrapper is known not to run on `jdk`.
    pub gradle_cannot_run: bool,
    /// `local.properties` points at an SDK other than `ANDROID_HOME`.
    pub other_sdk: bool,
}

pub fn which(layout: &Layout, folder: &Path, env: &JavaEnv) -> Which {
    let spec = java_project::detect(folder);
    let want = spec.as_ref().and_then(|s| s.want);
    let found = tools::discover(layout, Tool::Java).ok();
    let installed = want.zip(found.as_ref()).and_then(|(w, f)| {
        let active = tools::active(layout, f).ok();
        let active = active.as_ref().and_then(|a| a.install());
        java_project::resolve(w, f, active).map(|i| i.version.to_string())
    });
    let version = env
        .effective
        .as_ref()
        .and_then(|j| j.version.as_deref())
        .and_then(Version::parse_with_update);
    let gradle = java_project::gradle_version(folder);
    Which {
        folder: folder.to_path_buf(),
        wants: want.map(java_project::Want::label),
        source: spec.as_ref().map(|s| s.source),
        file: spec.as_ref().map(|s| s.file.clone()),
        unknown: spec.filter(|s| s.want.is_none()).map(|s| s.raw),
        installed,
        gradle_cannot_run: gradle
            .as_deref()
            .zip(version)
            .is_some_and(|(g, v)| java_project::gradle_cannot_run_on(g, v.major)),
        gradle,
        fits: want.zip(version).map(|(w, v)| w.satisfied_by(&v)),
        jdk: env.effective.clone(),
        other_sdk: java_project::local_sdk_dir(folder)
            .zip(env.android.dir.as_ref())
            .is_some_and(|(local, sdk)| {
                pathvar::normalize(&local.display().to_string())
                    != pathvar::normalize(&sdk.display().to_string())
            }),
    }
}
