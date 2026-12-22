//! The readers that cut what a person, an agent or another machine wrote, and can be called with a
//! text alone: `odd_texts.rs` gives them random ones, `saved_texts.rs` this computer's.

use std::ops::Range;
use trek_app::{machines::PairLink, pr_card, share::render};
use trek_core::{bots::group, import, media, node, notes, recover, registry, scrub, staff};

/// Each reader over `text`, with `part` of it selected; `other` where one takes a second text.
pub fn all(text: &str, other: &str, part: Range<usize>, members: &[group::Member]) {
    notes::title_of(text);
    notes::images(text);
    notes::files(text);
    notes::attachment_names(text);
    notes::insert_lines(text, part.clone(), other);
    notes::newline(text, part.clone());
    notes::color(text, part.clone(), "#aabbcc", true);
    notes::toggle_check(text, part.start % 20);
    for (open, close) in [("**", "**"), ("<u>", "</u>")] {
        let once = notes::wrap(text, part.clone(), open, close);
        notes::wrap(&once.text, once.selection, open, close);
    }
    for block in [
        notes::Block::Bullets,
        notes::Block::Numbers,
        notes::Block::Checklist,
        notes::Block::Heading(2),
        notes::Block::Quote,
    ] {
        let once = notes::toggle_block(text, part.clone(), block);
        notes::toggle_block(&once.text, once.selection, block);
    }
    scrub::redact_private_keys(text);
    scrub::redact_secrets(text);
    scrub::ip_addresses(text);
    scrub::without_quoted_text(text);
    scrub::replace_ignoring_case(text, other, "x");
    scrub::replace_word(text, other, "x");
    media::manifest_in(text);
    media::remote_video(text);
    media::mention_of(text);
    media::rewrite_mentions(text, |word| {
        (word.len() % 2 == 0).then(|| other.to_string())
    });
    media::split_attached(text, |path| path.as_os_str().len() % 2 == 0);
    recover::classify(text);
    recover::plain(text);
    node::missing_in_output(text);
    import::title_from(text);
    registry::command_segments(text);
    registry::id_from_name(text);
    registry::bare_version(text);
    group::mentions(text, members);
    group::typing_mention(text);
    staff::redact::short(text, part.start);
    staff::redact::taken_out(text);
    render::redact_paths(
        text,
        &render::Redact {
            home: Some("/Users/ann".into()),
            project: Some("/Users/ann/work".into()),
        },
    );
    render::slug(text);
    pr_card::calls(other, text);
    pr_card::read("card", text);
    pr_card::summary(text);
    pr_card::run_id_in(text);
    pr_card::pr_url(text);
    pr_card::gh_failure(text);
    let _ = PairLink::parse(text);
    let _ = PairLink::parse(&format!("trek://pair?host={other}&name={text}"));
}
