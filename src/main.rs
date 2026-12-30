#![windows_subsystem = "windows"]

mod apps;
mod logger;
mod tasks;
mod tools;
mod ui;

fn main() {
    logger::init();
    ui::run();
}
