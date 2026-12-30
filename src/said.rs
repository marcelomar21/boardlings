//! What the board itself tells the person, each sentence with a code. The page translates by the code (`t3_<code>` in
//! `web/strings.js`); the sentence is for whoever reads the API.

pub const STRANGER: &str = "Another user of this computer answers at the address of T3 Code. Boardlings sent nothing there.";
pub const UNPROVEN: &str = "Boardlings could not confirm in time that T3 Code runs as your user, so it sent nothing there. T3 Code may be busy, or another user of this computer may be using its address.";
pub const OTHER_ISSUER: &str = "The answer did not come from the T3 Code you connected. Try again.";
pub const DENIED: &str = "The connection was not approved in T3 Code.";
pub const UNFINISHED: &str = "T3 Code did not finish the sign-in. Try again.";
/// Two endings: the access was given back, or it is left for the person to revoke.
pub const NOT_READ_ONLY: [&str; 2] = [
    "Boardlings only accepts Read only access. Connect again and choose Read only. Boardlings gave the access back.",
    "Boardlings only accepts Read only access. Connect again and choose Read only. Revoke it in T3 Code, under Settings, Sharing & access.",
];
pub const NOT_KEPT: [&str; 2] = [
    "Boardlings could not keep this connection. Boardlings gave the access back.",
    "Boardlings could not keep this connection. Revoke it in T3 Code, under Settings, Sharing & access.",
];
pub const TOO_SLOW: &str = "The approval took more than ten minutes. Try again.";
pub const REVOKE_THERE: &str = "T3 Code could not be reached. Revoke Boardlings there, under Settings, Sharing & access.";
pub const ENDED: [&str; 2] = [
    "T3 Code ended this connection. Connect again to keep watching.",
    "T3 Code ended this connection. Connect again to keep watching. If Boardlings is still listed in T3 Code, revoke it there, under Settings, Sharing & access.",
];
pub const SILENT: &str = "T3 Code is not answering. Boardlings keeps trying.";
pub const STRANGE: &str = "T3 Code answered in a way Boardlings does not understand. One of them may need an update.";
// Only on the small page T3 Code comes back to.
pub const DONE: &str = "T3 Code is connected. You can close this tab and go back to the board.";
pub const OLD_LINK: &str = "This sign-in link is not valid any more. Start again from the board.";
pub const FAILED: &str = "Something went wrong. Start again from the board.";

const CODES: [(&str, &str); 18] = [
    ("stranger", STRANGER),
    ("unproven", UNPROVEN),
    ("other_issuer", OTHER_ISSUER),
    ("denied", DENIED),
    ("unfinished", UNFINISHED),
    ("not_read_only", NOT_READ_ONLY[0]),
    ("not_read_only_left", NOT_READ_ONLY[1]),
    ("not_kept", NOT_KEPT[0]),
    ("not_kept_left", NOT_KEPT[1]),
    ("too_slow", TOO_SLOW),
    ("revoke_there", REVOKE_THERE),
    ("ended", ENDED[0]),
    ("ended_left", ENDED[1]),
    ("silent", SILENT),
    ("strange", STRANGE),
    ("done", DONE),
    ("old_link", OLD_LINK),
    ("failed", FAILED),
];
/// The code of one of the sentences above.
pub fn code(sentence: &str) -> Option<&'static str> {
    let code = CODES.iter().find(|c| c.1 == sentence).map(|c| c.0);
    debug_assert!(code.is_some(), "a sentence without a code stays in English on the page: {sentence}");
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_sentence_has_one_code_of_its_own() {
        assert_eq!(CODES.iter().map(|c| c.0).collect::<HashSet<_>>().len(), CODES.len());
        assert!(CODES.iter().all(|c| code(c.1) == Some(c.0)));
    }
}
