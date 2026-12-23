mod app;
mod geometry;
mod hotkeys;
mod items;
mod login;
mod page;
mod permissions;
mod prefs;
mod scanner;
mod settings;
mod ui;

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let message = format!("Bartrim panic: {info}\n");
        let _ = std::fs::write("/tmp/bartrim-panic.log", &message);
        eprintln!("{message}");
    }));
    app::run();
}
