//! `wb share` (phase 13): a site through the Cloudflare Quick Tunnel, by the
//! tray.

use std::process::ExitCode;

use workbench_core::Error;
use workbench_core::services::ipc::Request;

use super::service::{TrayCtx, answer, call, state_text};

/// `wb share <site> [--stop] [--allowed-mail …]` and `wb share list`.
pub fn share(
    t: &TrayCtx<'_>,
    site: &str,
    stop: bool,
    allowed_mail: &[String],
    json: bool,
) -> Result<ExitCode, Error> {
    if site == "list" {
        let shares = match call(t, &Request::Shares, false)? {
            Some(r) => answer(r)?.shares,
            None => Vec::new(),
        };
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&shares).expect("serializable")
            );
            return Ok(ExitCode::SUCCESS);
        }
        if shares.is_empty() {
            println!("No site is shared.");
        }
        for s in &shares {
            print_share(s);
        }
        return Ok(ExitCode::SUCCESS);
    }
    if stop {
        let Some(r) = call(t, &Request::Unshare { site: site.into() }, false)? else {
            println!("The tray is closed: no site is shared.");
            return Ok(ExitCode::SUCCESS);
        };
        for l in answer(r)?.lines {
            println!("{l}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    eprintln!("Sharing {site} (Nginx listener, then the Quick Tunnel; up to 45 s)...");
    let r = call(
        t,
        &Request::Share {
            site: site.into(),
            allowed_mail: allowed_mail.to_vec(),
        },
        true,
    )?
    .expect("the tray was opened");
    let r = answer(r)?;
    for s in &r.shares {
        if json {
            println!("{}", serde_json::to_string_pretty(s).expect("serializable"));
        } else {
            print_share(s);
        }
    }
    if !json {
        println!(
            "It stops with: wb share {site} --stop, when Nginx stops, or when the Workbench exits."
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn print_share(s: &workbench_core::web::share::ShareStatus) {
    let url = s.service.found.as_deref().unwrap_or("(no URL yet)");
    println!(
        "{:<28} {url}  [{}; listener 127.0.0.1:{}]",
        s.share.site,
        state_text(&s.service),
        s.share.port
    );
    if !s.share.allowed_mail.is_empty() {
        println!(
            "{:<28} PIN by e-mail for: {}",
            "",
            s.share.allowed_mail.join(", ")
        );
    }
    for w in &s.warnings {
        let text = match w {
            workbench_core::web::share::Warning::AppDebug => {
                "APP_DEBUG=true: error pages show the code to anyone with the link"
            }
            workbench_core::web::share::Warning::RootUrl => {
                "URL::forceRootUrl: links go to the APP_URL (the .test name), not the public URL"
            }
            workbench_core::web::share::Warning::ViteHot => {
                "public\\hot: the assets come from the Vite dev server of this PC (run npm run build)"
            }
            workbench_core::web::share::Warning::WordpressHome => {
                "WordPress with a fixed address: it sends visitors to the .test name"
            }
        };
        println!("{:<28} warning: {text}", "");
    }
}
