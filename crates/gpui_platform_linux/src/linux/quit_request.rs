//! A logout or shutdown, through the XDG Inhibit portal's session monitor: the app is asked at `QueryEnd`, and a
//! refusal becomes a logout inhibition with the app's reason, which the desktop lists in its end-session dialog.

use std::cell::{Cell, RefCell};

use ashpd::desktop::{
    Request,
    inhibit::{CreateMonitorOptions, InhibitFlags, InhibitOptions, InhibitProxy, SessionState},
};
use ashpd::enumflags2::BitFlags;
use calloop::channel::Sender;
use futures::{StreamExt as _, channel::mpsc::UnboundedReceiver};
use gpui::QuitReply;

/// The session monitor's news, for the main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionEvent {
    /// The session is about to end; the portal waits a second for the response.
    QueryEnd,
    /// The logout was cancelled, or never started.
    Running,
    /// The session is ending, whatever the app answered.
    Ending,
}

/// What the main loop asks of the portal, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PortalCommand {
    /// Hold the logout back, with the reason the desktop lists next to the app, if the app gave one.
    Inhibit(Option<String>),
    Respond,
    Release,
}

/// What a reply to a `Later` leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Settled {
    pub(crate) release: bool,
    pub(crate) quit: bool,
}

/// The rules, apart from D-Bus: who is asked, when the inhibition is taken and when it goes.
#[derive(Default)]
pub(crate) struct QuitRequests {
    app_started: Cell<bool>,
    later_outstanding: Cell<bool>,
    inhibited: Cell<bool>,
    ending: Cell<bool>,
    reason: RefCell<Option<String>>,
}

impl QuitRequests {
    /// Sticky: a query may arrive while the app is already on its way out.
    pub(crate) fn app_started_quit(&self) {
        self.app_started.set(true);
    }

    /// `QueryEnd`: whether the app is asked; a quit it started is only acknowledged.
    pub(crate) fn query_end(&self) -> bool {
        self.ending.set(true);
        !self.app_started.get()
    }

    /// A new `QueryEnd` with no `Later` open: whether an inhibition never released goes first (xdg-desktop-portal-kde
    /// `src/inhibit.cpp`, master read 2026-12-20: its session state never returns to `Running`).
    pub(crate) fn release_stale(&self) -> bool {
        !self.later_outstanding.get() && self.inhibited.take()
    }

    /// Whether to inhibit before the response: Later and Cancel both refuse, and only Later owes a reply.
    pub(crate) fn answered(&self, reply: QuitReply) -> bool {
        match reply {
            QuitReply::Now => false,
            QuitReply::Later => {
                self.later_outstanding.set(true);
                !self.inhibited.replace(true)
            }
            QuitReply::Cancel => !self.inhibited.replace(true),
        }
    }

    /// The session runs again: whether the inhibition goes now (a `Later` keeps it until the app replies).
    pub(crate) fn session_running(&self) -> bool {
        self.ending.set(false);
        self.release_if_settled()
    }

    /// The app's reply; a stray settles nothing. A "stay" keeps the inhibition while the dialog still waits.
    pub(crate) fn replied(&self, quit: bool) -> Settled {
        if !self.later_outstanding.take() {
            return Settled::default();
        }
        if quit {
            // No release first: the exit drops the bus connection, and the portal closes the inhibition then.
            self.inhibited.set(false);
            return Settled {
                release: false,
                quit: true,
            };
        }
        Settled {
            release: self.release_if_settled(),
            quit: false,
        }
    }

    /// `Ending`: whether the app must quit, so its quit hooks run before the session goes, even with a `Later` open.
    pub(crate) fn session_ending(&self) -> bool {
        !self.app_started.get()
    }

    /// The app's text for the next inhibition; a blank text is none.
    pub(crate) fn set_reason(&self, reason: &str) {
        let reason = reason.trim();
        *self.reason.borrow_mut() = (!reason.is_empty()).then(|| reason.to_owned());
    }

    pub(crate) fn reason(&self) -> Option<String> {
        self.reason.borrow().clone()
    }

