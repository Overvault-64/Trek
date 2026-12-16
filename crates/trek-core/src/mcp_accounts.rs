//! Connections that belong together: one Google account's Gmail, Drive, Docs, Sheets, Slides and
//! Calendar, one Microsoft account's Outlook and OneDrive, or two accounts of the same app.
//!
//! Each app of each account stays a connection of its own (`McpServerConfig`), under a name that
//! never changes: agents call its tools by that name, and a bot's access is given by it. What the
//! apps of one Google account share is the sign-in (`McpServerConfig::sign_in`), and this module
//! says which belong together, for every place that shows or changes them.
//!
//! What a sign-in, a switch or a removal does to the connections is worked out here, on the list
//! alone, so it can be tested without a browser or a Keychain.

use crate::mcp_catalog::{self, Access, Category, ClientSetup, Entry};
use crate::settings::McpServerConfig;

/// Connections shown together, with their accounts inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Google's six Workspace apps: one sign-in an account.
    Google,
    /// Microsoft 365's apps, which share a sign-in of their own.
    Microsoft,
    /// One app signed in to with several accounts (two Notions).
    App(&'static Entry),
}

impl Family {
    /// The family `entry` is of.
    pub fn of_entry(entry: &'static Entry) -> Option<Family> {
        match entry.category {
            Category::Google => Some(Family::Google),
            Category::Microsoft => Some(Family::Microsoft),
            _ => entry.takes_accounts().then_some(Family::App(entry)),
        }
    }

    /// The family connection `server` is of.
    pub fn of(server: &McpServerConfig) -> Option<Family> {
        Family::of_entry(mcp_catalog::of(server)?)
    }

    /// The family whose [`Family::id`] is `id`.
    pub fn by_id(id: &str) -> Option<Family> {
        match id {
            "google" => Some(Family::Google),
            "microsoft365" => Some(Family::Microsoft),
            _ => Family::of_entry(mcp_catalog::by_id(id)?).filter(|f| matches!(f, Family::App(_))),
        }
    }

    /// Its name in settings, in the protocol and for its mark.
    pub fn id(self) -> &'static str {
        match self {
            Family::Google => "google",
            Family::Microsoft => "microsoft365",
            Family::App(entry) => entry.id,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Family::Google => "Google",
            Family::Microsoft => "Microsoft 365",
            Family::App(entry) => entry.name,
        }
    }

    /// Its apps, in the order they're shown.
    pub fn apps(self) -> Vec<&'static Entry> {
        match self {
            Family::Google => Category::Google.entries().collect(),
            Family::Microsoft => Category::Microsoft.entries().collect(),
            Family::App(entry) => vec![entry],
        }
    }

    /// Whether an account has several apps in it.
    pub fn has_apps(self) -> bool {
        !matches!(self, Family::App(_))
    }

    /// How its one sign-in for several apps is made, for a family that has one.
    pub fn setup(self) -> Option<&'static ClientSetup> {
        self.apps().iter().find_map(|e| match e.access {
            Access::OwnClient { setup, .. } => Some(setup),
            _ => None,
        })
    }
}

/// `entry`'s name inside its family: "Drive" under Google, not "Google Drive".
pub fn short_name(entry: &'static Entry) -> &'static str {
    match entry.category {
        Category::Google => entry.name.strip_prefix("Google ").unwrap_or(entry.name),
        _ => entry.name,
    }
}

/// How an app stands in an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    /// Agents have it.
    On,
    /// It's off: switched off, or never asked for. Nothing is wrong.
    Off,
    /// The sign-in was asked for it and came back without it.
    Refused,
}

/// One app of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub entry: &'static Entry,
    /// Its connections, by name: one, or more where the account was signed in to it twice.
    pub connections: Vec<String>,
    pub state: AppState,
    /// It's signed in, so switching it on asks nobody.
    pub signed_in: bool,
}

impl App {
    /// The connection that stands for it.
    pub fn lead(&self) -> Option<&str> {
        self.connections.first().map(String::as_str)
    }
}

/// One account of a family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// Whose it is, as its sign-in said (an address); empty while that isn't known.
    pub address: String,
    /// Every app of the family, in order, whether this account has it or not.
    pub apps: Vec<App>,
    /// Its connections, by name, in the settings' order.
    pub connections: Vec<String>,
    /// One of its apps is signed in.
    pub signed_in: bool,
}

impl Account {
    /// The connection the account goes by: its first. Names don't change, so it names the account
    /// to a phone or to Muse too.
    pub fn lead(&self) -> &str {
        self.connections.first().map_or("", String::as_str)
    }

    pub fn has(&self, connection: &str) -> bool {
        self.connections.iter().any(|c| c == connection)
    }

    pub fn app(&self, entry: &Entry) -> Option<&App> {
        self.apps.iter().find(|a| a.entry.id == entry.id)
    }

    /// Whether any of its apps is on: what its one switch shows.
    pub fn on(&self) -> bool {
        self.apps.iter().any(|a| a.state == AppState::On)
    }

