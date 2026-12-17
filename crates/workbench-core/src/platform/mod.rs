//! Windows: the Win32 wrappers, processes, junctions, the registry (environment, PATH, Run key), DPAPI secrets and running programs.

pub mod autostart;
pub mod backup;
pub mod env;
pub mod exec;
pub mod junction;
pub mod pathvar;
pub mod secret;
pub mod userpath;
pub mod vcredist;
pub mod webview2;
pub mod winapi;
pub mod winproc;
