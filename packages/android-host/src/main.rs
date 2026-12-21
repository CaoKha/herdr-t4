use std::io;
use std::time::Instant;

use crossterm::event::{self, Event};
use crossterm::terminal;
use t4_android_host::runtime::{ToolEnv, spawn_workers};
use t4_android_host::session::{App, Flow};
use t4_android_host::term::{Painter, TerminalGuard};

fn main() {
    if let Err(error) = run() {
        eprintln!("t4-android-host: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let workers = spawn_workers(ToolEnv::from_env())?;
    let _guard = TerminalGuard::enter()?;
    let mut app = App::new(workers);
    let (cols, rows) = terminal::size().unwrap_or((80, 24));
    app.resize(cols, rows);
    app.start(true);
    let mut painter = Painter::default();
    let mut out = io::stdout();
    loop {
        while let Some(event) = app.poll_event() {
            app.handle_event(event, Instant::now());
        }
        let now = Instant::now();
        app.tick(now);
        let (cols, rows) = app.size();
        if let Some(render) = app.render() {
            painter
                .paint(&mut out, render, cols, rows)
                .map_err(|error| format!("Couldn't draw the screen: {error}"))?;
        }
        if event::poll(app.poll_timeout(Instant::now()))
            .map_err(|error| format!("Couldn't read terminal events: {error}"))?
        {
            let event =
                event::read().map_err(|error| format!("Couldn't read terminal events: {error}"))?;
            let now = Instant::now();
            match event {
                Event::Key(key) => {
                    if app.handle_key(key, now) == Flow::Quit {
                        break;
                    }
                }
                Event::Mouse(mouse) => {
                    app.handle_mouse(mouse.kind, mouse.column, mouse.row, now);
                }
                Event::Resize(new_cols, new_rows) => app.resize(new_cols, new_rows),
                Event::FocusGained => app.set_focus(true),
                Event::FocusLost => app.set_focus(false),
                _ => {}
            }
        }
    }
    Ok(())
}
