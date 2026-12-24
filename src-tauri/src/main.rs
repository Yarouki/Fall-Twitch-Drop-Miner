//! Fall: Twitch drops miner and channel points farmer for one account, in a native window.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod commands;
mod login;
mod presence;
mod release;
mod sight;
mod startup;
mod state;
mod tray;
mod window;

fn main() {
    app::run();
}
