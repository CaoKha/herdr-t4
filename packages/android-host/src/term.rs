use std::io::{self, Write};

use crossterm::cursor::{Hide, Show};
use crossterm::event::{
    DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

use crate::kitty::{IMAGE_ID, kitty_clear, kitty_draw};
use crate::render::render_text;
use crate::session::Render;

pub struct TerminalGuard;

fn restore_terminal() {
    let mut out = io::stdout();
    let _ = out.write_all(&kitty_clear(IMAGE_ID));
    let _ = execute!(
        out,
        DisableFocusChange,
        DisableMouseCapture,
        Show,
        LeaveAlternateScreen
    );
    let _ = disable_raw_mode();
}

impl TerminalGuard {
    pub fn enter() -> Result<Self, String> {
        enable_raw_mode().map_err(|error| format!("Couldn't enable raw mode: {error}"))?;
        let mut out = io::stdout();
        if let Err(error) = execute!(
            out,
            EnterAlternateScreen,
            Hide,
            EnableMouseCapture,
            EnableFocusChange
        ) {
            let _ = disable_raw_mode();
            return Err(format!("Couldn't set up the terminal: {error}"));
        }
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore_terminal();
            previous(info);
        }));
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

#[derive(Default)]
pub struct Painter {
    image_drawn: bool,
    last_header: Option<Vec<String>>,
    last_size: Option<(u16, u16)>,
}

impl Painter {
    pub fn paint<W: Write>(
        &mut self,
        out: &mut W,
        render: Render<'_>,
        cols: u16,
        rows: u16,
    ) -> io::Result<()> {
        match render {
            Render::Text(lines) => {
                if self.image_drawn {
                    out.write_all(&kitty_clear(IMAGE_ID))?;
                    self.image_drawn = false;
                }
                out.write_all(&render_text(&lines, cols, rows))?;
                self.last_header = None;
                self.last_size = None;
            }
            Render::Attached {
                header,
                frame,
                rect,
            } => {
                let size = (cols, rows);
                let header_changed = self.last_header.as_ref() != Some(&header)
                    || self.last_size != Some(size)
                    || !self.image_drawn;
                if header_changed {
                    out.write_all(&render_text(&header, cols, rows))?;
                }
                out.write_all(&kitty_draw(IMAGE_ID, &frame.png, rect))?;
                self.image_drawn = true;
                self.last_header = Some(header);
                self.last_size = Some(size);
            }
        }
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{DeviceSize, ImageRect};
    use crate::runtime::Frame;

    fn frame() -> Frame {
        Frame {
            png: b"png".to_vec(),
            size: DeviceSize {
                width: 1080,
                height: 2400,
            },
        }
    }

    fn paint(painter: &mut Painter, render: Render<'_>) -> String {
        let mut out = Vec::new();
        painter.paint(&mut out, render, 80, 24).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn paints_text_frame_updates_and_clears_the_image_on_text() {
        let mut painter = Painter::default();
        let first = paint(&mut painter, Render::Text(vec!["hello".to_owned()]));
        assert!(first.contains("hello"));
        assert!(first.starts_with("\x1b[2J"));
        let frame = frame();
        let rect = ImageRect {
            col: 1,
            row: 2,
            cols: 10,
            rows: 20,
        };
        let attached = paint(
            &mut painter,
            Render::Attached {
                header: vec!["header".to_owned()],
                frame: &frame,
                rect,
            },
        );
        assert!(attached.contains("header"));
        assert!(attached.contains("a=T,f=100,t=d,i=1,c=10,r=20"));
        let update = paint(
            &mut painter,
            Render::Attached {
                header: vec!["header".to_owned()],
                frame: &frame,
                rect,
            },
        );
        assert!(!update.contains("\x1b[2J"));
        assert!(update.contains("a=d,d=I,i=1"));
        let text = paint(&mut painter, Render::Text(vec!["bye".to_owned()]));
        assert!(text.starts_with("\x1b_Ga=d,d=I,i=1;\x1b\\"));
        assert!(text.contains("bye"));
    }
}
