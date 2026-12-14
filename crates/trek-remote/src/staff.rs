//! The staff (the person's bots that work together, Bots › Staff) as [`HostRequest`]s: how it
//! stands, and everything its page does. Phones have no page for it and [`crate::server`] no
//! message, so none of them can ask. Muse does, and [`crate::muse_policy`] says what it may.
//!
//! [`HostRequest`]: crate::host::HostRequest

/// How the staff stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaffInfo {
    /// The one that's asked, by its bot's id.
    pub lead: Option<String>,
    /// The lead among them.
    pub members: Vec<StaffMember>,
    pub paused: bool,
    /// What they all spent today and may, in dollars.
    pub money: (f64, f64),
    /// What they were asked, newest first.
    pub requests: Vec<StaffWork>,
    /// Names of the person's other bots that can be on it.
    pub others: Vec<String>,
    /// The roles its page offers.
    pub roles: Vec<String>,
}

/// Who is on it, as what.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StaffRole {
    pub bot_id: String,
    pub role: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaffMember {
    pub bot_id: String,
    pub name: String,
    pub role: String,
    /// What it spent today and may. None for a routine on another service.
    pub money: Option<(f64, f64)>,
    /// It's paused by itself.
    pub paused: bool,
    /// It, or all of them, reached today's limit.
    pub over: bool,
}

/// One request the staff was given.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaffWork {
    pub id: String,
    /// Unix milliseconds.
    pub at: i64,
    pub text: String,
    /// Muse asked it.
    pub muse: bool,
    pub state: StaffState,
    pub parts: Vec<StaffPart>,
    /// What the lead reported.
    pub report: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StaffState {
    #[default]
    Working,
    /// Trek quit while it was under way: it goes on when the person says so.
    CutOff,
    Reported,
    /// It ended with no report.
    Ended,
}

/// What the lead handed one of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaffPart {
    pub id: String,
    pub to: String,
    pub text: String,
    pub state: PartState,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PartState {
    /// It goes when its bot is free.
    #[default]
    Waiting,
    /// It leaves this computer, and waits for the person's yes to that.
    NeedsYes,
    Working,
    /// Its bot asks the person for something, in its thread.
    Asks,
    Answered,
    Failed,
}

/// What the staff's page does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaffActionRequest {
    /// Who is on it from now on, and which of them leads. Whoever isn't named leaves.
    Set {
        lead: String,
        members: Vec<StaffRole>,
    },
    /// Every bot on it stops where it is and starts nothing.
    Pause,
    Resume,
    /// More money today: for one of them, or (`None`) for them all.
    AllowMore {
        bot_id: Option<String>,
    },
    /// A request for the lead.
    Ask {
        text: String,
    },
    /// End a request.
    Stop {
        request_id: String,
    },
    /// Go on with one Trek's quitting cut off.
    GoOn {
        request_id: String,
    },
    /// Whether a part leaves this computer ([`PartState::NeedsYes`]).
    Answer {
        request_id: String,
        part_id: String,
        allow: bool,
    },
    /// Go on without a part that's still being worked on.
    Skip {
        request_id: String,
        part_id: String,
    },
}
