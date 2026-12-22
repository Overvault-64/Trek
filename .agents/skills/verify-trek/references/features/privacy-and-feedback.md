# Privacy and feedback

## What it does

Trek asks everyone once for each list of what's shared (`SHARED_LIST` in `trek-telemetry`, a number of its own, not the app's version), in a small card, whether it may share anonymous usage data: what's shared (usage counts, crash and error reports, the version, OS and architecture), the usage totals, what the list added, what never is (prompts, code, file names, paths, transcripts, keys, account emails), a link to the policy, and No or Yes, two buttons of one size. After an earlier answer, what the list added comes first; in a window too small for the whole list, its lower edge fades while there's more below. It comes once the main window is in front and quiet: not over onboarding, a request waiting for an answer, a sign-in under way, or another card or menu. Until it's answered an earlier answer holds for what it covered; × or Esc is no answer, changes nothing, and this list isn't asked about again. With a yes it keeps a random install id and sends a few events to PostHog in the background: `install` once, `app_opened` at most once a day, `app_updated`, `feature_used` counts of agents and tools, and the panics of earlier runs with paths and secrets taken out. A yes also covers **usage totals** (from 0.4.58): `tokens_used` (each day's token counts and their API-price cost by agent and model, summed on this computer), `feature_used` counts of a few actions (`thread-started`, `sub-agent`, `handoff`, the `study-…` ones, `note-created`, `turn-stopped`, `turn-failed` with `turn-failed:not_signed_in` / `:network` / `:other`, and the new-thread screen's setup steps, `setup-shown`, `setup-start:<agent>` … `setup-ready:<agent>`) and `setup` once a day, once the agents were looked for (counts of projects, threads and agents that can answer, the theme, glass and the phone server on or off). The day's counts and tokens go as Trek quits (what can't go then goes at the next launch), and the next day for a Trek left open. docs/PRIVACY.md has the full list of names. Without a PostHog key in the build, with `DO_NOT_TRACK` set, in tests and in the isolated verify profile, nothing is sent. docs/PRIVACY.md lists every event and property.

**Settings → Privacy** changes the answer (`privacy-consent`) and the one about usage totals (`privacy-totals`, off and disabled while nothing is shared), shows the install id (Reset makes a new one), where it goes, what's waiting, and exactly what was last sent (Show). **Send feedback…** (Help menu, ⌘K, Settings → About) opens a form: what happened, Bug / Idea / Other, an optional email, Include diagnostics (version, OS, architecture, recent errors and the last 200 log lines, scrubbed), a line saying what it sends and Show all for the whole report, then Send (PostHog's `feedback` event, no yes to telemetry needed), Copy report, or Report a bug on GitHub (a pre-filled issue, never the email).

## Reach it as a user

The card comes up by itself once for each list. Settings → Privacy, or Help → Send Feedback…

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev open settings:privacy
./.agents/skills/verify-trek/scripts/trek-dev screenshot privacy
# The verify profile never puts the card up by itself, and sends nothing:
./.agents/skills/verify-trek/scripts/trek-dev control privacy-demo card
./.agents/skills/verify-trek/scripts/trek-dev control click consent-yes      # or consent-no
./.agents/skills/verify-trek/scripts/trek-dev control privacy-demo card-yes  # for an earlier yes; card-no for an earlier no
# The feedback form as a build with a key draws it, without one, after a failed send, and sent:
./.agents/skills/verify-trek/scripts/trek-dev control privacy-demo feedback   # or nokey, failed, sent
./.agents/skills/verify-trek/scripts/trek-dev control click feedback-show
```

## Code

`crates/trek-telemetry/` (consent and state, events, queue and retries, scrubbing, feedback, the background loop); `crates/trek-app/src/privacy.rs` (start, the card, counted names), `feedback.rs` (the form), `settings_view/privacy.rs` (the page); panics' reports in `crates/trek-logging/src/lib.rs`. The key comes from `TREK_POSTHOG_KEY`/`TREK_POSTHOG_HOST` at build time (release.yml's repository variables) or `telemetry/posthog.toml` in the data folder. Tests: `cargo test -p trek-telemetry`, `crates/trek-app/tests/privacy.rs`. Download counts: `./bin/agent-cli downloads`.

## Verify

A yes given before the totals existed doesn't cover them (no `tokens_used`, `setup` or action counts until a yes to the card or their switch), and a no to them drops what was counted and queued for them alone. A yes to the totals from before list 1 doesn't cover the setup's steps or `turn-failed:<why>` (`totals_list` in `state.json`) until a yes to the card, or the totals turned off and on again (Settings says so for someone who closed the card). Token totals carry only numbers, Trek's own agent names and a priced model's id (anything else is `other`). Nothing goes before a yes, without a key, with `DO_NOT_TRACK`, or from a test profile; a no drops what was waiting. A crash report and feedback logs carry no path under the home folder, no project or file name, no email and no secret. The card shows once for each list, and only after onboarding. Feedback says where it goes before it goes, and copies the report when it can't.
