const CELL_ASPECT: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPoint {
    pub col: u16,
    pub row: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageRect {
    pub col: u16,
    pub row: u16,
    pub cols: u16,
    pub rows: u16,
}

impl ImageRect {
    pub fn contains(self, cell: CellPoint) -> bool {
        cell.col >= self.col
            && cell.row >= self.row
            && cell.col - self.col < self.cols
            && cell.row - self.row < self.rows
    }

    pub(crate) fn clamp(self, cell: CellPoint) -> CellPoint {
        CellPoint {
            col: cell
                .col
                .clamp(self.col, self.col + self.cols.saturating_sub(1)),
            row: cell
                .row
                .clamp(self.row, self.row + self.rows.saturating_sub(1)),
        }
    }
}

pub fn cursor_to(col: u16, row: u16) -> String {
    format!("\x1b[{};{}H", row + 1, col + 1)
}

pub fn fit_image(cols: u16, rows: u16, header_rows: u16, device: DeviceSize) -> Option<ImageRect> {
    if cols == 0 || device.width == 0 || device.height == 0 {
        return None;
    }
    let available_rows = rows.checked_sub(header_rows)?;
    if available_rows == 0 {
        return None;
    }
    let aspect = device.height as f64 / device.width as f64;
    let mut image_cols = cols as f64;
    let mut image_rows = (image_cols * aspect / CELL_ASPECT).round();
    if image_rows > available_rows as f64 {
        image_rows = available_rows as f64;
        image_cols = (image_rows * CELL_ASPECT / aspect).round();
    }
    let image_cols = (image_cols.round() as u32).clamp(1, cols as u32) as u16;
    let image_rows = (image_rows.round() as u32).clamp(1, available_rows as u32) as u16;
    Some(ImageRect {
        col: (cols - image_cols) / 2,
        row: header_rows + (available_rows - image_rows) / 2,
        cols: image_cols,
        rows: image_rows,
    })
}

fn clipped(line: &str, limit: usize) -> String {
    let mut clipped = String::new();
    let mut used = 0usize;
    for c in line.chars() {
        let c = if c.is_control() { ' ' } else { c };
        let width = if c.is_ascii() { 1 } else { 2 };
        if used + width > limit {
            break;
        }
        clipped.push(c);
        used += width;
    }
    clipped
}

pub fn render_text(lines: &[String], cols: u16, rows: u16) -> Vec<u8> {
    let mut out = Vec::from(b"\x1b[2J".as_slice());
    let limit = (cols as usize).saturating_sub(1);
    for (index, line) in lines.iter().take(rows as usize).enumerate() {
        out.extend_from_slice(cursor_to(0, index as u16).as_bytes());
        out.extend_from_slice(clipped(line, limit).as_bytes());
    }
    out
}

pub fn render_header(lines: &[String], cols: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let limit = (cols as usize).saturating_sub(1);
    for (index, line) in lines.iter().enumerate() {
        out.extend_from_slice(cursor_to(0, index as u16).as_bytes());
        out.extend_from_slice(b"\x1b[2K");
        out.extend_from_slice(clipped(line, limit).as_bytes());
    }
    out
}

pub fn png_size(png: &[u8]) -> Option<DeviceSize> {
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" || &png[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(png[20..24].try_into().ok()?);
    if width == 0 || height == 0 {
        return None;
    }
    Some(DeviceSize { width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_portrait_and_landscape_screens_in_cells_below_header() {
        let portrait = DeviceSize {
            width: 1080,
            height: 2400,
        };
        assert_eq!(
            fit_image(100, 50, 2, portrait),
            Some(ImageRect {
                col: 28,
                row: 2,
                cols: 43,
                rows: 48
            })
        );
        let landscape = DeviceSize {
            width: 2400,
            height: 1080,
        };
        assert_eq!(
            fit_image(40, 50, 2, landscape),
            Some(ImageRect {
                col: 0,
                row: 21,
                cols: 40,
                rows: 9
            })
        );
        assert_eq!(fit_image(0, 50, 2, portrait), None);
        assert_eq!(fit_image(100, 2, 2, portrait), None);
    }

    #[test]
    fn renders_clipped_lines_at_absolute_rows() {
        let lines = vec!["header".to_owned(), "0123456789".to_owned()];
        let out = String::from_utf8(render_text(&lines, 6, 3)).unwrap();
        assert_eq!(out, "\x1b[2J\x1b[1;1Hheade\x1b[2;1H01234");
        assert_eq!(cursor_to(0, 0), "\x1b[1;1H");
        assert_eq!(cursor_to(4, 9), "\x1b[10;5H");
    }

    #[test]
    fn rewrites_header_rows_without_clearing_the_screen() {
        let out =
            String::from_utf8(render_header(&["one".to_owned(), "two".to_owned()], 10)).unwrap();
        assert_eq!(out, "\x1b[1;1H\x1b[2Kone\x1b[2;1H\x1b[2Ktwo");
        assert_eq!(clipped("ab", 1), "a");
    }

    #[test]
    fn strips_controls_and_wide_characters_at_the_edge() {
        let lines = vec!["a\x1b[31mb".to_owned(), "ab界c".to_owned()];
        let out = String::from_utf8(render_text(&lines, 6, 2)).unwrap();
        assert_eq!(out, "\x1b[2J\x1b[1;1Ha [31\x1b[2;1Hab界c");
        let narrow = String::from_utf8(render_text(&["a界".to_owned()], 3, 1)).unwrap();
        assert_eq!(narrow, "\x1b[2J\x1b[1;1Ha");
    }

    #[test]
    fn renders_only_lines_that_fit_rows() {
        let out = String::from_utf8(render_text(&["a".to_owned(), "b".to_owned()], 10, 1)).unwrap();
        assert_eq!(out, "\x1b[2J\x1b[1;1Ha");
        assert_eq!(
            String::from_utf8(render_text(&[], 4, 4)).unwrap(),
            "\x1b[2J"
        );
    }

    #[test]
    fn reads_png_dimensions_from_ihdr() {
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&1080u32.to_be_bytes());
        png.extend_from_slice(&2400u32.to_be_bytes());
        assert_eq!(
            png_size(&png),
            Some(DeviceSize {
                width: 1080,
                height: 2400
            })
        );
        assert_eq!(png_size(b"not a png"), None);
    }
}
