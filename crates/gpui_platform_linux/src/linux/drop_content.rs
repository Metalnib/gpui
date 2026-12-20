//! What a drag from another application carries, decided apart from X11 and Wayland.

use std::path::PathBuf;

use gpui::{ExternalPaths, ExternalText, FileDropEvent, Pixels, Point};
use smallvec::SmallVec;
use url::Url;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DropContent {
    Files(SmallVec<[PathBuf; 2]>),
    Text(String),
    Nothing,
}

impl DropContent {
    /// Reads `data`, a `text/uri-list` when `uri_list` and UTF-8 text otherwise. Only a URI list holds files, which win
    /// over its other URIs; text counts only for a window that accepts it.
    pub(crate) fn read(data: &[u8], uri_list: bool, accepts_text: bool) -> Self {
        let Ok(text) = std::str::from_utf8(data) else {
            return Self::Nothing;
        };
        let text = text.trim_end_matches('\0');
        // RFC 2483: CRLF-separated URIs, and lines starting with `#` are comments.
        let lines = || {
            text.lines()
                .map(str::trim)
                .filter(move |line| !line.is_empty() && !(uri_list && line.starts_with('#')))
        };
        let paths: SmallVec<[PathBuf; 2]> = lines()
            .filter(|_| uri_list)
            .filter_map(|line| Url::parse(line).ok())
            .filter(|url| url.scheme() == "file")
            .filter_map(|url| url.to_file_path().ok())
            .collect();
        if !paths.is_empty() {
            Self::Files(paths)
        } else if !accepts_text || lines().next().is_none() {
            Self::Nothing
        } else if uri_list {
            Self::Text(lines().collect::<Vec<_>>().join("\n"))
        } else {
            Self::Text(text.to_owned())
        }
    }

    /// The event that starts the drop in the window, if there is anything to drop.
    pub(crate) fn entered(self, position: Point<Pixels>) -> Option<FileDropEvent> {
        match self {
            Self::Files(paths) => Some(FileDropEvent::Entered {
                position,
                paths: ExternalPaths(paths),
            }),
            Self::Text(text) => Some(FileDropEvent::TextEntered {
                position,
                text: ExternalText(text.into()),
            }),
            Self::Nothing => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(paths: &[&str]) -> DropContent {
        DropContent::Files(paths.iter().map(PathBuf::from).collect())
    }

    #[test]
    fn files_win_over_text_and_links_are_text_only_where_text_is_accepted() {
        let files_and_link =
            b"# from a file manager\r\nfile:///tmp/a%20b.torrent\r\nhttps://example.org/c\r\n";
        for accepts_text in [false, true] {
            assert_eq!(
                DropContent::read(files_and_link, true, accepts_text),
                files(&["/tmp/a b.torrent"])
            );
        }

        let links = b"magnet:?xt=urn:btih:0123\r\nhttps://example.org/a.torrent\r\n";
        assert_eq!(
            DropContent::read(links, true, true),
            DropContent::Text("magnet:?xt=urn:btih:0123\nhttps://example.org/a.torrent".into())
        );
        assert_eq!(DropContent::read(links, true, false), DropContent::Nothing);
    }

    #[test]
    fn text_is_dropped_as_written_and_an_empty_drag_drops_nothing() {
        let text = "a < b & c\nsecond line";
        assert_eq!(
            DropContent::read(text.as_bytes(), false, true),
            DropContent::Text(text.into())
        );
        assert_eq!(
            DropContent::read(text.as_bytes(), false, false),
            DropContent::Nothing
        );
        let file_url_text = "file:///tmp/a.torrent\nis the one";
        assert_eq!(
            DropContent::read(file_url_text.as_bytes(), false, true),
            DropContent::Text(file_url_text.into())
        );
        assert_eq!(
            DropContent::read(b"# only a comment\r\n", true, true),
            DropContent::Nothing
        );
        assert_eq!(DropContent::read(b"\0", false, true), DropContent::Nothing);
        assert_eq!(
            DropContent::read(&[0xff, 0xfe], false, true),
            DropContent::Nothing
        );
        assert!(DropContent::Nothing.entered(Point::default()).is_none());
    }
}
