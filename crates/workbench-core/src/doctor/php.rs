//! The PHP checks: the builds, the `current` junction, the Visual C++
//! runtime, the profile and `COMPOSER_HOME`.

use super::*;

pub(super) fn check_builds(e: &DoctorEnv, found: &Discovery, out: &mut Vec<Finding>) {
    let needed = || {
        crate::web::sites::list(e.layout).is_ok_and(|list| {
            list.iter().any(|s| {
                s.problems
                    .iter()
                    .any(|p| matches!(p, crate::web::sites::Problem::PhpMissing { .. }))
            })
        })
    };
    if found.installs.is_empty() && needed() {
        out.push(
            Finding::new(
                "no-builds",
                Severity::Error,
                format!("no NTS x64 build in {}", e.layout.php_dir().display()),
            )
            .subject(e.layout.php_dir().display().to_string()),
        );
    }
    for i in &found.installs {
        match &i.check {
            BuildCheck::Ok => {}
            BuildCheck::NoVersionResource => out.push(
                Finding::new(
                    "no-version-resource",
                    Severity::Warning,
                    format!("{}: php.exe has no version resource", i.name),
                )
                .subject(&i.name),
            ),
            BuildCheck::VersionMismatch { found: v } => out.push(
                Finding::new(
                    "version-mismatch",
                    Severity::Warning,
                    format!("{}: php.exe reports version {v}", i.name),
                )
                .subject(&i.name),
            ),
        }
    }
    for ig in &found.ignored {
        out.push(
            Finding::new(
                "ignored-folder",
                Severity::Info,
                format!("bin\\php\\{}: ignored ({})", ig.name, ig.reason),
            )
            .subject(&ig.name),
        );
    }
}

