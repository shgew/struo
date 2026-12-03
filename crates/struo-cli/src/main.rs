//! `struo` CLI entry point. Parses arguments via [`cli`], dispatches
//! to the verb modules under [`commands`], and propagates the
//! resulting exit code.

mod argv_normalize;
mod build_profile;
mod bus_events;
mod cache_provider;
mod cli;
mod commands;
mod discovery;
mod dispatch;
mod errors;
mod live_run_reporter;
mod logging;
mod native_invocation;
mod progress_file;
mod provision;
mod reference;
mod render;
mod reporter;
mod sound;
mod startup;
mod terminal;
mod termination;

use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(code) = struo_core::maybe_run_read_only_helper() {
        return ExitCode::from(code.to_le_bytes()[0]);
    }
    startup::run()
}
