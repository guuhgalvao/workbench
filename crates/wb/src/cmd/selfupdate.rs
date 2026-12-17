//! `wb self`: the update of Workbench itself (phase 24).
//!
//! `wb` downloads and checks; the swap belongs to the tray when it is open (it
//! stops the services first), and to the guardian alone when it is closed.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Subcommand, ValueEnum};
use workbench_core::appsettings::{self, UpdateChannel};
use workbench_core::platform::exec::{RealRunner, Runner};
use workbench_core::platform::winproc;
use workbench_core::selfupdate::{
    self, AppVersion, Ask, Journal, Phase, Release, ReleaseList, Startup, Swap,
};
use workbench_core::services::ipc::Request;
use workbench_core::{Error, Layout};

use super::OnOff;
use super::service::{answer, call};
use crate::Global;
use crate::ctx::{CliProgress, Ctx, VersionCtx, mb, print_json, simulation, tray_args, tray_ctx};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Channel {
    Stable,
    Pre,
}

impl From<Channel> for UpdateChannel {
    fn from(c: Channel) -> Self {
        match c {
            Channel::Stable => UpdateChannel::Stable,
            Channel::Pre => UpdateChannel::Pre,
        }
    }
}

#[derive(Subcommand)]
pub enum SelfCommand {
    /// The version in use, the newest one known and the one to go back to
    /// (read-only; asks GitHub only with --refresh).
    Status {
        /// Ask GitHub now.
        #[arg(long)]
        refresh: bool,
        /// Print it as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Update Workbench.exe and wb.exe from the releases on GitHub: the
    /// download is checked (SHA-256, product, version, signature), the ones in
    /// use are copied to data\backup\<ts>-update, and they come back when the
    /// new one does not answer. Simulated unless --apply is given.
    Update {
        /// The version (default: the newest of the channel).
        version: Option<String>,
        /// Look at the pre-releases too.
        #[arg(long)]
        pre: bool,
        /// Do it: the services stop, and Workbench opens again.
        #[arg(long)]
        apply: bool,
    },
    /// Go back to the executables of before the last update. Simulated unless
    /// --apply is given.
    Rollback {
        /// Do it: the services stop, and Workbench opens again.
        #[arg(long)]
        apply: bool,
    },
    /// Whether the tray looks for a new version by itself (off by default),
    /// and the channel. Simulated unless --apply is given.
    Config {
        /// Look when Workbench opens and once a day.
        #[arg(long, value_enum)]
        auto: Option<OnOff>,
        /// The releases that are offered.
        #[arg(long, value_enum)]
        channel: Option<Channel>,
        /// Write it.
        #[arg(long)]
        apply: bool,
    },
    /// Finish or undo an update that was cut.
    #[command(hide = true)]
    Finish,
}

fn refused<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error::SelfUpdate {
        message: message.into(),
    })
}

fn channel_name(c: UpdateChannel) -> &'static str {
    match c {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Pre => "pre",
    }
}

/// The network, or the folder of `--update-dir` (only a test root).
fn version_ctx<'a>(ctx: &'a Ctx, g: &Global) -> Result<VersionCtx<'a>, Error> {
    let mut v = VersionCtx::new(&ctx.layout, None, ctx.trash_dir.as_deref())?;
    v.fetcher = selfupdate::fetcher(&ctx.layout, g.update_dir.as_deref())?;
    Ok(v)
}

/// An update that was cut is taken up by the next `wb` (or tray) that opens.
/// Nothing is printed on stdout: this runs before any command.
pub fn resume_cut(layout: &Layout) {
    if selfupdate::startup(layout, &AppVersion::current()) == Startup::Resume {
        match selfupdate::resume(layout, None) {
            Ok(()) => eprintln!("An update of Workbench had stopped half way: it goes on now."),
            Err(e) => eprintln!("warning: an update of Workbench stopped half way: {e}"),
        }
    }
}

pub fn self_command(ctx: &Ctx, g: &Global, c: &SelfCommand) -> Result<ExitCode, Error> {
    match c {
        SelfCommand::Status { refresh, json } => status(ctx, g, *refresh, *json),
        SelfCommand::Update {
            version,
            pre,
            apply,
        } => update(ctx, g, version.as_deref(), *pre, *apply),
        SelfCommand::Rollback { apply } => rollback(ctx, g, *apply),
        SelfCommand::Config {
            auto,
            channel,
            apply,
        } => config(&ctx.layout, *auto, *channel, *apply),
        SelfCommand::Finish => finish(ctx),
    }
}

