import Foundation

/// A demo thread whose answer is written as agents write on the Mac (`t-markdown`): the recap under
/// its rule, a loose numbered list that starts above 1 with a nested bullet and a code block inside
/// an item, a task list, a quote over several lines, a four-backtick fence holding a three-backtick
/// one, a picture straight after text, a link to another thread, and a notice with bold marks.
extension DemoMac {
    static func markdownThread(endingAt now: Int64) -> [(ItemBody, Int64?, ItemExtras?)] {
        let m: Int64 = 60_000
        return [
            (.user(text: "Finish the session cache: make it survive a restart, then tell me what's left.", images: 0), now - 12 * m, nil),
            (.notice("**Compacted** the conversation so far: `96K` tokens freed."), now - 11 * m, nil),
            (.assistant(text: markdownAnswer, streaming: false), nil, nil),
            (.turnEnd(tookSecs: 318), now - 6 * m, nil),
        ]
    }

    /// The answer of `t-markdown`.
    static let markdownAnswer = """
    ---
    **Done**
    The session cache survives a restart: it's written to `cache/sessions.bin` on shutdown and read back on boot.

    **Still to do**
    Nothing.

    **Found**
    #128 is merged, so the old `SESSION_NO_CACHE` flag can go.

    ## What changed

    Steps 1 and 2 were done in [Cache the session lookups](trek://thread/t-parity). The rest:

    3. Write the cache on shutdown.

       - only entries read in the last hour
       - at most `10_000` of them
         - oldest dropped first

    4. Read it back on boot, before the first request:

       ```rust
       let cache = SessionCache::load(&path).unwrap_or_default();
       ```

    5. Drop an entry whose rotation counter moved.

    Left for the release:

    - [x] Tests for a rotated token
    - [x] A cold-start benchmark
    - [ ] A note in `CHANGELOG.md`

    > A cold cache after a deploy sent every request to Postgres at once.
    > p99 spiked for about a minute.
    > Now the first requests after a boot are served from the file.

    How the docs show the reload command:

    ````markdown
    Reload the cache with:

    ```sh
    trek cache reload
    ```
    ````

    The settings page after the change:
    ![Settings, after](docs/screens/settings-after.png)
    """
}

/// A demo thread whose answer has what an iPhone finds hardest to wrap (`t-wrap`): list items with
/// long bold lead-ins, nested bullets, a table, a picture, a long path. `AnswerWrapTests` measures it.
extension DemoMac {
    static func wrapThread(endingAt now: Int64) -> [(ItemBody, Int64?, ItemExtras?)] {
        let m: Int64 = 60_000
        return [
            (.user(text: "Merge the quick entry screen, then tell me where the release stands.", images: 0), now - 9 * m, nil),
            (.assistant(text: wrapAnswer, streaming: false), nil, nil),
            (.turnEnd(tookSecs: 1_412), now - 2 * m, nil),
        ]
    }

    static let wrapAnswer = """
    ---

    **Done**
    - **Quick entry is merged** (PR #86). It passed the unit tests and the snapshot tests on iPhone, iPad and Apple Watch. Measured on the same walk before and after:

    | From opening the app | Before | After |
    |---|---|---|
    | Screens to a blank note | 5 | 1 |
    | Taps to a blank note | 7 | 1 |
    | Taps to a saved sighting | 12 | 4 |
    | Permission prompts on the way | one screen listing 4 | 0 |

    ![After: one tap to a blank note](/Users/sam/Library/Application Support/Fieldnotes/worktrees/fieldnotes-ios-quick-entry-in-one-tap/4b7d2c90-15ae-4f3b-9c68-a2e07d51f3c4/build/snapshots/iphone/after-02.png)

    - **New note opens a blank page** with the keyboard up, in the notebook you used last. With no notebook made yet, a sheet offers to start one from a template, bring one in from a file, or keep the note loose until later. The full form is still there under More details.
    - **Each permission is asked for when a note first needs it,** with a one-line reason. The rest of setup is a checklist in Settings › Get Started.
    - **All six fixes from the beta feedback are now merged:**
      - larger text;
      - photos keeping their place in a note;
      - maps saved for offline use;
      - smoother scrolling with the photo memory fix;
      - Fieldnotes' own backup recovering from empty files;
      - quick entry.
    - **Release notes for 2.3 are drafted**, in the same style as the last ones:
      `/Users/sam/Library/Application Support/Fieldnotes/worktrees/fieldnotes-ios-quick-entry-in-one-tap/docs/releases/notes-2.3.0.md`

    **Still to do**
    - **Release 2.3:** the full test run is going on main now. When it passes, I'll start the release build, which takes about 20 minutes, and won't push to main while it runs.
    - **Your beta updates itself after that.** A short walk with location turned on would confirm the offline maps, which no one has tried away from a desk yet.

    **Found**
    - **Restoring a real backup was never run,** because it would have replaced your own notes. If `fieldnotes restore` asks which copy to keep, the app stops and offers "Choose in Files".
    - **The "low contrast" fault on the New note button wasn't real.** Measured from the pixels, it was already 7.64:1, and it's 7.51:1 now. The change is its size: as wide as the card row and 44 px tall.
    """
}
