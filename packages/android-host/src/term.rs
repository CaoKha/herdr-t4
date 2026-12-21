use std::io::{self, Write};

use crossterm::cursor::{Hide, Show};
use crossterm::event::{
    DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

use crate::kitty::{IMAGE_ALT_ID, IMAGE_ID, kitty_clear, kitty_draw};
use crate::render::{render_header, render_text};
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
    active_image: Option<u32>,
    last_header: Option<Vec<String>>,
    last_size: Option<(u16, u16)>,
    last_png: Option<Vec<u8>>,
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
                if let Some(image) = self.active_image.take() {
                    out.write_all(&kitty_clear(image))?;
                }
                out.write_all(&render_text(&lines, cols, rows))?;
                self.last_header = None;
                self.last_size = None;
                self.last_png = None;
            }
            Render::Attached {
                header,
                frame,
                rect,
            } => {
                let size = (cols, rows);
                let active = self.active_image.is_some();
                let header_changed = self.last_header.as_ref() != Some(&header)
                    || self.last_size != Some(size)
                    || !active;
                if header_changed {
                    if active && self.last_size == Some(size) {
                        out.write_all(&render_header(&header, cols))?;
                    } else {
                        out.write_all(&render_text(&header, cols, rows))?;
                    }
                }
                let frame_changed = !active
                    || self.last_size != Some(size)
                    || self.last_png.as_deref() != Some(frame.png.as_slice());
                if frame_changed {
                    let image = if active {
                        if self.active_image == Some(IMAGE_ID) {
                            IMAGE_ALT_ID
                        } else {
                            IMAGE_ID
                        }
                    } else {
                        IMAGE_ID
                    };
                    out.write_all(&kitty_draw(image, &frame.png, rect))?;
                    if let Some(old) = self.active_image {
                        out.write_all(&kitty_clear(old))?;
                    }
                    self.active_image = Some(image);
                    self.last_png = Some(frame.png.clone());
                }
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
    fn alternates_image_ids_and_only_redraws_changed_frames() {
        let mut painter = Painter::default();
        let first = paint(&mut painter, Render::Text(vec!["hello".to_owned()]));
        assert!(first.contains("hello"));
        assert!(first.starts_with("\x1b[2J"));
        let base = frame();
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
                frame: &base,
                rect,
            },
        );
        assert!(attached.contains("header"));
        assert!(attached.contains("a=T,f=100,t=d,i=1,c=10,r=20"));
        let same = paint(
            &mut painter,
            Render::Attached {
                header: vec!["header".to_owned()],
                frame: &base,
                rect,
            },
        );
        assert!(same.is_empty());
        let header = paint(
            &mut painter,
            Render::Attached {
                header: vec!["new header".to_owned()],
                frame: &base,
                rect,
            },
        );
        assert!(header.contains("new header"));
        assert!(!header.contains("\x1b[2J"));
        assert!(!header.contains("a=T"));
        assert!(!header.contains("a=d"));
        let mut changed = frame();
        changed.png.push(9);
        let update = paint(
            &mut painter,
            Render::Attached {
                header: vec!["new header".to_owned()],
                frame: &changed,
                rect,
            },
        );
        let transmit = update.find("a=T,f=100,t=d,i=2").expect("transmit new id");
        let clear = update.find("a=d,d=I,i=1").expect("clear old id");
        assert!(transmit < clear);
        assert!(!update.contains("\x1b[2J"));
        let mut resized_out = Vec::new();
        painter
            .paint(
                &mut resized_out,
                Render::Attached {
                    header: vec!["new header".to_owned()],
                    frame: &changed,
                    rect,
                },
                100,
                30,
            )
            .unwrap();
        let resized = String::from_utf8(resized_out).unwrap();
        assert!(resized.contains("\x1b[2J"));
        assert!(!resized.contains("\x1b[2K"));
        let transmit = resized.find("a=T,f=100,t=d,i=1").expect("transmit new id");
        let clear = resized.find("a=d,d=I,i=2").expect("clear old id");
        assert!(transmit < clear);
        let text = paint(&mut painter, Render::Text(vec!["bye".to_owned()]));
        assert!(text.starts_with("\x1b_Ga=d,d=I,i=1;\x1b\\"));
        assert!(text.contains("bye"));
    }
}
