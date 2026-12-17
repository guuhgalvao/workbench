//! The terminal hook in a real child PowerShell: a fake root, a fake profile
//! and `-NoProfile`, so the profile of the user is never loaded.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use workbench_core::testing::{TestDir, fake_java_install, fake_node_install};

struct World {
    _t: TestDir,
    _outside: TestDir,
    root: PathBuf,
    /// A folder outside the root with a `sqlite3.exe`, ahead in the PATH.
    sdk: PathBuf,
}

fn world() -> World {
    let t = TestDir::new("shell-hook");
    let outside = TestDir::new("shell-hook-sdk");
    let l = t.layout();
    for v in ["20.11.1", "22.14.0"] {
        fake_node_install(&l, v, &[]);
    }
    fake_java_install(&l, "21.0.7");
    let file = |path: PathBuf, text: &str| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    file(l.sqlite_current_link().join("sqlite3.exe"), "ours");
    file(outside.path.join("sqlite3.exe"), "theirs");
    fs::create_dir_all(l.wb_dir()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_wb"), l.wb_dir().join("wb.exe")).unwrap();
    file(l.root.join(r"apps\web\.nvmrc"), "22\n");
    file(l.root.join(r"apps\web\.java-version"), "21\n");
    file(l.root.join(r"apps\old\.nvmrc"), "20\n");
    file(l.root.join(r"apps\none\readme.txt"), "x");
    file(l.root.join(r"apps\missing\.nvmrc"), "18\n");
    file(
        l.root.join(r"apps\bad\.workbench.json"),
        r#"{"node":"..\\..\\..\\Windows","java":"$(throw 'run')"}"#,
    );
    World {
        root: l.root.clone(),
        sdk: outside.path.clone(),
        _t: t,
        _outside: outside,
    }
}

fn wb(w: &World, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_wb"))
        .arg("--root")
        .arg(&w.root)
        .args(args)
        .output()
        .expect("wb");
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Runs `script` in a new PowerShell that loads no profile of its own.
fn powershell(exe: &str, script: &Path) -> Option<String> {
    let out = Command::new(exe)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(script)
        .env_remove("JAVA_HOME")
        .env_remove("PSModulePath")
        .output()
        .ok()?;
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

const STEPS: &str = r#"
$ErrorActionPreference = 'Stop'
$root = '@ROOT@'
$sdk = '@SDK@'
$env:Path = "$sdk;$root\bin\sqlite\current;$env:SystemRoot\System32"
$env:JAVA_HOME = 'C:\before'
function prompt { "mine $?> " }
. '@PROFILE@'
function Show([string]$name) {
    Write-Output ("{0}|{1}|{2}" -f $name, $env:Path.Replace($root, 'R').Replace($sdk, 'S').Replace($env:SystemRoot, 'W'), "$env:JAVA_HOME".Replace($root, 'R'))
}
function Go([string]$name) {
    Set-Location -LiteralPath "$root\apps\$name"
    $null = prompt
    Show $name
}
Go 'web'
Go 'web'
Go 'old'
Go 'none'
Go 'missing'
Go 'bad'
Go 'web'
. '@PROFILE@'
Go 'none'
cmd /c exit 7
$null = prompt
Write-Output "code|$LASTEXITCODE"
cmd /c exit 1
$text = prompt
Write-Output "prompt|$text"
# A terminal of the app: the folders are already in front.
$env:Path = "$root\bin\node\node-v22.14.0-win-x64;$env:Path"
Go 'web'
Go 'none'
$took = (Measure-Command { foreach ($i in 1..100) { $null = prompt } }).TotalMilliseconds / 100
Write-Output "idle|$took"
$took = (Measure-Command { foreach ($i in 1..5) { Go 'web' | Out-Null; Go 'none' | Out-Null } }).TotalMilliseconds / 10
Write-Output "switch|$took"
"#;

#[test]
fn the_hook_follows_the_folder_in_a_child_powershell() {
    let w = world();
    let shown = wb(&w, &["shell", "hook", "install", "--apply"]);
    assert!(shown.contains("# BEGIN Workbench shell hook"), "{shown}");
    let profile = w
        .root
        .join(r"tmp\home\Documents\WindowsPowerShell\Microsoft.PowerShell_profile.ps1");
    let script = w.root.join("steps.ps1");
    let text = STEPS
        .replace("@ROOT@", &w.root.display().to_string())
        .replace("@SDK@", &w.sdk.display().to_string())
        .replace("@PROFILE@", &profile.display().to_string());
    // With a BOM: Windows PowerShell would misread another character set.
    fs::write(&script, format!("\u{feff}{text}")).unwrap();

    let node = r"R\bin\node\node-v22.14.0-win-x64";
    let old = r"R\bin\node\node-v20.11.1-win-x64";
    let jdk = r"R\bin\java\jdk-21.0.7-win-x64";
    // The sqlite3 of Workbench goes ahead of the foreign one, in any folder.
    let base = r"R\bin\sqlite\current;S;W\System32";

    let mut ran = 0;
    for exe in ["powershell.exe", "pwsh.exe"] {
        let Some(out) = powershell(exe, &script) else {
            assert_ne!(exe, "powershell.exe", "Windows PowerShell is always there");
            continue;
        };
        ran += 1;
        let steps: Vec<(&str, &str)> = out.lines().filter_map(|l| l.split_once('|')).collect();
        let web = format!("{node};{jdk}\\bin;{base}|{jdk}");
        let none = format!("{base}|C:\\before");
        let want = [
            ("web", web.clone()),
            ("web", web.clone()),
            ("old", format!("{old};{base}|C:\\before")),
            ("none", none.clone()),
            ("missing", none.clone()),
            ("bad", none.clone()),
            ("web", web.clone()),
            ("none", none.clone()),
        ];
        for (i, (name, rest)) in want.iter().enumerate() {
            assert_eq!(steps[i], (*name, rest.as_str()), "{exe} step {i}\n{out}");
        }
        assert_eq!(steps[8], ("code", "7"), "{exe}\n{out}");
        assert_eq!(steps[9], ("prompt", "mine False> "), "{exe}\n{out}");
        // The folder the app put stays, and only once.
        assert_eq!(
            steps[10],
            ("web", format!("{jdk}\\bin;{node};{base}|{jdk}").as_str()),
            "{exe}\n{out}"
        );
        assert_eq!(
            steps[11],
            ("none", format!("{node};{base}|C:\\before").as_str()),
            "{exe}\n{out}"
        );
        assert!(
            out.contains("Workbench: Node 18 (.nvmrc) is not installed"),
            "{out}"
        );
        assert_eq!(out.matches("is not installed").count(), 1, "{out}");
        // A prompt with no change of folder: far below 1 ms.
        let idle: f64 = steps[12].1.replace(',', ".").parse().unwrap();
        assert!(idle < 5.0, "{exe}: {idle} ms");
        // Shown with --nocapture; the budget is for the release build.
        println!("{exe}: prompt {idle} ms, folder change {} ms", steps[13].1);
    }
    assert!(ran >= 1);

    // Without the block nothing is wrapped.
    wb(&w, &["shell", "hook", "remove", "--apply"]);
    assert!(!fs::read_to_string(&profile).unwrap().contains("Workbench"));
}
