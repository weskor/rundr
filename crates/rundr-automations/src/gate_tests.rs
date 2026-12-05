//! What a refusal offers, as the tables say it: what a person's refused send may be answered with, and what a waiting row offers.

use crate::gate::{Ask, Cause, headline_subject, options};

const ALL: [Cause; 10] = [
    Cause::Asks(Ask::Permission),
    Cause::Asks(Ask::Choice),
    Cause::Asks(Ask::Pager),
    Cause::Working,
    Cause::Unknown,
    Cause::NotAgent,
    Cause::Gap,
    Cause::Retry,
    Cause::Away,
    Cause::Asks(Ask::Secret),
];

/// The harm: "send anyway" for something that asks. It is only for a terminal the core has no word for, never where typing could answer a dialog.
#[test]
fn a_refused_send_can_be_sent_anyway_only_where_rundr_merely_cannot_tell() {
    for cause in ALL {
        let o = options(cause);
        assert!(o.copy, "{cause:?}: the text can always be copied");
        assert_eq!(o.anyway, matches!(cause, Cause::Unknown | Cause::NotAgent), "{cause:?}");
    }
}

#[test]
fn a_waiting_row_offers_what_could_change_it() {
    for cause in ALL {
        let o = cause.offers();
        match cause {
            Cause::Gap | Cause::Retry | Cause::Working => assert!(o.deliver_now && !o.show_terminal, "{cause:?}: trying again could work"),
            Cause::Asks(_) | Cause::Unknown | Cause::NotAgent => assert!(!o.deliver_now && o.show_terminal, "{cause:?}: something there is in the way"),
            Cause::Away => assert!(!o.deliver_now && !o.show_terminal, "{cause:?}: nothing can be done from the terminal"),
        }
    }
}

#[test]
fn the_dialogs_first_line_says_who_it_is_about() {
    let subject = headline_subject("Claude Code", "herdr-core");
    assert_eq!(Cause::Asks(Ask::Permission).headline(&subject), "Claude Code in herdr-core is asking for permission");
    assert_eq!(headline_subject("Claude Code", ""), "Claude Code");
    assert!(Cause::Unknown.headline(&subject).starts_with("The terminal service has no status for this terminal"));
}
