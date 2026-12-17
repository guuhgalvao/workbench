//! `wb java`: the versions of the Temurin JDK (the commands every tool
//! shares), the JDK a project asks for and what this PC has for Java builds.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::Error;
use workbench_core::integration::java_env::{self, JdkHome};
use workbench_core::projects::java_project::Source;
use workbench_core::tools::Tool;

use super::tools::{ToolCommand, tool_command};
use crate::ctx::{Ctx, print_json};

#[derive(Subcommand)]
pub enum JavaCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// The JDK a project asks for, and the one Gradle would use there. Read
    /// only.
    Which {
        /// The project folder (default: the current one).
        folder: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// JAVA_HOME, the Android SDK and the Gradle folder of this PC. Read only.
    Env {
        #[arg(long)]
        json: bool,
    },
}

pub fn java_command(ctx: &Ctx, cmd: &JavaCommand) -> Result<ExitCode, Error> {
    match cmd {
        JavaCommand::Common(c) => tool_command(ctx, Tool::Java, c),
        JavaCommand::Which { folder, json } => which(ctx, folder.as_deref(), *json),
        JavaCommand::Env { json } => env(ctx, *json),
    }
}

fn read_env(ctx: &Ctx) -> java_env::JavaEnv {
    let home = java_env::profile_home(&ctx.layout, ctx.home.as_deref());
    java_env::read(&ctx.layout, &ctx.user, &ctx.system, &home)
}

fn jdk_text(j: Option<&JdkHome>) -> String {
    let Some(j) = j else {
        return "not set".into();
    };
    let owner = if j.ours { "Workbench" } else { "other" };
    let version = match &j.version {
        _ if !j.exists => "no java.exe there".to_string(),
        Some(v) => v.clone(),
        None => "unknown version".into(),
    };
    format!("{} ({owner}, {version})", j.path)
}

fn source_text(s: Source) -> &'static str {
    match s {
        Source::Workbench => ".workbench.json",
        Source::JavaVersion => ".java-version",
        Source::Sdkmanrc => ".sdkmanrc",
        Source::ToolVersions => ".tool-versions",
        Source::Toolchain => "Gradle toolchain",
        Source::SourceCompatibility => "sourceCompatibility",
        Source::Agp => "Android Gradle plugin, inferred",
        Source::ReactNative => "react-native, inferred",
    }
}

fn which(ctx: &Ctx, folder: Option<&Path>, json: bool) -> Result<ExitCode, Error> {
    let folder = match folder {
        Some(f) => f.to_path_buf(),
        None => std::env::current_dir().map_err(|e| Error::Io {
            path: PathBuf::from("."),
            source: e,
        })?,
    };
    let folder = std::path::absolute(&folder).map_err(|e| Error::Io {
        path: folder.clone(),
        source: e,
    })?;
    if !folder.is_dir() {
        return Err(Error::TargetMissing { path: folder });
    }
    let env = read_env(ctx);
    let w = java_env::which(&ctx.layout, &folder, &env);
    if json {
        print_json(&w);
        return Ok(ExitCode::SUCCESS);
    }
    match (&w.wants, &w.unknown, w.source, &w.file) {
        (Some(want), _, Some(s), Some(f)) => {
            println!(
                "Asks for: Java {want} ({}: {})",
                source_text(s),
                f.display()
            )
        }
        (None, Some(raw), _, Some(f)) => {
            println!("Asks for: {raw:?}, not a version ({})", f.display())
        }
        _ => println!("Asks for: nothing found"),
    }
    if let Some(want) = &w.wants {
        match &w.installed {
            Some(v) => println!("Installed that fits: {v}"),
            None => println!(
                "Installed that fits: none; run: wb java install {} --apply",
                want.trim_end_matches('+')
            ),
        }
    }
    println!("Gradle uses (JAVA_HOME): {}", jdk_text(w.jdk.as_ref()));
    if w.fits == Some(false) {
        println!("warning: that JDK is not what the project asks for");
    }
    if let Some(g) = &w.gradle {
        println!("Gradle of the wrapper: {g}");
        if w.gradle_cannot_run {
            println!("warning: Gradle {g} does not run on that JDK");
        }
    }
    if w.other_sdk {
        println!("local.properties points at another Android SDK (it wins over ANDROID_HOME)");
    }
    Ok(ExitCode::SUCCESS)
}

fn env(ctx: &Ctx, json: bool) -> Result<ExitCode, Error> {
    let e = read_env(ctx);
    let home = java_env::profile_home(&ctx.layout, ctx.home.as_deref());
    let processes = java_env::processes(&home);
    if json {
        print_json(&serde_json::json!({ "env": e, "processes": processes }));
        return Ok(ExitCode::SUCCESS);
    }
    println!("JAVA_HOME (user):   {}", jdk_text(e.user.as_ref()));
    println!("JAVA_HOME (system): {}", jdk_text(e.system.as_ref()));
    println!("Gradle uses:        {}", jdk_text(e.effective.as_ref()));
    for p in &e.system_path {
        println!("Java in the system PATH, ahead of the user PATH: {p}");
    }
    let a = &e.android;
    let yes = |b: bool| if b { "yes" } else { "no" };
    let list = |v: &[String]| {
        if v.is_empty() {
            "none".to_string()
        } else {
            v.join(", ")
        }
    };
    println!("\nAndroid SDK");
    for (name, value) in [
        ("ANDROID_HOME (user)", &a.home_user),
        ("ANDROID_HOME (system)", &a.home_system),
        ("ANDROID_SDK_ROOT", &a.sdk_root),
    ] {
        if let Some(v) = value {
            println!("  {name}: {v}");
        }
    }
    if a.dir.is_none() {
        println!("  ANDROID_HOME is not set");
    } else if !a.valid {
        println!("  the folder is not an Android SDK");
    } else {
        println!(
            "  platform-tools: {} (adb in the PATH: {}), cmdline-tools: {}",
            yes(a.platform_tools),
            yes(a.adb_in_path),
            yes(a.cmdline_tools)
        );
        println!("  platforms: {}", list(&a.platforms));
        println!("  build-tools: {}", list(&a.build_tools));
        println!("  NDK: {}", list(&a.ndk));
    }
    let g = &e.gradle;
    println!("\nGradle");
    println!(
        "  user folder: {} ({})",
        g.user_home,
        if g.set { "GRADLE_USER_HOME" } else { "default" }
    );
    println!("  distributions: {}", list(&g.dists));
    for p in &processes {
        println!("  java running: PID {} from {}", p.pid, p.home);
    }
    Ok(ExitCode::SUCCESS)
}
