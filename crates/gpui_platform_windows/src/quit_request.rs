//! The part of `WM_QUERYENDSESSION` that needs no Win32: which queries are answered without asking, what the app's
//! answer becomes, which reason the system lists, and when a later reply may be delivered.

use std::cell::{Cell, RefCell};

use gpui::QuitReply;

/// `ENDSESSION_CLOSEAPP` and `ENDSESSION_CRITICAL`: an installer closing the app, or a shutdown that cannot wait.
const MUST_ALLOW: u32 = 0x0000_0001 | 0x4000_0000;

/// The answer to `WM_QUERYENDSESSION`: `TRUE` lets the session end, `FALSE` refuses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Allow,
    Refuse,
}

#[derive(Default)]
pub(crate) struct QuitRequests {
    app_started: Cell<bool>,
    later_outstanding: Cell<bool>,
    reason_shown: Cell<bool>,
    reason: RefCell<Option<String>>,
}

impl QuitRequests {
    /// Sticky: `quit()` can run twice, and a query may arrive while the process is ending.
    pub(crate) fn app_started_quit(&self) {
        self.app_started.set(true);
    }

    /// Whether the app is asked: not for a quit it started itself, an installer or a shutdown that cannot wait.
    pub(crate) fn asks_the_app(&self, flags: u32) -> bool {
        !self.app_started.get() && flags & MUST_ALLOW == 0
    }

    /// A refused session can't wait for the app's question, so Later and Cancel both refuse; only Later owes a reply.
    pub(crate) fn answered(&self, reply: QuitReply) -> Verdict {
        match reply {
            QuitReply::Now => Verdict::Allow,
            QuitReply::Later => {
                // Only a Later sets the flag: a second query answered Cancel must not forget the first one's reply.
                self.later_outstanding.set(true);
                Verdict::Refuse
            }
            QuitReply::Cancel => Verdict::Refuse,
        }
    }

    /// `true` once per `Later`: a reply with none outstanding is a stray.
    pub(crate) fn take_due_reply(&self) -> bool {
        self.later_outstanding.take()
    }

    /// The app's words for the shutdown screen; none, or blank, leaves Windows its generic text for the app.
    pub(crate) fn set_reason(&self, reason: &str) {
        let reason = reason.trim();
        *self.reason.borrow_mut() = (!reason.is_empty()).then(|| reason.to_owned());
    }

    /// The reason to register with the system for a refusal, if the app gave one.
    pub(crate) fn reason(&self) -> Option<String> {
        self.reason.borrow().clone()
    }

    /// Records that a block reason is registered, so something clears it.
    pub(crate) fn reason_shown(&self) {
        self.reason_shown.set(true);
    }

    /// `true` while a block reason is registered, and forgets it: the caller destroys it.
    pub(crate) fn take_reason_shown(&self) -> bool {
        self.reason_shown.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGOFF: u32 = 0x8000_0000;
    const CLOSEAPP: u32 = 0x0000_0001;
    const CRITICAL: u32 = 0x4000_0000;

    #[test]
    fn a_logoff_or_shutdown_asks_the_app() {
        let requests = QuitRequests::default();
        assert!(requests.asks_the_app(0));
        assert!(requests.asks_the_app(LOGOFF));
    }

    #[test]
    fn an_installer_and_a_critical_shutdown_are_allowed_without_asking() {
        let requests = QuitRequests::default();
        assert!(!requests.asks_the_app(CLOSEAPP));
        assert!(!requests.asks_the_app(CRITICAL));
        assert!(!requests.asks_the_app(CRITICAL | LOGOFF));
    }

    #[test]
    fn a_quit_the_app_started_is_never_asked_about() {
        let requests = QuitRequests::default();
        requests.app_started_quit();
        requests.app_started_quit();
        assert!(!requests.asks_the_app(0), "decided, and stays decided");
        assert!(!requests.asks_the_app(LOGOFF));
    }

    #[test]
    fn now_allows_and_later_and_cancel_refuse() {
        let requests = QuitRequests::default();
        assert_eq!(requests.answered(QuitReply::Now), Verdict::Allow);
        assert_eq!(requests.answered(QuitReply::Cancel), Verdict::Refuse);
        assert!(!requests.take_due_reply(), "Now and Cancel owe nothing");
        assert_eq!(requests.answered(QuitReply::Later), Verdict::Refuse);
    }

    #[test]
    fn a_reply_is_due_once_per_later_and_never_otherwise() {
        let requests = QuitRequests::default();
        assert!(!requests.take_due_reply(), "nothing was asked");
        requests.answered(QuitReply::Later);
        assert!(requests.take_due_reply());
        assert!(!requests.take_due_reply(), "the second reply is a stray");
    }

    #[test]
    fn a_later_survives_a_second_query_that_is_cancelled() {
        let requests = QuitRequests::default();
        requests.answered(QuitReply::Later);
        requests.answered(QuitReply::Cancel);
        assert!(
            requests.take_due_reply(),
            "the first query is still waiting"
        );
    }

    #[test]
    fn the_block_reason_is_cleared_once() {
        let requests = QuitRequests::default();
        assert!(!requests.take_reason_shown(), "none registered");
        requests.reason_shown();
        assert!(requests.take_reason_shown());
        assert!(!requests.take_reason_shown(), "already cleared");
    }

    #[test]
    fn the_reason_is_the_apps_text_or_nothing() {
        let requests = QuitRequests::default();
        assert_eq!(requests.reason(), None, "the app gave none");
        requests.set_reason("  Torrents are waiting to be added  ");
        assert_eq!(
            requests.reason().as_deref(),
            Some("Torrents are waiting to be added")
        );
        requests.set_reason("   ");
        assert_eq!(requests.reason(), None, "a blank text is no text");
    }
}
