"""Accessible, local examples of Trek workflows. No prompts leave the page."""
from pathlib import Path

GLYPHS = Path(__file__).resolve().parents[3] / "ios/Trek/Assets.xcassets/Glyphs"
NAMES = ["Claude Code", "Codex", "OpenCode", "Cursor", "GitHub Copilot",
         "Kimi", "Qwen Code", "Grok", "Devin", "Goose", "Amp", "Pi"]
FAQ = [
    ("What does Trek cost?", "Trek is free and open source under Apache 2.0. Your agents’ subscriptions and API usage are separate."),
    ("Can I use my existing logins?", "Yes. Trek runs each agent’s own CLI. Sign in as you would in a terminal. You don’t need a Trek account."),
    ("Where does my code go?", "Threads, keys and settings stay on your computer. Prompts and code go to the agents and providers you choose, just as they do in a terminal."),
    ("Which computers can run Trek?", "Trek runs on macOS 13 or later and Windows 11. Linux is available as a preview."),
    ("Can I follow work from my phone?", "Trek for iPhone and iPad connects to your Mac so you can read threads and answer questions away from your desk."),
]


def mark(name):
    slug = name.lower().replace(" ", "-")
    svg = (GLYPHS / f"glyph-{slug}.imageset/{slug}.svg").read_text().strip()
    return svg.replace('<svg ', f'<svg class="agent-mark {slug}" aria-hidden="true" fill="currentColor" ', 1)


def demo(capture):
    return f'''<section id="look" class="workspace" aria-label="Interactive split view example" data-workspace>
    <div class="desk">
      <div class="winbar"><span class="lights" aria-hidden="true"><i></i><i></i><i></i></span><b>Trek</b><span>atlas-web　 /　 CLI tools</span><span>Split view</span></div>
      <div class="project"><b>Inbox</b><span data-incoming>Review the verbose flag</span>
        <small>Projects</small><strong>atlas-web</strong><span>Add a verbose flag</span><span>Review the verbose flag</span><span>Tour the startup code</span></div>
      <div class="pane">
        <strong>{mark("Claude Code")} Claude Code</strong>
        <p class="bubble">Add a --verbose flag to the CLI tools</p>
        <div data-edit><small>Read cli.rs and main.rs</small><p>Added <code>--verbose</code> to the argument parser and wired it through to the sync command.</p></div>
        <details class="patch" open><summary>cli.rs <b>+1</b></summary><pre>  struct Config {{
<span>+     verbose: bool,</span>
  }}</pre></details>
      </div>
      <div class="pane review" id="undo">
        <strong>{mark("Codex")} Codex</strong>
        <p class="bubble">Review the verbose flag</p>
        <div data-review><small>Reviewed the changes</small><p>Verbose output goes to stdout. Scripts that read the output will break. Send it to stderr.</p></div>
        <details class="patch"><summary>sync.rs <b>+1</b> <del>−1</del></summary><pre><del>− println!("Sync complete");</del>
<span>+ eprintln!("Sync complete");</span></pre></details>
      </div>
      <div class="runbar"><span data-run-label>Sample prompts · Claude Code + Codex</span><button type="button" data-run>Send both prompts ↑</button></div>
    </div>
    <aside class="float-note" aria-live="polite"><strong>{mark("Codex")} Codex <small>Review</small></strong><p data-note>One suggestion in <code>sync.rs</code></p><button type="button" data-diff>Show change ↓</button></aside>
    <p class="example">Scripted example · No agent connection needed</p>
    <details class="actual"><summary>See the full desktop capture</summary>{capture}</details>
    </section>'''


