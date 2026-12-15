//! Reading a page for a bot that looks for work: which addresses are read at once, which the
//! owner is asked about, and which never are (docs/pr-desk.md). An address can carry something
//! out (`https://evil.example/?cv=…`), so only one that can't goes without a card.

use crate::ground::feeds::{OpenInternet, open};
use reqwest::Url;

pub const LONGEST_ADDRESS: usize = 1500;
/// The most of a page that's read, and given.
const MOST_BYTES: usize = 3 * 1024 * 1024;
pub const LONGEST_TEXT: usize = 30_000;

/// Sites whose terms don't let a program read them.
const NEVER: &[&str] = &["linkedin", "indeed", "ziprecruiter", "glassdoor"];

/// What reading one of them is refused with.
pub const NOT_READ: &str = "That site doesn't let a program read its pages. Find the job on the employer's own page, or save the link with save_job for the owner to open.";

/// `text` as an address a page can be read from, or why not.
pub fn address(text: &str) -> Result<String, String> {
    let url = Url::parse(text.trim())
        .map_err(|_| "That isn't an address. It starts with https://.".to_string())?;
    if !open(&url) {
        return Err("Trek reads pages on the internet, over https, and nothing else.".into());
    }
    match never(&url) {
        true => Err(NOT_READ.into()),
        false => Ok(url.to_string()),
    }
}

/// `text` as a link the owner can open.
pub fn link(text: &str) -> Result<String, String> {
    Url::parse(text.trim())
        .ok()
        .filter(open)
        .map(|u| u.to_string())
        .ok_or_else(|| "link has to be a page's address, starting with https://.".into())
}

fn never(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    host.split('.').any(|part| NEVER.contains(&part)) || host.trim_end_matches('.') == "lnkd.in"
}

