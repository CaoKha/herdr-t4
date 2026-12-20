use std::io::Write as _;

use crate::render::{ImageRect, cursor_to};

const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const CHUNK: usize = 4096;

pub const IMAGE_ID: u32 = 1;

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let value = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((value >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() == 3 {
            TABLE[(value & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn kitty_clear(image_id: u32) -> Vec<u8> {
    format!("\x1b_Ga=d,d=I,i={image_id};\x1b\\").into_bytes()
}

pub fn kitty_draw(image_id: u32, png: &[u8], rect: ImageRect) -> Vec<u8> {
    let mut out = kitty_clear(image_id);
    out.extend_from_slice(cursor_to(rect.col, rect.row).as_bytes());
    let encoded = base64_encode(png);
    let total = encoded.len().div_ceil(CHUNK);
    for (index, chunk) in encoded.as_bytes().chunks(CHUNK).enumerate() {
        let more = u8::from(index + 1 < total);
        if index == 0 {
            write!(
                out,
                "\x1b_Ga=T,f=100,t=d,i={image_id},c={},r={},C=1,q=2,m={more};",
                rect.cols, rect.rows
            )
            .expect("writing to Vec<u8> cannot fail");
        } else {
            write!(out, "\x1b_Gm={more};").expect("writing to Vec<u8> cannot fail");
        }
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_base64_with_padding() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
    }

    #[test]
    fn splits_large_png_into_kitty_chunks() {
        let png = vec![7u8; 4000];
        let rect = ImageRect {
            col: 2,
            row: 3,
            cols: 30,
            rows: 40,
        };
        let out = String::from_utf8(kitty_draw(1, &png, rect)).unwrap();
        assert!(out.starts_with("\x1b_Ga=d,d=I,i=1;\x1b\\\x1b[4;3H"));
        assert!(out.contains("\x1b_Ga=T,f=100,t=d,i=1,c=30,r=40,C=1,q=2,m=1;"));
        let first = out.find("m=1;").unwrap() + 4;
        let first_end = out[first..].find("\x1b\\").unwrap() + first;
        assert_eq!(first_end - first, CHUNK);
        let second = out.find("\x1b_Gm=0;").unwrap() + 7;
        let second_end = out[second..].find("\x1b\\").unwrap() + second;
        assert_eq!(second_end - second, 5336 - CHUNK);
    }

    #[test]
    fn sends_a_single_chunk_and_clears_images() {
        assert_eq!(
            String::from_utf8(kitty_clear(7)).unwrap(),
            "\x1b_Ga=d,d=I,i=7;\x1b\\"
        );
        let rect = ImageRect {
            col: 1,
            row: 2,
            cols: 3,
            rows: 4,
        };
        let out = String::from_utf8(kitty_draw(2, b"hi", rect)).unwrap();
        assert_eq!(
            out,
            "\x1b_Ga=d,d=I,i=2;\x1b\\\x1b[3;2H\x1b_Ga=T,f=100,t=d,i=2,c=3,r=4,C=1,q=2,m=0;aGk=\x1b\\"
        );
    }
}