def panel(kind):
    if kind == "browser":
        content = '''<div class="address">←　→　↻　 <code>localhost:3000</code></div>
        <div class="sample-site"><strong>Field notes</strong><p>Updates from the trail.</p><button type="button" aria-pressed="false" data-pick>Subscribe</button></div>
        <p class="feedback" aria-live="polite">Pick the Subscribe button to attach it to the chat.</p>'''
    elif kind == "worktrees":
        content = '''<strong>New thread runs in</strong><div class="choices"><button type="button" aria-pressed="true" data-place="Local">Local</button><button type="button" aria-pressed="false" data-place="New worktree">New worktree</button></div>
        <p>Fix the login redirect</p><p class="feedback" aria-live="polite">Current folder · main</p>'''
    elif kind == "inbox":
        content = f'''<strong>{mark("Claude Code")} Claude Code · Inbox</strong>
        <p>Where should verbose logs go?</p>
        <div class="choices"><button type="button" aria-pressed="false" data-answer="stderr">stderr</button><button type="button" aria-pressed="false" data-answer="stdout">stdout</button></div>
        <p class="feedback" aria-live="polite">Waiting for your answer</p>'''
    elif kind == "computer-use":
        content = '''<strong>Computer use</strong><p>Computer use tools</p>
        <button type="button" role="switch" aria-checked="false" data-access>Off</button>
        <p class="feedback" aria-live="polite">Example only. No access to your computer.</p>'''
    else:
        content = f'''<strong>{mark("Claude Code")} Claude Code</strong><p>Check the plan before I edit the parser.</p>
        <button type="button" aria-expanded="false" data-consult>{mark("Codex")} Consult Codex</button>
        <p class="feedback" aria-live="polite">Advise · Get a second opinion</p>'''
    return f'<div class="stage scene-{kind}" data-panel><div class="piece">{content}</div><div class="outcome" data-result role="status" hidden><strong></strong><span></span></div><small>Interactive example</small></div>'


STEPS = [
    ("delegation", "A second opinion, right in the thread", "Ask another agent to check a plan before the first one edits a file. Its advice comes back to the same conversation.", "Explore delegation"),
    ("worktrees", "A separate checkout for each task", "Give a new thread its own Git worktree. Two agents can change the same project without writing over each other’s files.", "Explore worktrees"),
    ("browser", "Show the agent exactly what you mean", "Open a page beside the chat. Pick an element to send it to the agent, then watch the agent check the result.", "Explore the browser"),
    ("inbox", "One inbox across every project", "When a thread needs an answer, it moves to the top. Reply there while the rest keep working.", "Explore the inbox"),
]


def home(capture, rows):
    catalog = "".join(f'<h3>{row["name"]}</h3><ul>{row["items"]}</ul>' for row in rows if row["name"] != "Away from your desk")
    logos = ''.join(f'<li>{mark(n)}{n}</li>' for n in NAMES)
    steps = ''.join(f'''<section class="chapter" id="{slug}"><div><span class="number">0{i}</span>
        <h2>{title}</h2><p>{desc}</p><a href="/features/{slug}/">{link} →</a></div>{panel(slug)}</section>'''
        for i,(slug,title,desc,link) in enumerate(STEPS,1))
    faq = ''.join(f'<details><summary>{q}</summary><p>{a}</p></details>' for q,a in FAQ)
    return f'''<div class="summit">
    <section class="intro" id="top">
      <h1>Every agent. <span>One trail.</span></h1>
      <p>Run Claude Code, Codex and more side by side in one desktop app. One inbox, with the logins you already use.</p>
      <div class="actions"><a class="primary" href="#download">Download Trek ↓</a> <a href="https://github.com/dokyit/Trek">View on GitHub ↗</a></div>
      <small>Free and open source · Mac, Windows and Linux (preview)</small>
    </section>{demo(capture)}</div>
    <div class="route">
      <section id="agents" class="roster"><h2>Bring your agents.</h2><p>Trek runs each agent’s own CLI. Your subscriptions work just as they do in the terminal.</p>
        <ul>{logos}</ul><p>Also supports Droid, Antigravity CLI and other agents that speak ACP.</p>
      </section>
      <div id="features"><div id="more">{steps}</div></div>
      <section class="crossroads" id="compare"><h2>How does Trek compare?</h2><a href="/compare/">Compare desktop apps →</a></section>
      <section class="questions" id="private"><h2>Common questions</h2><div>{faq}<details id="every"><summary>What else can Trek do?</summary>{catalog}</details><a href="/support/">Get support →</a></div></section>
    </div>'''


FEATURES = {
    "browser": ("Browse beside your agent", "Pick an element and send it to the chat. Your agent can click, type and check the result while you watch."),
    "inbox": ("One inbox for every agent", "Open a question, review a plan or grant a permission. Threads waiting for you rise above your projects."),
    "worktrees": ("A Git worktree for each thread", "Start a thread in its own checkout. Each agent can edit files on a separate branch without disturbing your other work."),
    "computer-use": ("Share a Mac window with an agent", "Let your agent click and type in one window in the background while you keep working in another."),
    "delegation": ("Get a second opinion", "Ask Codex to review Claude Code’s plan before it edits a file. Choose which models to consult and how they work together."),
}