    fn release_if_settled(&self) -> bool {
        let settled = !self.later_outstanding.get() && !self.ending.get();
        settled && self.inhibited.take()
    }
}

/// Watches the session until the main loop goes away; an error means logouts go unasked.
pub(crate) async fn watch_session(
    events: Sender<SessionEvent>,
    mut commands: UnboundedReceiver<PortalCommand>,
) -> anyhow::Result<()> {
    let proxy = InhibitProxy::new().await?;
    // Subscribed before the monitor exists, so no state change is missed.
    let states = proxy.receive_state_changed().await?.fuse();
    futures::pin_mut!(states);
    let session = proxy
        .create_monitor(None, CreateMonitorOptions::default())
        .await?;
    let mut inhibition: Option<Request<()>> = None;
    loop {
        futures::select! {
            state = states.next() => {
                let Some(state) = state else {
                    log::warn!("the portal's session state stream ended, so a logout won't ask the app");
                    return Ok(());
                };
                let event = match state.session_state() {
                    SessionState::QueryEnd => SessionEvent::QueryEnd,
                    SessionState::Running => SessionEvent::Running,
                    SessionState::Ending => SessionEvent::Ending,
                };
                if events.send(event).is_err() {
                    return Ok(());
                }
            }
            command = commands.next() => {
                let Some(command) = command else { return Ok(()) };
                match command {
                    PortalCommand::Inhibit(reason) => {
                        let options = InhibitOptions::default().set_reason(reason.as_deref());
                        match proxy.inhibit(None, BitFlags::from(InhibitFlags::Logout), options).await {
                            Ok(request) => inhibition = Some(request),
                            Err(error) => log::warn!("the logout inhibition was refused: {error}"),
                        }
                    }
                    PortalCommand::Respond => {
                        if let Err(error) = proxy.query_end_response(&session).await {
                            log::warn!("the session monitor's response failed: {error}");
                        }
                    }
                    PortalCommand::Release => {
                        if let Some(request) = inhibition.take()
                            && let Err(error) = request.close().await
                        {
                            log::warn!("the logout inhibition could not be released: {error}");
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_only_responds_and_a_refusal_inhibits_once() {
        let requests = QuitRequests::default();
        assert!(requests.query_end());
        assert!(!requests.answered(QuitReply::Now));
        assert!(requests.answered(QuitReply::Cancel));
        assert!(!requests.answered(QuitReply::Later), "already inhibited");
    }

    #[test]
    fn a_cancel_is_released_when_the_session_runs_again_and_a_later_waits_for_its_reply() {
        let cancelled = QuitRequests::default();
        cancelled.query_end();
        cancelled.answered(QuitReply::Cancel);
        assert!(cancelled.session_running());
        assert!(!cancelled.session_running(), "released once");

        let no_running = QuitRequests::default();
        no_running.query_end();
        no_running.answered(QuitReply::Cancel);
        assert!(no_running.release_stale(), "the next QueryEnd releases it");
        assert!(!no_running.release_stale());

        let later = QuitRequests::default();
        later.query_end();
        later.answered(QuitReply::Later);
        assert!(!later.session_running(), "the question is still open");
        assert_eq!(
            later.replied(false),
            Settled {
                release: true,
                quit: false
            }
        );
    }

    #[test]
    fn staying_keeps_the_inhibition_while_the_dialog_waits_and_quitting_releases_it() {
        let stay = QuitRequests::default();
        stay.query_end();
        stay.answered(QuitReply::Later);
        assert_eq!(
            stay.replied(false),
            Settled::default(),
            "else the logout would carry on"
        );
        assert!(stay.session_running());

        let quit = QuitRequests::default();
        quit.query_end();
        quit.answered(QuitReply::Later);
        assert_eq!(
            quit.replied(true),
            Settled {
                release: false,
                quit: true
            },
            "the exit releases it"
        );
        assert!(quit.session_ending(), "an ending session quits the app");
        assert_eq!(
            quit.replied(true),
            Settled::default(),
            "a second reply is a stray"
        );
    }

    #[test]
    fn a_quit_the_app_started_is_not_asked_about() {
        let requests = QuitRequests::default();
        requests.app_started_quit();
        assert!(!requests.query_end());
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
