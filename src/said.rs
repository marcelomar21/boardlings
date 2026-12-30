//! What the board itself tells the person about the T3 Code connection, and about signing in. The page translates by the code (`t3_<code>` and
//! `in_<code>` in `web/strings.js`); the sentence is for whoever reads the API.
use serde::{Serialize, Serializer};

/// `…Left`: Boardlings could not give the access back, so the person has to revoke it in T3 Code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Stranger,
    Unproven,
    Untrusted,
    OtherIssuer,
    Denied,
    Unfinished,
    NotReadOnly,
    NotReadOnlyLeft,
    NotKept,
    NotKeptLeft,
    TooSlow,
    RevokeThere,
    Ended,
    EndedLeft,
    Silent,
    Strange,
    // Only on the small page T3 Code comes back to.
    Done,
    OldLink,
    Failed,
}
impl Notice {
    const fn told(self) -> (&'static str, &'static str) {
        match self {
            Self::Stranger => ("stranger", "Another user of this computer answers at the address of T3 Code. Boardlings sent nothing there."),
            Self::Unproven => ("unproven", "Boardlings could not confirm in time that T3 Code runs as your user, so it sent nothing there. T3 Code may be busy, or another user of this computer may be using its address."),
            Self::Untrusted => ("untrusted", "The certificate of this address is expired, belongs to another name, or is not trusted by the computer of Boardlings. Boardlings sent nothing there."),
            Self::OtherIssuer => ("other_issuer", "The answer did not come from the T3 Code you connected. Try again."),
            Self::Denied => ("denied", "The connection was not approved in T3 Code."),
            Self::Unfinished => ("unfinished", "T3 Code did not finish the sign-in. Try again."),
            Self::NotReadOnly => ("not_read_only", "The approval gave more than Read only, so Boardlings refused it and gave the access back. Connect again. Right before you approve, check that “Read only” is still chosen: it can change after you type a code."),
            Self::NotReadOnlyLeft => ("not_read_only_left", "The approval gave more than Read only, so Boardlings refused it. Connect again. Right before you approve, check that “Read only” is still chosen: it can change after you type a code. The refused access is still open: revoke it in T3 Code, under Settings, Sharing & access."),
            Self::NotKept => ("not_kept", "Boardlings could not keep this connection. Boardlings gave the access back."),
            Self::NotKeptLeft => ("not_kept_left", "Boardlings could not keep this connection. Revoke it in T3 Code, under Settings, Sharing & access."),
            Self::TooSlow => ("too_slow", "The approval took more than ten minutes. Try again."),
            Self::RevokeThere => ("revoke_there", "T3 Code could not be reached. Revoke Boardlings there, under Settings, Sharing & access."),
            Self::Ended => ("ended", "T3 Code ended this connection. Connect again to keep watching."),
            Self::EndedLeft => ("ended_left", "T3 Code ended this connection. Connect again to keep watching. If Boardlings is still listed in T3 Code, revoke it there, under Settings, Sharing & access."),
            Self::Silent => ("silent", "T3 Code is not answering. Boardlings keeps trying."),
            Self::Strange => ("strange", "T3 Code answered in a way Boardlings does not understand. One of them may need an update."),
            Self::Done => ("done", "T3 Code is connected. You can close this tab and go back to the board."),
            Self::OldLink => ("old_link", "This sign-in link is not valid any more. Start again from the board."),
            Self::Failed => ("failed", "Something went wrong. Start again from the board."),
        }
    }
    pub const fn code(self) -> &'static str {
        self.told().0
    }
    pub const fn sentence(self) -> &'static str {
        self.told().1
    }
    /// Is there something the person still has to revoke in T3 Code?
    pub const fn left_access(self) -> bool {
        matches!(self, Self::NotReadOnlyLeft | Self::NotKeptLeft | Self::RevokeThere | Self::EndedLeft)
    }
}
impl Serialize for Notice {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

/// How a sign-in with an account ended. See `signin.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Welcome,
    OldLink,
    Denied,
    Silent,
    Refused,
    Unverified,
    NotListed,
    OtherAccount,
    Crowded,
    Failed,
}
impl Entry {
    const fn told(self) -> (&'static str, &'static str) {
        match self {
            Self::Welcome => ("welcome", "You are in. The board opens by itself."),
            Self::OldLink => ("old_link", "This sign-in was started in another browser, or more than ten minutes ago. Start again."),
            Self::Denied => ("denied", "The sign-in was not completed at your account."),
            Self::Silent => ("silent", "The service that checks accounts is not answering. Try again in a moment."),
            Self::Refused => ("refused", "The answer about your account could not be confirmed, so nobody was let in. Try again. If it goes on, tell an owner of this board."),
            Self::Unverified => ("unverified", "Your account did not say that this email address is verified. Verify it there, then try again."),
            Self::NotListed => ("not_listed", "This account is not on the list of this board. Ask an owner to add your email address, or use another account."),
            Self::OtherAccount => ("other_account", "This email address already came in with another account of your provider, so nobody was let in. If you changed accounts, ask an owner of this board to unlink the old one."),
            Self::Crowded => ("crowded", "Too many people are signing in at once. Wait a moment and try again."),
            Self::Failed => ("failed", "Something went wrong. Try again."),
        }
    }
    pub const fn code(self) -> &'static str {
        self.told().0
    }
    pub const fn sentence(self) -> &'static str {
        self.told().1
    }
    pub const fn status(self) -> u16 {
        match self {
            Self::Welcome => 200,
            Self::OldLink | Self::Denied => 400,
            Self::Refused | Self::Unverified | Self::NotListed | Self::OtherAccount => 403,
            Self::Crowded => 429,
            Self::Silent | Self::Failed => 503,
        }
    }
}
