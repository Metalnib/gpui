//! The part of `applicationShouldTerminate:` that needs no AppKit: what it returns, and when a later reply may be sent.

use gpui::QuitReply;
use objc2_app_kit::NSApplicationTerminateReply;

/// `NSTerminateCancel`, `NSTerminateNow` and `NSTerminateLater`.
pub(crate) fn terminate_reply(reply: QuitReply) -> NSApplicationTerminateReply {
    match reply {
        QuitReply::Cancel => NSApplicationTerminateReply::TerminateCancel,
        QuitReply::Now => NSApplicationTerminateReply::TerminateNow,
        QuitReply::Later => NSApplicationTerminateReply::TerminateLater,
    }
}

#[derive(Default)]
pub(crate) struct QuitRequests {
    app_started: bool,
    later_outstanding: bool,
}

impl QuitRequests {
    /// Sticky: `quit()` can run twice, and AppKit asks again at the second `terminate:`; the process is ending.
    pub(crate) fn app_started_quit(&mut self) {
        self.app_started = true;
    }

    /// A quit the app started is already decided, so the delegate answers it without asking.
    pub(crate) fn is_decided(&self) -> bool {
        self.app_started
    }

    /// The reply AppKit gets for the app's answer; a `Later` makes one reply due.
    pub(crate) fn answered(&mut self, reply: QuitReply) -> NSApplicationTerminateReply {
        // Only a Later sets the flag: a second request answered Cancel must not forget the first one's reply.
        self.later_outstanding |= reply == QuitReply::Later;
        terminate_reply(reply)
    }

    /// `true` once per `Later`: a reply with none outstanding would reach AppKit as a stray.
    pub(crate) fn take_due_reply(&mut self) -> bool {
        std::mem::take(&mut self.later_outstanding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codes_are_the_ones_appkit_names() {
        assert_eq!(
            [QuitReply::Cancel, QuitReply::Now, QuitReply::Later]
                .map(|reply| terminate_reply(reply).0),
            [0, 1, 2]
        );
    }

    #[test]
    fn a_quit_the_app_started_stays_decided() {
        let mut requests = QuitRequests::default();
        assert!(!requests.is_decided());
        requests.app_started_quit();
        requests.app_started_quit();
        assert!(
            requests.is_decided(),
            "the second terminate: is decided too"
        );
    }

    #[test]
    fn a_reply_is_due_once_per_later_and_never_otherwise() {
        let mut requests = QuitRequests::default();
        assert!(!requests.take_due_reply(), "nothing was asked");

        assert_eq!(requests.answered(QuitReply::Now).0, 1);
        assert_eq!(requests.answered(QuitReply::Cancel).0, 0);
        assert!(!requests.take_due_reply(), "Now and Cancel owe nothing");

        assert_eq!(requests.answered(QuitReply::Later).0, 2);
        assert!(requests.take_due_reply());
        assert!(!requests.take_due_reply(), "the second reply is a stray");
    }

    #[test]
    fn a_later_survives_a_second_request_that_is_cancelled() {
        let mut requests = QuitRequests::default();
        requests.answered(QuitReply::Later);
        requests.answered(QuitReply::Cancel);
        assert!(
            requests.take_due_reply(),
            "the first request is still waiting"
        );
    }
}
