# Notes for coding agents

Several agents share this Mac, each in a worktree.

- Use `./bin/agent-cli` before hand-writing a command. Its subcommands (status, ci, crates, feature, where, logs, worktrees, disk, release, merge, phone, memory, tasks, digest, test, check, ios-build, sims, dock, perf, downloads, symbolicate) each have `--help` and `--json`.
- A release's freeze file, panic backtrace or crash report names Trek's frames only after `./bin/agent-cli symbolicate <file>` (docs/RELEASING.md, "Symbols").
- Done means merged, or blocked on something only Toby can give. First check the change in the isolated app with the verify-trek skill (`./.agents/skills/verify-trek/scripts/trek-dev check`: the crates you changed and what depends on them), open the pull request and wait for every check.
- Review your diff before opening the pull request and fix what it finds: `/code-review medium`, or a fresh sub-agent given the diff and the task, not your conclusions. A finding after the pull request costs another push and another macOS CI queue.
- Label a pull request that touches app code once: `gh pr edit <n> --add-label live`. The live checks then run on it and each later push (docs/CROSS_PLATFORM.md, "The live checks").
- Wait in the foreground, in the same turn, a minute a step: `timeout 80 gh pr checks <n> --watch --interval 20`, again until it exits. Nothing wakes a turn that ended during a build or check, and one long step keeps Toby's messages from you.
- Build with `script/cargo-locked <cargo arguments>`: it holds this Mac's build lock for that one command. Three builds at once hung the Mac.
- Merge only with `./bin/agent-cli merge <n>`: it checks CI and the live checks, which `gh pr merge` skips, and says what is missing (`--dry-run` only asks).
- Release through `.github/workflows/release.yml`; `./bin/agent-cli release` prints the flow. Beta first; stable only by promoting a beta that passed its gate, on Toby's go. Never run `script/release.sh`.
- A pull request's description has a `## Release notes` section, never last (a footer would read as a note): `New:` / `Improved:` / `Fixed:` lines for users, nothing internal or about pricing, or `None`. `./bin/agent-cli release notes` collects them.
- Stop processes by PID, never by pattern (`pkill -f`, `killall`): other agents run the same command lines.
- Never replace, move or delete `/Applications/Trek.app` while Trek runs: macOS then refuses Trek's permissions until a restart.
- Send clicks and keys to a named process or window, never the frontmost app: Toby's apps are signed in to live accounts.
- In tests, build fake tokens at run time: a literal in a provider's token shape trips GitHub's secret scanning.
- `~/Developer/Trek` often lags origin/main (Toby's own edits): run release and CI-gate commands from a worktree of origin/main or the tag.
