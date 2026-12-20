//! Devin cites files in its replies as `<ref_file file="…" />` and `<ref_snippet file="…" lines="…" />`: the chat shows
//! them as Markdown links. A reply streams in chunks and a chunk may end inside a tag: that part waits for the next.
const TAGS: [&str; 2] = ["<ref_file", "<ref_snippet"];

#[derive(Debug, Default)]
pub struct Refs {
    held: String,
}

impl Refs {
    /// What of the reply can show now.
    pub fn push(&mut self, chunk: &str) -> String {
        let mut text = std::mem::take(&mut self.held);
        text.push_str(chunk);
        if let Some(at) = open_tag(&text) {
            self.held = text.split_off(at);
        }
        rewrite(&text)
    }

    /// What waited, at the reply's end: a tag never closed shows as it came.
    pub fn flush(&mut self) -> String {
        std::mem::take(&mut self.held)
    }
}

/// Where a ref tag the text ends inside begins.
fn open_tag(text: &str) -> Option<usize> {
    let at = text.rfind('<')?;
    let tail = &text[at..];
    let open = !tail.contains('>') && TAGS.iter().any(|t| tail.starts_with(t) || t.starts_with(tail));
    open.then_some(at)
}

fn rewrite(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<ref_") {
        out.push_str(&rest[..at]);
        let tag = &rest[at..];
        let Some(end) = tag.find('>') else {
            out.push_str(tag);
            return out;
        };
        match link(&tag[..end]) {
            Some(link) => out.push_str(&link),
            None => out.push_str(&tag[..=end]),
        }
        rest = &tag[end + 1..];
    }
    out.push_str(rest);
    out
}

/// `<ref_file file="/a/b.rs" /` → `[b.rs](</a/b.rs>)`; the angle brackets keep a path with spaces in one piece.
fn link(tag: &str) -> Option<String> {
    let attrs = TAGS.iter().find_map(|t| tag.strip_prefix(t))?;
    if !attrs.starts_with(char::is_whitespace) {
        return None;
    }
    let file = attr(attrs, "file")?;
    let name = file.rsplit('/').next().unwrap_or(file);
    Some(match attr(attrs, "lines") {
        Some(lines) => format!("[{name}:{lines}](<{file}>)"),
        None => format!("[{name}](<{file}>)"),
    })
}

fn attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let at = attrs.match_indices(&format!("{key}=\"")).find(|(i, _)| attrs[..*i].ends_with(char::is_whitespace))?.0 + key.len() + 2;
    let len = attrs[at..].find('"')?;
    Some(&attrs[at..at + len])
}

#[cfg(test)]
mod tests {
    use super::Refs;

    #[test]
    fn a_tag_cut_across_chunks_shows_once_whole() {
        let mut refs = Refs::default();
        let shown: String = ["See <ref_file file=\"/a b/review.md\" /> and <ref_sni", "ppet file=\"/x/y.py\" lines=\"3-9\" />, then <ref_file file=\"/z", ".md\" /> done <b>x</b>."]
            .iter()
            .map(|c| refs.push(c))
            .collect();
        assert_eq!(shown + &refs.flush(), "See [review.md](</a b/review.md>) and [y.py:3-9](</x/y.py>), then [z.md](</z.md>) done <b>x</b>.");
    }

    #[test]
    fn a_tag_never_closed_shows_as_it_came() {
        let mut refs = Refs::default();
        assert_eq!(refs.push("end <ref_file file=\"/a"), "end ");
        assert_eq!(refs.flush(), "<ref_file file=\"/a");
    }
}