fn status(ctx: &Ctx, g: &Global, refresh: bool, json: bool) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    let current = AppVersion::current();
    let settings = appsettings::load(layout)?.update;
    let list = if refresh {
        let v = version_ctx(ctx, g)?;
        selfupdate::releases(layout, v.fetcher.as_ref(), Ask::Now)?
    } else {
        selfupdate::cached(layout)
    };
    let newer = list
        .as_ref()
        .and_then(|l| l.newer(settings.channel, &current));
    let back = selfupdate::rollback_target(layout, &current);
    let pending = selfupdate::journal(layout);
    if json {
        print_json(&serde_json::json!({
            "current": current,
            "auto": settings.auto,
            "channel": settings.channel,
            "checkedAt": list.as_ref().map(|l| &l.checked_at),
            "available": newer,
            "rollback": back.as_ref().map(|b| &b.info.version),
            "pending": pending.as_ref().map(|j| serde_json::json!({ "to": j.to, "phase": j.phase })),
        }));
        return Ok(ExitCode::SUCCESS);
    }
    println!("Workbench {current}");
    println!("  channel:   {}", channel_name(settings.channel));
    println!(
        "  looks for updates by itself: {}",
        if settings.auto { "yes" } else { "no" }
    );
    match (&list, newer) {
        (None, _) => println!("  available: not asked yet (wb self status --refresh)"),
        (Some(l), None) => println!("  available: nothing newer (asked {})", l.checked_at),
        (Some(l), Some(r)) => println!(
            "  available: {} of {} (asked {}): wb self update",
            r.version, r.date, l.checked_at
        ),
    }
    if let Some(b) = back {
        println!("  before:    {} (wb self rollback)", b.info.version);
    }
    if let Some(j) = pending {
        println!("  ! {}", pending_text(&j));
    }
    Ok(ExitCode::SUCCESS)
}

fn pending_text(j: &Journal) -> String {
    let what = match j.phase {
        Phase::Done => "done",
        Phase::Reverted => "undone",
        Phase::Abandoned => "given up, nothing was changed",
        _ => "not finished (wb self finish)",
    };
    let why = j
        .error
        .as_deref()
        .map(|e| format!(": {e}"))
        .unwrap_or_default();
    format!("the update {} -> {} is {what}{why}", j.from, j.to)
}

/// The release to install: the one asked for, or the newest of the channel.
fn pick<'a>(
    list: &'a ReleaseList,
    current: &AppVersion,
    version: Option<&str>,
    channel: UpdateChannel,
) -> Result<Option<&'a Release>, Error> {
    let Some(text) = version else {
        return Ok(list.newer(channel, current));
    };
    let v = AppVersion::parse_newer(text, current)?;
    match list.find(&v) {
        Some(r) => Ok(Some(r)),
        None => refused(format!("there is no release {v}")),
    }
}

fn update(
    ctx: &Ctx,
    g: &Global,
    version: Option<&str>,
    pre: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    let current = AppVersion::current();
    let channel = if pre {
        UpdateChannel::Pre
    } else {
        appsettings::load(layout)?.update.channel
    };
    let vctx = version_ctx(ctx, g)?;
    let list = selfupdate::releases(layout, vctx.fetcher.as_ref(), Ask::Now)?;
    let Some(release) = list
        .as_ref()
        .map(|l| pick(l, &current, version, channel))
        .transpose()?
        .flatten()
    else {
        println!(
            "Workbench {current} is the newest of the channel '{}'.",
            channel_name(channel)
        );
        return Ok(ExitCode::SUCCESS);
    };
    println!(
        "Workbench {current} -> {} ({})",
        release.version, release.date
    );
    if let Some(size) = release.size {
        println!("  download: {}", mb(size));
    }
    if !release.notes.trim().is_empty() {
        println!();
        for line in release.notes.lines() {
            println!("  {}", printable(line));
        }
    }
    if !apply {
        println!();
        println!("The services stop, the executables in use are copied to data\\backup, and");
        println!("Workbench opens again. If the new one does not answer, the old ones come back.");
        simulation("update");
        return Ok(ExitCode::SUCCESS);
    }
    check_in_use(layout)?;
    let progress = CliProgress::for_self();
    let signer = RealRunner.signer(&layout.workbench_exe())?;
    let staged = selfupdate::prepare(
        layout,
        &vctx.tools(&progress),
        &RealRunner,
        release,
        signer.as_deref(),
    );
    progress.finish();
    let staged = staged?;
    let request = Request::SelfUpdate {
        version: release.version.to_string(),
    };
    let swap = Swap::update(current, &staged, release.notes.clone());
    run_swap(ctx, g, &request, swap)
}