pub(super) fn check_junction(e: &DoctorEnv, found: &Discovery, out: &mut Vec<Finding>) {
    let link = e.layout.current_link();
    let use_hint = "run: wb php use <version>";
    match junction::read(&link) {
        Err(err) => out.push(Finding::new(
            "junction-unreadable",
            Severity::Error,
            err.to_string(),
        )),
        Ok(LinkState::Missing) if found.installs.is_empty() => {}
        Ok(LinkState::Missing) => out.push(
            Finding::new(
                "junction-missing",
                Severity::Error,
                format!("{} does not exist", link.display()),
            )
            .subject(link.display().to_string())
            .hint(use_hint),
        ),
        Ok(LinkState::NotAJunction) => out.push(
            Finding::new(
                "not-junction",
                Severity::Error,
                format!("{} exists and is not a junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("move it out of the way by hand, then run: wb php use <version>"),
        ),
        Ok(LinkState::Dangling(t)) => out.push(
            Finding::new(
                "junction-dangling",
                Severity::Error,
                format!(
                    "{} points to {}, which does not exist",
                    link.display(),
                    t.display()
                ),
            )
            .subject(t.display().to_string())
            .hint(use_hint),
        ),
        Ok(LinkState::Junction(t)) => {
            if found.find_by_dir(&t).is_none() {
                let name = t
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let not_nts = parse_dir_name(&name).is_some_and(|b| !b.is_supported());
                let (code, what) = if not_nts {
                    ("junction-not-nts", "is not an NTS x64 build")
                } else {
                    ("junction-unknown-target", "is not a build in bin\\php")
                };
                out.push(
                    Finding::new(
                        code,
                        Severity::Error,
                        format!("{} points to {}, which {what}", link.display(), t.display()),
                    )
                    .subject(t.display().to_string())
                    .hint(use_hint),
                );
            }
        }
    }
    let leftover = junction::new_link_path(&link);
    if std::fs::symlink_metadata(&leftover).is_ok() {
        out.push(
            Finding::new(
                "junction-leftover",
                Severity::Warning,
                format!(
                    "{} exists (left over from an interrupted switch)",
                    leftover.display()
                ),
            )
            .subject(leftover.display().to_string())
            .hint("check it and move it to _archive by hand"),
        );
    }
}

pub(super) fn check_composer_home(e: &DoctorEnv, out: &mut Vec<Finding>) {
    // Without a Composer of the Workbench, the variable is not ours to set.
    if crate::tools::composer::phar(e.layout).is_none() {
        return;
    }
    let want = e.layout.composer_home();
    match env::read(&e.user, crate::integration::COMPOSER_HOME) {
        Err(err) => out.push(Finding::new(
            "composer-home-unreadable",
            Severity::Warning,
            err.to_string(),
        )),
        Ok(None) => out.push(
            Finding::new(
                "composer-home-missing",
                Severity::Warning,
                format!("COMPOSER_HOME is not set (expected {})", want.display()),
            )
            .subject(want.display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        Ok(Some(v)) if !crate::integration::is_our_composer_home(e.layout, &v) => out.push(
            Finding::new(
                "composer-home-other",
                Severity::Warning,
                format!("COMPOSER_HOME is {} (expected {})", v.raw, want.display()),
            )
            .subject(&v.raw)
            .fixes(&[Fix::Integrate]),
        ),
        Ok(Some(_)) => {}
    }
}

pub(super) fn check_vcredist(e: &DoctorEnv, found: &Discovery, out: &mut Vec<Finding>) {
    let Some(vc) = e.vc else {
        out.push(
            Finding::new(
                "vcredist-missing",
                Severity::Error,
                "Visual C++ 2015-2022 redistributable (x64) is not installed",
            )
            .hint("install it: winget install --id Microsoft.VCRedist.2015+.x64 -e"),
        );
        return;
    };
    for i in &found.installs {
        let min = i.build.compiler.min_runtime();
        if !vc.satisfies(min) {
            out.push(
                Finding::new(
                    "vcredist-old",
                    Severity::Error,
                    format!(
                        "{} ({}) needs VC++ runtime {}.{} or newer; installed: {vc}",
                        i.name, i.build.compiler, min.0, min.1
                    ),
                )
                .subject(&i.name),
            );
        }
    }
}

pub(super) fn check_profile(e: &DoctorEnv, found: &Discovery, out: &mut Vec<Finding>) {
    let path = e.layout.profile_path();
    if !path.is_file() {
        out.push(
            Finding::new(
                "profile-missing",
                Severity::Error,
                format!("{} not found", path.display()),
            )
            .subject(path.display().to_string()),
        );
        return;
    }
    let p = match profile::load(&path) {
        Ok(p) => p,
        Err(err) => {
            out.push(Finding::new(
                "profile-invalid",
                Severity::Error,
                err.to_string(),
            ));
            return;
        }
    };
    for path in crate::php::overrides::orphans(e.layout, found) {
        out.push(
            Finding::new(
                "override-orphan",
                Severity::Info,
                format!("{}: no build in bin\\php has this name", path.display()),
            )
            .subject(path.display().to_string()),
        );
    }
    for i in &found.installs {
        let over = match crate::php::overrides::load(e.layout, &i.name) {
            Ok(o) => o,
            Err(err) => {
                out.push(
                    Finding::new(
                        "override-invalid",
                        Severity::Warning,
                        format!("{}: {err}", i.name),
                    )
                    .subject(&i.name),
                );
                None
            }
        };
        let eff = crate::php::overrides::effective(&p, over.as_ref(), &i.build.version);
        if let Some(o) = &over {
            for d in crate::php::overrides::deviations(&p, o) {
                let code = match d {
                    Deviation::OverrideSetting { .. } => "override-setting",
                    _ => "override-extension",
                };
                let mut f =
                    Finding::new(code, Severity::Info, format!("{}: {d}", i.name)).subject(&i.name);
                f.deviation = Some(d);
                out.push(f);
            }
        }
        match profile::check_install(&eff, e.layout, i, e.probe) {
            Err(err) => out.push(
                Finding::new(
                    "profile-check-failed",
                    Severity::Warning,
                    format!("{}: {err}", i.name),
                )
                .subject(&i.name),
            ),
            Ok(devs) => {
                for d in devs {
                    let (code, sev) = if d.is_info() {
                        ("ini-extra-extension", Severity::Info)
                    } else {
                        ("profile-deviation", Severity::Warning)
                    };
                    let mut f =
                        Finding::new(code, sev, format!("{}: {d}", i.name)).subject(&i.name);
                    f.deviation = Some(d);
                    out.push(f);
                }
            }
        }
    }
}