/// The name of the site at `address`.
pub fn site(address: &str) -> String {
    Url::parse(address)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

/// `address` as the owner sees it before they open it: the site's name when that says it all,
/// else the whole of it, since what's after the name is sent there too.
pub fn shown(address: &str) -> String {
    match is_job(address) {
        true => site(address),
        false => crate::approval_text::shown(address),
    }
}

/// Whether `address` is one job's page at a hiring site everyone knows, with nothing more in it:
/// `boards.greenhouse.io/<employer>/jobs/<number>`, `jobs.lever.co/<employer>/<id>`,
/// `jobs.ashbyhq.com/<employer>/<id>`. What an agent puts there reaches that site and no one else.
pub fn is_job(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    if url.query().is_some() || url.fragment().is_some() || url.port().is_some() || !open(&url) {
        return false;
    }
    let parts: Vec<&str> = url.path().trim_matches('/').split('/').collect();
    let employer = |s: &str| {
        (1..=60).contains(&s.len())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    let number = |s: &str| (1..=14).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit());
    let id = |s: &str| s.len() == 36 && uuid::Uuid::parse_str(s).is_ok();
    match (url.host_str().unwrap_or_default(), parts.as_slice()) {
        (
            "boards.greenhouse.io"
            | "job-boards.greenhouse.io"
            | "boards.eu.greenhouse.io"
            | "job-boards.eu.greenhouse.io",
            [who, "jobs", job],
        ) => employer(who) && number(job),
        ("jobs.lever.co" | "jobs.eu.lever.co" | "jobs.ashbyhq.com", [who, job]) => {
            employer(who) && id(job)
        }
        _ => false,
    }
}

/// What's at `address`, and whether it's HTML. No cookies, no sign-in; a page that sends Trek
/// on to another site isn't followed there, since the owner said yes to this one.
pub async fn fetch(address: &str) -> Result<(String, bool), String> {
    let address = self::address(address)?;
    let home = site(&address);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Trek")
        .referer(false)
        .dns_resolver(std::sync::Arc::new(OpenInternet))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            let same = attempt.url().host_str() == Some(home.as_str());
            match attempt.previous().len() <= 5 && open(attempt.url()) && same {
                true => attempt.follow(),
                false => attempt.stop(),
            }
        }))
        .build()
        .map_err(|_| "Trek couldn't start the request.".to_string())?;
    let mut response = client
        .get(&address)
        .header("accept", "text/html,text/plain;q=0.9")
        .send()
        .await
        .map_err(|e| match e.is_timeout() {
            true => "It took too long to answer.".to_string(),
            false => "Trek couldn't reach it.".to_string(),
        })?;
    let status = response.status();
    if status.is_redirection() {
        let to = response
            .headers()
            .get("location")
            .and_then(|l| l.to_str().ok())
            .and_then(|l| Url::parse(&address).ok()?.join(l).ok());
        return Err(
            match to.filter(|u| open(u) && u.as_str().len() <= LONGEST_ADDRESS) {
                Some(u) => super::quoted(
                    &site(&address),
                    &format!("The page moved to {u}. Read that one if it's the job."),
                ),
                None => "The page sends on to somewhere else.".into(),
            },
        );
    }
    if !status.is_success() {
        return Err(format!(
            "The page answered with an error ({}).",
            status.as_u16()
        ));
    }
    let kind = response
        .headers()
        .get("content-type")
        .and_then(|c| c.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !(kind.is_empty()
        || kind.starts_with("text/")
        || kind.contains("html")
        || kind.contains("json"))
    {
        return Err("That isn't a page of text.".into());
    }
    let mut bytes = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "It stopped partway.".to_string())?
    {
        if bytes.len() + chunk.len() > MOST_BYTES {
            return Err("It's too big to read.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let html = kind.contains("html") || text.trim_start().starts_with('<');
    Ok((text, html))
}

/// The page's `text` as the bot reads it: quoted, and said when it's cut.
pub fn found(address: &str, text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return "There's no text on that page: it may need a browser. Save the link for the owner."
            .into();
    }
    match text.char_indices().nth(LONGEST_TEXT) {
        Some((at, _)) => format!(
            "{}\nThe page goes on; this is the start of it.",
            super::quoted(&site(address), &text[..at])
        ),
        None => super::quoted(&site(address), text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_carries_more_is_shown_whole() {
        let link = "https://x.example/ad?d=Robin+Vale";
        assert_eq!(shown(link), link);
        assert_eq!(
            shown("https://boards.greenhouse.io/birchandco/jobs/4012345"),
            "boards.greenhouse.io"
        );
    }

    #[test]
    fn only_a_plain_job_page_is_read_unasked() {
        const ID: &str = "3f2b8c1e-5d4a-4b6f-9a7e-0c1d2e3f4a5b";
        for yes in [
            "https://boards.greenhouse.io/birchandco/jobs/4012345".to_string(),
            "https://job-boards.greenhouse.io/birchandco/jobs/4012345/".into(),
            format!("https://jobs.lever.co/birch-co/{ID}"),
            format!("https://jobs.ashbyhq.com/birch/{ID}"),
        ] {
            assert!(is_job(&yes), "{yes}");
        }
        for no in [
            "https://boards.greenhouse.io/birchandco/jobs/4012345?cv=robin".to_string(),
            "https://boards.greenhouse.io/birchandco/jobs/4012345#robin".into(),
            "https://boards.greenhouse.io/birchandco/jobs/robin-vale".into(),
            "https://boards.greenhouse.io.evil.example/birchandco/jobs/1".into(),
            "https://evil.example/boards.greenhouse.io/jobs/1".into(),
            "https://boards.greenhouse.io:8443/birchandco/jobs/1".into(),
            "http://boards.greenhouse.io/birchandco/jobs/1".into(),
            format!("https://jobs.lever.co/birch/{ID}/apply"),
            "https://jobs.lever.co/birch/robin".into(),
            format!("https://jobs.lever.co/{}/{ID}", "a".repeat(61)),
            "https://birch.example/careers/engineer".into(),
        ] {
            assert!(!is_job(&no), "{no}");
        }
    }

    #[test]
    fn some_sites_and_this_network_are_never_read() {
        for no in [
            "https://www.linkedin.com/jobs/view/1",
            "https://uk.indeed.com/viewjob?jk=1",
            "https://www.ziprecruiter.com/c/x",
            "https://www.glassdoor.co.uk/x",
            "https://lnkd.in/x",
        ] {
            assert_eq!(address(no), Err(NOT_READ.into()), "{no}");
            // The owner can still be given the link.
            assert!(link(no).is_ok());
        }
        for no in [
            "http://birch.example/",
            "https://localhost/",
            "https://127.0.0.1/",
            "https://printer.local/",
            "file:///etc/passwd",
            "https://a:b@birch.example/",
            "birch.example",
            "javascript:alert(1)",
        ] {
            assert!(address(no).is_err(), "{no}");
            assert!(link(no).is_err(), "{no}");
        }
        // Only the site, not a word in an address.
        assert!(address("https://birch.example/linkedin").is_ok());
    }

    #[test]
    fn a_long_page_says_its_cut() {
        let said = found("https://birch.example/j", &"word ".repeat(10_000));
        assert!(said.contains("The page goes on") && said.contains("from=\"birch.example\""));
        assert!(found("https://birch.example/j", "\n ").contains("no text"));
    }
}