/// The notes come from the network: nothing of them drives the terminal.
fn printable(line: &str) -> String {
    line.chars().filter(|c| !c.is_control()).collect()
}

fn rollback(ctx: &Ctx, g: &Global, apply: bool) -> Result<ExitCode, Error> {
    let current = AppVersion::current();
    let Some(b) = selfupdate::rollback_target(&ctx.layout, &current) else {
        println!("There are no executables of an older version in data\\backup.");
        return Ok(ExitCode::SUCCESS);
    };
    println!("Workbench {current} -> {}", b.info.version);
    println!("  from {}", b.dir.display());
    if !apply {
        simulation("go back");
        return Ok(ExitCode::SUCCESS);
    }
    check_in_use(&ctx.layout)?;
    run_swap(ctx, g, &Request::SelfRollback, Swap::rollback(current, &b))
}

/// The swap is of the root's own executables: another `wb` (a development
/// build) has another version and cannot ask for it.
fn check_in_use(layout: &Layout) -> Result<(), Error> {
    let same = |a: &Path, b: &Path| {
        let full = |p: &Path| std::fs::canonicalize(p).ok();
        full(a).is_some() && full(a) == full(b)
    };
    let own = layout.wb_dir().join("wb.exe");
    let me = std::env::current_exe().unwrap_or_default();
    if same(&me, &own) {
        return Ok(());
    }
    refused(format!(
        "this wb is {}: run {}",
        me.display(),
        own.display()
    ))
}

/// Asks the tray, or starts the guardian when it is closed, and says how it
/// ended.
fn run_swap(ctx: &Ctx, g: &Global, request: &Request, mut swap: Swap) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    let before = selfupdate::journal(layout).map(|j| j.backup);
    if let Some(r) = call(&tray_ctx(ctx, g), request, false)? {
        answer(r)?;
        println!("The tray stops the services and closes; Workbench opens again by itself.");
    } else {
        if !winproc::processes_named("Workbench.exe")?.is_empty() {
            return refused("another Workbench is open (only one runs at a time): close it first");
        }
        // The guardian puts `--tray` there.
        swap.args = tray_args(g).split_off(1);
        let j = selfupdate::begin(layout, swap)?;
        selfupdate::start_guard(layout, &j)?;
    }
    follow(layout, before)
}

/// Waits for the swap to end. The tray puts the journal away when it is done.
fn follow(layout: &Layout, before: Option<PathBuf>) -> Result<ExitCode, Error> {
    let start = Instant::now();
    let mut seen: Option<PathBuf> = None;
    while start.elapsed() < Duration::from_secs(240) {
        let j = match selfupdate::journal(layout) {
            Some(j) if Some(&j.backup) != before.as_ref() => Some(j),
            _ => seen
                .as_deref()
                .and_then(selfupdate::finished_journal)
                .filter(|j| j.phase.is_final()),
        };
        if let Some(j) = j {
            if j.phase.is_final() {
                println!("{}", pending_text(&j));
                return Ok(if j.phase == Phase::Done {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                });
            }
            seen = Some(j.backup);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    refused("no answer about the update in 4 min (wb self status)")
}

fn config(
    layout: &Layout,
    auto: Option<OnOff>,
    channel: Option<Channel>,
    apply: bool,
) -> Result<ExitCode, Error> {
    let mut s = appsettings::load(layout)?;
    let before = s.update.clone();
    if let Some(a) = auto {
        s.update.auto = a == OnOff::On;
    }
    if let Some(c) = channel {
        s.update.channel = c.into();
    }
    let yes = |b| if b { "on" } else { "off" };
    println!(
        "auto:    {} -> {}\nchannel: {} -> {}",
        yes(before.auto),
        yes(s.update.auto),
        channel_name(before.channel),
        channel_name(s.update.channel)
    );
    if s.update == before {
        println!("Nothing to change.");
    } else if apply {
        appsettings::save(layout, &s)?;
        println!("Written to {}.", layout.settings_path().display());
    } else {
        simulation("write it");
    }
    Ok(ExitCode::SUCCESS)
}

fn finish(ctx: &Ctx) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    let Some(j) = selfupdate::journal(layout) else {
        println!("There is no update to finish.");
        return Ok(ExitCode::SUCCESS);
    };
    if j.phase.is_final() {
        println!("{}", pending_text(&j));
        let v = VersionCtx::new(layout, None, ctx.trash_dir.as_deref())?;
        selfupdate::finish(layout, v.trash.as_ref(), &j)?;
        return Ok(ExitCode::SUCCESS);
    }
    if !selfupdate::guard_alive(layout) {
        selfupdate::resume(layout, None)?;
    }
    follow(layout, None)
}