    /// The apps its sign-in came back without.
    pub fn refused(&self) -> impl Iterator<Item = &App> {
        self.apps.iter().filter(|a| a.state == AppState::Refused)
    }

    /// What to call it: its address, or what it has while that isn't known.
    pub fn label(&self) -> String {
        if !self.address.is_empty() {
            return self.address.clone();
        }
        // Two of one app: by the name agents know each by.
        if self.apps.len() == 1 {
            return self.lead().to_string();
        }
        let names: Vec<&str> = (self.apps.iter())
            .filter(|a| !a.connections.is_empty())
            .map(|a| short_name(a.entry))
            .collect();
        names.join(", ")
    }
}

/// A family with its accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub family: Family,
    pub accounts: Vec<Account>,
}

impl Group {
    pub fn account_of(&self, connection: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.has(connection))
    }

    /// Its signed-in connections nobody has put an address to.
    pub fn nameless(&self) -> impl Iterator<Item = &Account> {
        (self.accounts.iter()).filter(|a| a.signed_in && a.address.is_empty())
    }
}

/// One row of the connections' list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A connection by itself.
    One(String),
    Group(Group),
}

/// The connections of `servers` as they're shown: each family in one place, where its first
/// connection is, and every other by itself.
pub fn rows(servers: &[McpServerConfig]) -> Vec<Row> {
    let mut rows = vec![];
    let mut seen: Vec<&str> = vec![];
    for server in servers {
        let Some(family) = Family::of(server) else {
            rows.push(Row::One(server.name.clone()));
            continue;
        };
        if seen.contains(&family.id()) {
            continue;
        }
        let group = group(servers, family);
        if !family.has_apps() && group.accounts.len() < 2 {
            rows.push(Row::One(server.name.clone()));
            continue;
        }
        seen.push(family.id());
        rows.push(Row::Group(group));
    }
    rows
}

/// What tells one account's connections from another's: the same key, or the same address, is
/// the same account.
fn key_of(server: &McpServerConfig) -> String {
    match Family::of(server) {
        // Microsoft's apps share one sign-in, but for an account that keeps its own.
        Some(Family::Microsoft) => mcp_catalog::own_cache(server).unwrap_or("shared").into(),
        _ => server.sign_in.clone(),
    }
}

fn address_of(server: &McpServerConfig) -> String {
    server.signed_in_as.trim().to_lowercase()
}

/// `family`'s accounts in `servers`.
pub fn group(servers: &[McpServerConfig], family: Family) -> Group {
    struct Found<'a> {
        keys: Vec<String>,
        address: String,
        /// Nobody has signed in to it: it waits for a first sign-in.
        waiting: bool,
        servers: Vec<&'a McpServerConfig>,
    }
    let mut found: Vec<Found> = vec![];
    for server in servers.iter().filter(|s| Family::of(s) == Some(family)) {
        let (key, address) = (key_of(server), address_of(server));
        let waiting = key.is_empty() && address.is_empty() && !server.signed_in;
        let mine: Vec<usize> = (found.iter().enumerate())
            .filter(|(_, f)| match waiting {
                // Several that wait for a sign-in are one account's, until one has two of an app.
                true => {
                    family.has_apps()
                        && f.waiting
                        && !(f.servers.iter())
                            .any(|s| mcp_catalog::of(s) == mcp_catalog::of(server))
                }
                false => {
                    (!key.is_empty() && f.keys.contains(&key))
                        || (!address.is_empty() && f.address == address)
                }
            })
            .map(|(i, _)| i)
            .collect();
        let Some((&first, rest)) = mine.split_first() else {
            found.push(Found {
                keys: vec![key].into_iter().filter(|k| !k.is_empty()).collect(),
                address,
                waiting,
                servers: vec![server],
            });
            continue;
        };
        // One whose key is one's and whose address is another's: all the same account.
        for &i in rest.iter().rev() {
            let other = found.remove(i);
            found[first].keys.extend(other.keys);
            found[first].servers.extend(other.servers);
            if found[first].address.is_empty() {
                found[first].address = other.address;
            }
        }
        if !key.is_empty() && !found[first].keys.contains(&key) {
            found[first].keys.push(key);
        }
        if found[first].address.is_empty() {
            found[first].address = address;
        }
        found[first].servers.push(server);
    }
    let apps = family.apps();
    let accounts = (found.into_iter())
        .map(|f| account(&apps, &f.servers))
        .collect();
    Group { family, accounts }
}

fn account(apps: &[&'static Entry], servers: &[&McpServerConfig]) -> Account {
    let apps: Vec<App> = (apps.iter())
        .map(|&entry| {
            let its: Vec<&&McpServerConfig> = servers.iter().filter(|s| entry.is(s)).collect();
            let state = match () {
                _ if its.iter().any(|s| s.enabled) => AppState::On,
                _ if its.iter().any(|s| s.refused) => AppState::Refused,
                _ => AppState::Off,
            };
            App {
                entry,
                // The one in use stands for it.
                connections: (its.iter().filter(|s| s.enabled))
                    .chain(its.iter().filter(|s| !s.enabled))
                    .map(|s| s.name.clone())
                    .collect(),
                state,
                signed_in: its.iter().any(|s| signed_in(s)),
            }
        })
        .collect();
    Account {
        address: (servers.iter())
            .map(|s| s.signed_in_as.trim())
            .find(|a| !a.is_empty())
            .unwrap_or_default()
            .to_string(),
        signed_in: apps.iter().any(|a| a.signed_in),
        apps,
        connections: servers.iter().map(|s| s.name.clone()).collect(),
    }
}

/// Whether `server` has a sign-in: from Trek, or (Microsoft's, which keep their own) one that has
/// said whose it is.
fn signed_in(server: &McpServerConfig) -> bool {
    match server.is_http() {
        true => server.signed_in,
        false => !server.signed_in_as.trim().is_empty(),
    }
}

/// The account connection `name` belongs to, with its family.
pub fn account_of(servers: &[McpServerConfig], name: &str) -> Option<(Family, Account)> {
    let family = Family::of(servers.iter().find(|s| s.name == name)?)?;
    let group = group(servers, family);
    let account = group.account_of(name)?.clone();
    Some((family, account))
}

/// How connection `name` is told from the others by an agent: "Gmail (maya@example.com)".
/// `None` while it isn't known whose it is.
pub fn whose(server: &McpServerConfig) -> Option<String> {
    let address = server.signed_in_as.trim();
    (!address.is_empty()).then(|| {
        let name = mcp_catalog::of(server).map_or(server.name.as_str(), |e| e.name);
        format!("{name} ({address})")
    })
}

/// Whether agents have more than one account of what `server` is among `servers`: one then needs
/// telling which is which.
pub fn one_of_several(servers: &[McpServerConfig], server: &McpServerConfig) -> bool {
    let Some(entry) = mcp_catalog::of(server) else {
        return false;
    };
    (servers.iter())
        .filter(|s| s.enabled && !s.needs_sign_in() && entry.is(s))
        .count()
        > 1
}

/// What `trek-mcp` is told a server's account by: [`whose`], in its environment. Not among its
/// arguments, which every program on the computer can read.
pub const WHOSE_ENV: &str = "TREK_MCP_WHOSE";

/// What an agent is told of a server as it starts (its `instructions`): whose it is.
pub fn told(whose: &str) -> String {
    format!(
        "These tools act on {whose}. When the user has more than one account, use the server of the one they mean, and ask them if it isn't clear."
    )
}

/// `tool` of a server's list with whose it is first in its description: not every agent passes a
/// server's instructions on, and `gmail-2` alone says nothing.
pub fn told_in(mut tool: serde_json::Value, whose: &str) -> serde_json::Value {
    let does = tool["description"].as_str().unwrap_or_default().trim();
    tool["description"] = format!("{whose}: {does}")
        .trim_end_matches([':', ' '])
        .into();
    tool
}

// What a sign-in asks for.

/// The one permission that's no use by itself: the names of the user's calendars, with nothing in
/// them.
const ONLY_NAMES: &str = "https://www.googleapis.com/auth/calendar.calendarlist.readonly";

/// What a sign-in for `apps` asks for: each permission once. Whose account it is goes along
/// (`openid email`), as none of Google's servers says it.
pub fn scope_for(apps: &[&'static Entry]) -> String {
    let mut all: Vec<&str> = vec!["openid", "email"];
    for entry in apps {
        if let Access::OwnClient { scope, .. } = entry.access {
            for s in scope.split_whitespace() {
                if !all.contains(&s) {
                    all.push(s);
                }
            }
        }
    }
    all.join(" ")
}

/// Whether a sign-in that gave `scope` (a space between each) gives `entry`: any permission the
/// app asks for, as each is of use alone (but [`ONLY_NAMES`]) and no two apps ask for the same.
/// One from before 0.4.82 gave more than is asked for now, and so gives its app still.
pub fn gives(scope: &str, entry: &'static Entry) -> bool {
    let Access::OwnClient { scope: asked, .. } = entry.access else {
        return false;
    };
    let mut asked = asked.split_whitespace().filter(|s| *s != ONLY_NAMES);
    asked.any(|a| scope.split_whitespace().any(|s| s == a))
}

/// The apps a sign-in to `account` asks for: every one it's signed in to, on or off (one never
/// signed in to: those it waits for), with `and`.
pub fn apps_to_ask(account: &Account, and: &[&'static Entry]) -> Vec<&'static Entry> {
    (account.apps.iter())
        .filter(|a| {
            and.iter().any(|e| e.id == a.entry.id)
                || a.signed_in
                || (!account.signed_in && !a.connections.is_empty() && a.state != AppState::Refused)
        })
        .map(|a| a.entry)
        .collect()
}

/// A fresh name for a sign-in an account's apps share. No connection can be called that: their
/// names have no `#`.
pub fn new_sign_in_key(family: Family) -> String {
    format!("{}#{}", family.id(), uuid::Uuid::new_v4().simple())
}

// What happened, put into the list.

/// A sign-in that came back.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub family: Family,
    /// What it's kept under.
    pub key: String,
    /// Whose it is.
    pub address: String,
    /// The sign-in said so itself. If not, `address` is the one it was meant for.
    pub sure: bool,
    /// The connections it was started from: an account's, or none for a new account.
    pub from: Vec<String>,
    /// The apps it was asked for.
    pub asked: Vec<&'static Entry>,
    /// Of those, the ones it gives.
    pub given: Vec<&'static Entry>,
    /// The apps the user switched on with it: on whatever they were before.
    pub switched_on: Vec<&'static Entry>,
}

/// What [`adopt`] or [`remove_account`] left to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Left {
    /// Connections that are gone: nobody may keep access to them.
    pub removed: Vec<McpServerConfig>,
    /// Sign-ins no connection uses any more, by what they're kept under.
    pub unused: Vec<String>,
    /// The connections that are on and use the sign-in, to check.
    pub check: Vec<String>,
}

/// What `servers`' remote connections keep their sign-ins under.
fn keys(servers: &[McpServerConfig]) -> Vec<String> {
    (servers.iter())
        .filter(|s| s.is_http() && s.signed_in)
        .map(|s| s.sign_in_key().to_string())
        .collect()
}

/// Put a sign-in that came back into the list: each app it gives is that account's, signed in
/// with it; one it was asked for and doesn't give is kept, off, to ask again. Every connection
/// keeps its name, its tools' switches and whether it was on.
///
/// An account that was there already (the same address) is the one that's renewed, whichever row
/// the sign-in was started from.
pub fn adopt(servers: &mut Vec<McpServerConfig>, came: &SignedIn) -> Left {
    let before = keys(servers);
    let address = came.address.trim().to_lowercase();
    let theirs: Vec<String> = group(servers, came.family)
        .accounts
        .into_iter()
        .filter(|a| {
            (!address.is_empty() && a.address.trim().to_lowercase() == address)
                || a.connections.iter().any(|c| came.from.contains(c))
        })
        .flat_map(|a| a.connections)
        .collect();
    let mut left = Left::default();
    for entry in &came.asked {
        let given = came.given.iter().any(|e| e.id == entry.id);
        let mine = |s: &McpServerConfig| theirs.contains(&s.name) && entry.is(s);
        // One that waited for its first sign-in gives way to the account's own.
        let waits = |s: &McpServerConfig| !s.signed_in && s.sign_in.is_empty() && !s.refused;
        let had = servers.iter().any(|s| mine(s) && !waits(s));
        let mut first = true;
        servers.retain(|s| {
            let stays = !mine(s) || !waits(s) || (!had && std::mem::take(&mut first));
            if !stays {
                left.removed.push(s.clone());
            }
            stays
        });
        if !servers.iter().any(mine) {
            let mut server = entry.another_account(servers);
            server.enabled = given;
            servers.push(server);
            let last = servers.len() - 1;
            settle(&mut servers[last], came, given, true);
            continue;
        }
        let on = came.switched_on.iter().any(|e| e.id == entry.id);
        for server in servers.iter_mut().filter(|s| mine(s)) {
            settle(server, came, given, on);
        }
    }
    // An app it wasn't asked for goes on as it was, under the same account.
    for server in servers.iter_mut() {
        if theirs.contains(&server.name) && server.refused {
            server.sign_in = came.key.clone();
        }
        if theirs.contains(&server.name) && server.signed_in && server.signed_in_as.is_empty() {
            server.signed_in_as = came.address.trim().to_string();
        }
    }
    let now = keys(servers);
    left.unused = before;
    left.unused.retain(|k| !now.contains(k));
    left.unused.dedup();
    left.check = (servers.iter())
        .filter(|s| s.enabled && s.sign_in == came.key)
        .map(|s| s.name.clone())
        .collect();
    left
}

fn settle(server: &mut McpServerConfig, came: &SignedIn, given: bool, on: bool) {
    let back = server.refused || !server.signed_in;
    server.sign_in = came.key.clone();
    server.signed_in_as = came.address.trim().to_string();
    server.signed_in = given;
    server.refused = !given;
    match given {
        true if on || back => (server.enabled, server.resumes) = (true, false),
        true => {}
        false => (server.enabled, server.resumes) = (false, false),
    }
}

/// Switch the whole account connection `name` belongs to on or off. Off, it remembers which of
/// its apps were on, and they're the ones that come back. The connections that are on now and
/// weren't.
pub fn switch_account(servers: &mut [McpServerConfig], name: &str, on: bool) -> Vec<String> {
    let Some((_, account)) = account_of(servers, name) else {
        return vec![];
    };
    let mut its: Vec<&mut McpServerConfig> = (servers.iter_mut())
        .filter(|s| account.has(&s.name))
        .collect();
    if !on {
        // Already off: what was on before that still comes back.
        if its.iter().any(|s| s.enabled) {
            for s in its {
                s.resumes = std::mem::take(&mut s.enabled);
            }
        }
        return vec![];
    }
    let some = its.iter().any(|s| s.resumes);
    let mut came_on = vec![];
    for s in its.iter_mut() {
        let back = match some {
            true => s.resumes,
            false => !s.refused && !s.enabled,
        };
        s.resumes = false;
        if back && !s.refused {
            s.enabled = true;
            came_on.push(s.name.clone());
        }
    }
    came_on
}

/// Switch `names` (one app's connections of an account) on or off.
pub fn switch_connections(servers: &mut [McpServerConfig], names: &[String], on: bool) {
    for s in servers.iter_mut().filter(|s| names.contains(&s.name)) {
        (s.enabled, s.resumes) = (on && !s.refused, false);
    }
}

/// Remove the account connection `name` belongs to, every app of it.
pub fn remove_account(servers: &mut Vec<McpServerConfig>, name: &str) -> Left {
    let Some((_, account)) = account_of(servers, name) else {
        return Left::default();
    };
    remove(servers, &account.connections)
}

/// Remove the connections `names`.
pub fn remove(servers: &mut Vec<McpServerConfig>, names: &[String]) -> Left {
    let before = keys(servers);
    let mut left = Left::default();
    servers.retain(|s| {
        let stays = !names.contains(&s.name);
        if !stays {
            left.removed.push(s.clone());
        }
        stays
    });
    let now = keys(servers);
    left.unused = before;
    left.unused.retain(|k| !now.contains(k));
    left.unused.dedup();
    left
}

// An upgrade from a sign-in an app.

/// The signed-in connections of a family with one sign-in an account that don't say whose they
/// are: an earlier Trek didn't ask.
pub fn nameless(servers: &[McpServerConfig]) -> Vec<McpServerConfig> {
    (servers.iter())
        .filter(|s| s.signed_in && s.signed_in_as.trim().is_empty())
        .filter(|s| Family::of(s).is_some_and(|f| f.setup().is_some()))
        .cloned()
        .collect()
}

/// Keep what was found out of whose connections are (`found`: a connection as it was asked, and
/// its address). One signed in again meanwhile is left as it is. Whether anything changed.
pub fn name_accounts(servers: &mut [McpServerConfig], found: &[(McpServerConfig, String)]) -> bool {
    let mut changed = false;
    for (asked, address) in found {
        for s in servers.iter_mut() {
            if s.name == asked.name
                && s.signed_in
                && s.signed_in_as.trim().is_empty()
                && s.sign_in_key() == asked.sign_in_key()
                && s.url == asked.url
                && !address.trim().is_empty()
            {
                s.signed_in_as = address.trim().to_string();
                changed = true;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAYA: &str = "maya@example.com";
    const STUDIO: &str = "studio@example.com";
    const CLUB: &str = "club@example.com";
    const SCHOOL: &str = "maya@school.example.com";

    fn entry(id: &str) -> &'static Entry {
        mcp_catalog::by_id(id).unwrap()
    }

    fn all() -> Vec<&'static Entry> {
        Family::Google.apps()
    }

    /// 23 connections, each signed in on its own with nothing saying whose: four accounts, the
    /// fourth without Gmail.
    fn separate() -> (Vec<McpServerConfig>, Vec<(McpServerConfig, String)>) {
        let (mut servers, mut whose) = (vec![], vec![]);
        for address in [MAYA, STUDIO, CLUB, SCHOOL] {
            for e in all() {
                if address == SCHOOL && e.id == "gmail" {
                    continue;
                }
                let mut s = e.another_account(&servers);
                s.signed_in = true;
                whose.push((s.clone(), address.to_string()));
                servers.push(s);
            }
        }
        (servers, whose)
    }

    fn google(servers: &[McpServerConfig]) -> Group {
        group(servers, Family::Google)
    }

    fn came(key: &str, address: &str, from: &[String], given: &[&'static Entry]) -> SignedIn {
        SignedIn {
            family: Family::Google,
            key: key.into(),
            address: address.into(),
            sure: !address.is_empty(),
            from: from.to_vec(),
            asked: all(),
            given: given.to_vec(),
            switched_on: vec![],
        }
    }

    fn states(a: &Account) -> Vec<AppState> {
        a.apps.iter().map(|a| a.state).collect()
    }

    fn names(servers: &[McpServerConfig]) -> Vec<String> {
        servers.iter().map(|s| s.name.clone()).collect()
    }

    /// Someone with 23 separate sign-ins sees one Google with four accounts, each named, once
    /// Trek has found out whose they are; nothing else about a connection changes.
    #[test]
    fn separate_sign_ins_become_four_named_accounts() {
        let (mut servers, whose) = separate();
        assert_eq!(servers.len(), 23);
        assert_eq!(nameless(&servers).len(), 23);
        let before = servers.clone();
        assert!(name_accounts(&mut servers, &whose));
        assert!(nameless(&servers).is_empty());
        assert!(!name_accounts(&mut servers, &whose), "once is enough");

        let rows = rows(&servers);
        let [Row::Group(g)] = rows.as_slice() else {
            panic!("one row: {rows:?}");
        };
        let who: Vec<&str> = g.accounts.iter().map(|a| a.address.as_str()).collect();
        assert_eq!(who, [MAYA, STUDIO, CLUB, SCHOOL]);
        assert!(
            g.accounts[..3]
                .iter()
                .all(|a| states(a) == [AppState::On; 6])
        );
        // Gmail was never asked for there: it's off, and nothing is wrong.
        let school = &g.accounts[3];
        assert_eq!(school.app(entry("gmail")).unwrap().state, AppState::Off);
        assert_eq!(states(school)[1..], [AppState::On; 5]);
        assert_eq!(school.refused().count(), 0);
        // Names, switches and where each sign-in is kept are as they were.
        for (was, is) in before.iter().zip(&servers) {
            assert_eq!(was.name, is.name);
            assert_eq!(was.sign_in_key(), is.sign_in_key());
            assert_eq!((was.enabled, was.signed_in), (is.enabled, is.signed_in));
            assert!(was.reaches_the_same(is));
        }
    }

    /// Those whose account can't be found out still show under Google, each by itself.
    #[test]
    fn one_nobody_can_name_still_shows_under_google() {
        let (mut servers, mut whose) = separate();
        let lost = whose.remove(3).0.name;
        name_accounts(&mut servers, &whose);
        let g = google(&servers);
        assert_eq!(g.accounts.len(), 5);
        let nameless: Vec<&Account> = g.nameless().collect();
        assert_eq!(nameless.len(), 1);
        assert_eq!(nameless[0].connections, [lost.as_str()]);
        assert_eq!(nameless[0].label(), "Sheets");
        // Signed in again as the account it is, it's that account's.
        let given = [entry("googlesheets")];
        let mut again = came("google#1", MAYA, &[lost.clone()], &given);
        again.asked = given.to_vec();
        adopt(&mut servers, &again);
        let g = google(&servers);
        assert_eq!(g.accounts.len(), 4);
        assert!(g.accounts[0].has(&lost));
    }

    /// Gmail switched on in the account that never had it: the one sign-in takes the place of
    /// its five, and the other accounts aren't touched.
    #[test]
    fn switching_on_an_app_signs_the_account_in_once() {
        let (mut servers, whose) = separate();
        name_accounts(&mut servers, &whose);
        let before = servers.clone();
        let school = google(&servers).accounts[3].clone();
        let gmail = entry("gmail");
        assert_eq!(apps_to_ask(&school, &[gmail]), all());
        let mut sign_in = came("google#s", SCHOOL, &school.connections, &all());
        sign_in.switched_on = vec![gmail];
        let left = adopt(&mut servers, &sign_in);
        assert!(left.removed.is_empty());
        assert_eq!(left.unused, school.connections, "their own sign-ins");
        assert_eq!(left.check.len(), 6);
        assert_eq!(servers.len(), 24);
        let now = google(&servers).accounts[3].clone();
        assert_eq!(states(&now), [AppState::On; 6]);
        assert_eq!(now.app(gmail).unwrap().lead(), Some("gmail-4"));
        assert!(
            (servers.iter().filter(|s| now.has(&s.name))).all(|s| s.sign_in_key() == "google#s")
        );
        assert_eq!(servers[..18], before[..18]);
    }

    /// A new account: one sign-in, six connections.
    #[test]
    fn one_sign_in_covers_six_apps() {
        let mut servers = vec![];
        let left = adopt(&mut servers, &came("google#1", MAYA, &[], &all()));
        assert_eq!(left.unused, Vec::<String>::new());
        assert_eq!(servers.len(), 6);
        assert!((servers.iter()).all(|s| s.signed_in && s.enabled && s.sign_in == "google#1"));
        let g = google(&servers);
        assert_eq!(g.accounts.len(), 1);
        assert_eq!(g.accounts[0].address, MAYA);
        // Another goes beside it, with names of its own.
        adopt(&mut servers, &came("google#2", STUDIO, &[], &all()));
        assert_eq!(google(&servers).accounts.len(), 2);
        assert_eq!(servers[6].name, "gmail-2");
    }

    /// The same account signed in twice is renewed: no second row, the old sign-in unused, and
    /// what was switched off stays off.
    #[test]
    fn the_same_account_twice_is_one_account() {
        let mut servers = vec![];
        adopt(&mut servers, &came("google#1", MAYA, &[], &all()));
        servers[1].enabled = false;
        servers[0].off_tools = vec!["send_message".into()];
        let left = adopt(
            &mut servers,
            &came("google#2", "Maya@Example.com", &[], &all()),
        );
        assert_eq!(left.unused, ["google#1"]);
        assert_eq!(servers.len(), 6);
        let g = google(&servers);
        assert_eq!(g.accounts.len(), 1);
        assert!(!servers[1].enabled);
        assert_eq!(servers[0].off_tools, ["send_message"]);
    }

    /// A box left unticked: the five come, the sixth is named and can be asked for again.
    #[test]
    fn an_app_that_wasnt_given_is_kept_to_ask_again() {
        let mut servers = vec![];
        let drive = entry("googledrive");
        let five: Vec<_> = all().into_iter().filter(|e| e.id != drive.id).collect();
        adopt(&mut servers, &came("google#1", MAYA, &[], &five));
        let a = google(&servers).accounts[0].clone();
        let refused: Vec<&str> = a.refused().map(|a| a.entry.id).collect();
        assert_eq!(refused, ["googledrive"]);
        assert_eq!(a.apps.iter().filter(|a| a.state == AppState::On).count(), 5);
        let its = servers.iter().find(|s| drive.is(s)).unwrap();
        assert!(!its.enabled && !its.signed_in);
        // Its own sign-in again asks for the five; asked for with Drive, all six.
        assert_eq!(apps_to_ask(&a, &[]), five);
        assert_eq!(apps_to_ask(&a, &[drive]), all());
        // Signed in again without it, it's still the account's.
        let mut again = came("google#2", MAYA, &a.connections, &five);
        again.asked = five.clone();
        adopt(&mut servers, &again);
        assert_eq!(google(&servers).accounts.len(), 1);
        // And given at last, it's on.
        let mut given = came("google#3", MAYA, &a.connections, &all());
        given.switched_on = vec![drive];
        let left = adopt(&mut servers, &given);
        assert_eq!(left.unused, ["google#2"]);
        let a = google(&servers).accounts[0].clone();
        assert_eq!(states(&a), [AppState::On; 6]);
        assert_eq!(servers.len(), 6);
    }

    /// One app switched off leaves the rest and the sign-in alone.
    #[test]
    fn switching_one_app_off_signs_nothing_out() {
        let mut servers = vec![];
        adopt(&mut servers, &came("google#1", MAYA, &[], &all()));
        switch_connections(&mut servers, &["gmail".into()], false);
        assert!(!servers[0].enabled && servers[0].signed_in);
        assert!(servers[1..].iter().all(|s| s.enabled && s.signed_in));
        // It goes with one app too, and only with the last is the sign-in over.
        let left = remove(&mut servers, &["gmail".into()]);
        assert_eq!(left.unused, Vec::<String>::new());
        let left = remove_account(&mut servers, "googledocs");
        assert_eq!(left.unused, ["google#1"]);
        assert_eq!(left.removed.len(), 5);
        assert!(servers.is_empty());
    }

    /// Removing an account takes its connections and no other's.
    #[test]
    fn removing_an_account_leaves_the_others() {
        let (mut servers, whose) = separate();
        name_accounts(&mut servers, &whose);
        let studio = google(&servers).accounts[1].clone();
        let left = remove_account(&mut servers, studio.lead());
        assert_eq!(names(&left.removed), studio.connections);
        assert_eq!(left.unused, studio.connections);
        let g = google(&servers);
        let who: Vec<&str> = g.accounts.iter().map(|a| a.address.as_str()).collect();
        assert_eq!(who, [MAYA, CLUB, SCHOOL]);
    }

    /// The account's one switch brings back what was on, not what wasn't.
    #[test]
    fn an_account_switched_back_on_is_as_it_was() {
        let mut servers = vec![];
        adopt(&mut servers, &came("google#1", MAYA, &[], &all()));
        switch_connections(&mut servers, &["googleslides".into()], false);
        assert!(switch_account(&mut servers, "gmail", false).is_empty());
        assert!(servers.iter().all(|s| !s.enabled));
        assert!(switch_account(&mut servers, "gmail", false).is_empty());
        let back = switch_account(&mut servers, "gmail", true);
        assert_eq!(back.len(), 5);
        let slides = servers.iter().find(|s| s.name == "googleslides").unwrap();
        assert!(!slides.enabled);
        // One with every app switched off by hand comes back whole.
        let every = names(&servers);
        switch_connections(&mut servers, &every, false);
        assert_eq!(switch_account(&mut servers, "gmail", true).len(), 6);
    }

    /// Connections that were added and never signed in to become the account's that signs in, or
    /// give way to what it has.
    #[test]
    fn one_waiting_for_its_first_sign_in_is_filled_or_gives_way() {
        let mut servers = vec![entry("gmail").server(), entry("googledrive").server()];
        let g = google(&servers);
        assert_eq!(g.accounts.len(), 1, "one sign-in for both");
        assert!(!g.accounts[0].signed_in);
        let from = g.accounts[0].connections.clone();
        let mut first = came("google#1", MAYA, &from, &all());
        first.asked.truncate(2);
        first.given.truncate(2);
        let left = adopt(&mut servers, &first);
        assert!(left.removed.is_empty());
        assert_eq!(names(&servers), ["gmail", "googledrive"]);
        // A second Gmail that turns out to be the same account's.
        let more = entry("gmail").another_account(&servers);
        servers.push(more);
        let left = adopt(
            &mut servers,
            &came("google#2", MAYA, &["gmail-2".into()], &all()),
        );
        assert_eq!(names(&left.removed), ["gmail-2"]);
        assert_eq!(google(&servers).accounts.len(), 1);
    }

    /// What was asked for and what came back, by Google's own names for the permissions.
    #[test]
    fn an_apps_own_permission_says_whether_it_was_given() {
        let scope = scope_for(&all());
        assert!(scope.starts_with("openid email "));
        let mut each: Vec<&str> = scope.split(' ').collect();
        let many = each.len();
        each.sort();
        each.dedup();
        assert_eq!(each.len(), many, "each once");
        assert!(all().into_iter().all(|e| gives(&scope, e)));
        // Each app's are its own: none brings another with it, least of all Docs the whole Drive.
        for one in all() {
            let scope = scope_for(&[one]);
            let given: Vec<&str> = (all().into_iter())
                .filter(|e| gives(&scope, e))
                .map(|e| e.id)
                .collect();
            assert_eq!(given, [one.id]);
        }
        assert!(!scope_for(&[entry("googledocs")]).contains("drive"));
        assert!(!gives("openid email", entry("gmail")));
        // The names of the calendars alone aren't Calendar.
        assert!(!gives(ONLY_NAMES, entry("googlecalendar")));
    }

    /// What Trek asked for until 0.4.82 was more, and gives each app as it did.
    #[test]
    fn a_wider_sign_in_from_before_still_gives_its_app() {
        let auth = |names: &str| -> String {
            (names.split(' '))
                .map(|n| format!("https://www.googleapis.com/auth/{n} "))
                .collect()
        };
        for (id, names) in [
            ("gmail", "gmail.readonly gmail.compose gmail.modify"),
            ("googledrive", "drive.readonly drive.file"),
            ("googledocs", "drive.readonly drive.file documents"),
            ("googlesheets", "drive.readonly drive.file spreadsheets"),
            ("googleslides", "drive.readonly drive.file presentations"),
            (
                "googlecalendar",
                "calendar.calendarlist.readonly calendar.events.freebusy calendar.events.readonly calendar.events",
            ),
        ] {
            assert!(gives(&auth(names), entry(id)), "{id}");
        }
    }

    /// Two accounts of another app are grouped, one is as it was; Microsoft's apps are one
    /// account, and a second account's another.
    #[test]
    fn other_apps_group_by_account_too() {
        let notion = entry("notion");
        let mut servers = vec![notion.server(), entry("linear").server()];
        assert_eq!(
            rows(&servers),
            [Row::One("notion".into()), Row::One("linear".into())]
        );
        servers.push(notion.another_account(&servers));
        let all = rows(&servers);
        let [Row::Group(g), Row::One(linear)] = all.as_slice() else {
            panic!("{all:?}");
        };
        assert_eq!((g.family.name(), g.accounts.len()), ("Notion", 2));
        assert_eq!(linear, "linear");

        let (outlook, onedrive) = (entry("outlook"), entry("onedrive"));
        let mut servers = vec![outlook.server(), onedrive.server()];
        assert_eq!(group(&servers, Family::Microsoft).accounts.len(), 1);
        let second = outlook.another_account(&servers);
        let mut its_drive = onedrive.another_account(&servers);
        mcp_catalog::share_cache(&mut its_drive, &second);
        servers.extend([second, its_drive]);
        let g = group(&servers, Family::Microsoft);
        assert_eq!(g.accounts.len(), 2);
        assert_eq!(g.accounts[1].connections, ["outlook-2", "onedrive-2"]);
    }

    /// One nobody signed in to isn't an account an agent has to tell from the others.
    #[test]
    fn one_never_signed_in_isnt_one_of_several() {
        let gmail = entry("gmail");
        let mut servers = vec![gmail.server()];
        servers[0].signed_in = true;
        servers.push(gmail.another_account(&servers));
        assert!(!one_of_several(&servers, &servers[0]));
        servers[1].signed_in = true;
        assert!(one_of_several(&servers, &servers[0]));
        servers[1].enabled = false;
        assert!(!one_of_several(&servers, &servers[0]));
    }

    /// A family is found again by the name it goes by.
    #[test]
    fn a_family_is_found_by_its_id() {
        for f in [
            Family::Google,
            Family::Microsoft,
            Family::App(entry("notion")),
        ] {
            assert_eq!(Family::by_id(f.id()), Some(f));
        }
        assert_eq!(Family::by_id("gmail"), None);
        assert!(Family::Google.setup().is_some());
        assert!(Family::Microsoft.setup().is_none());
        assert_eq!(short_name(entry("googledrive")), "Drive");
        let key = new_sign_in_key(Family::Google);
        assert!(key.starts_with("google#") && !key.contains(':'));
    }
}
