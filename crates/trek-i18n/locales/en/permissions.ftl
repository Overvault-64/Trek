## The system's permissions

permission-screen = Screen & System Audio Recording
permission-microphone = Microphone
permission-speech = Speech Recognition
permission-full-disk = Full Disk Access
permission-local-network = Local Network
permission-accessibility-why = Computer use: agents click and type in other apps.
permission-screen-why = Computer use and snapshots: agents see the windows they work in.
permission-microphone-why = Dictate prompts instead of typing them.
permission-speech-why = Turns what you dictate, and videos agents watch, into text.
permission-notifications-why = A banner when a thread needs you or finishes.
permission-full-disk-why = Agents work in Documents, Desktop or iCloud Drive without a prompt per folder.
permission-local-network-why = Your iPhone and other machines reach Trek on this Wi-Fi. Asked when you pair one.
permission-replaced = Trek was replaced on disk since it started, so macOS sets its permissions aside until Trek restarts.

## Asking for a feature's permissions

feature-computer-use = Computer use needs Accessibility and Screen Recording
feature-dictation = Dictation needs the Microphone and Speech Recognition
feature-banners = Banners need Notifications
feature-protected-folder = macOS kept the agent out of { $folder }
feature-computer-use-why = So the agent can click and type in other apps, and see the windows it works in.
feature-dictation-why = So Trek can hear you and turn what you say into text.
feature-banners-why = So Trek can tell you when a thread finishes while you're in another app.
feature-protected-folder-why = Full Disk Access lets agents work in Documents, Desktop and iCloud Drive without a prompt for each folder.
permission-allow = Allow { $permission }
permission-open-settings = Open { $permission } settings

## Setup's checklist

setup-agents-ready = { $name } is ready. Add others and their logins.
setup-agents-none = Install an agent CLI and sign in, or use an API key or a local model.
setup-appearance = Theme, glass, motion and text size.
setup-approvals = How much an agent may do before it asks you.
setup-api-keys = Models by the token, from OpenRouter, Anthropic, OpenAI and more.
setup-local-models = Ollama, LM Studio, llama.cpp or MLX on this computer.
setup-phone = Follow and steer threads from your phone or another computer.
setup-mac-permissions = Mac permissions
setup-mac-permissions-note = Optional: each is asked for when a feature first needs it.
setup-card = Set up the rest when you like · { $done } of { $total } done · next: { $next }
setup-card-open = Get set up

## The ways to start, with no agent ready

setup-have-claude = I pay for Claude
setup-have-chatgpt = I pay for ChatGPT
setup-start-free = Start free
setup-free-needs = Needs a free OpenRouter account, made in your browser with no card. Free models are slower and have a daily limit.
setup-not-signed-in = Installed, not signed in
# $plan: claude or chatgpt.
setup-plan-used = Uses your { $plan ->
    [claude] paid Claude plan through Claude Code
   *[chatgpt] ChatGPT plan through Codex
}.
setup-plan-sign-in = { $plan ->
    [claude] Needs a paid Claude plan. Claude Code is installed: sign in with your account.
   *[chatgpt] Needs a ChatGPT plan. Codex is installed: sign in with your account.
}
setup-plan-install = { $plan ->
    [claude] Needs a paid Claude plan. Trek installs Claude Code, then you sign in.
   *[chatgpt] Needs a ChatGPT plan. Trek installs Codex, then you sign in.
}
setup-installing = Installing { $name }…
setup-signing-in = Finish signing in to { $name } in your browser
setup-signing-in-note = Trek picks it up as soon as you're signed in.
setup-open-sign-in = Open the sign-in page
setup-not-ready = { $name } isn't ready yet
setup-use-key = Use a key instead
setup-use-terminal = Do it in a terminal
setup-other-ways = Other ways
setup-how = How do you want to start?
setup-how-note = Trek works with the AI you already pay for. No plan? Start free.
setup-way-key = An API key
setup-way-local = A model on this computer
setup-way-agent = Another agent

## Interactive artifacts: a page an agent wrote, live in a card

artifact-title = Interactive artifact
artifact-titled = Interactive artifact: { $title }
artifact-video-titled = Video: { $title }
artifact-writing = Interactive artifact being written
artifact-writing-titled = Interactive artifact being written: { $title }
artifact-building = Building…
artifact-written = Interactive · { $size } KB written; it runs once it's finished
artifact-blank = This page has nothing on it.
artifact-cut = The answer ended before this page was finished.
artifact-too-big = This page is too big to run here ({ $size } MB; Trek runs pages up to { $most } MB).
artifact-copy-code = Copy code
artifact-code-copied = Page source copied
artifact-hide-code = Hide code
artifact-show-code = Show code
artifact-video-from = Video · from { $host }
artifact-video-from-web = Video · from the web
artifact-self-contained = Interactive · self-contained, in a sandbox
artifact-in-sandbox = Interactive · in a sandbox
artifact-loads-from = Interactive · loads from { $hosts }
artifact-local-refused = Trek didn't allow { $hosts }: it leads to this computer or its network, which a page can't reach.
artifact-ask = This page wants to load from { $hosts }.
artifact-ask-public = This page wants to load from { $hosts }. Anyone can see which files a page asks this host for.
artifact-allow-always = Always allow
artifact-open-link = Open { $host }?
artifact-video-held = This video is on { $host }. It loads when you ask.
artifact-video-held-web = This video is on the web. It loads when you ask.
artifact-load-video = Load video
artifact-load-always = Always from this site
artifact-expand = Expand
artifact-open-default = Open in the default app
artifact-open-browser = Open in the browser
artifact-copy-source = Copy source
artifact-source-copied = Artifact source copied
artifact-run-again = Run again
artifact-hide-details = Hide details
artifact-needs-webview = Interactive artifacts need Microsoft's WebView2 runtime.
artifact-no-webview = Couldn't start a web view: { $why }
artifact-no-dictation = Trek can't take dictation here.
artifact-page = Interactive page
artifact-send-secret = This thread is waiting for a secret. Give it in its card or decline it, then send again.
artifact-sent = Sent from { $title }
artifact-send-archived = This card's thread is archived, so it can't send.
artifact-send-nowhere = This card isn't in a thread, so it has nowhere to send.

## How an interactive artifact's page is doing

artifact-no-container = Couldn't make the web view's container.
artifact-still-loading = Still loading…
artifact-nothing-yet = Nothing has shown on this page yet.
artifact-not-answering = This page isn’t answering yet.
artifact-stopped = This page stopped.
artifact-video-stopped = This video stopped.
artifact-part-not-loaded = Part of this page couldn’t load.
artifact-not-loaded = This page couldn’t load what it needs.
artifact-part-not-run = Part of this page didn’t run.
artifact-not-run = This page ran into a problem before it could show anything.
artifact-load-failed = Didn’t load: { $url }

## Dictation

dictation-microphone-refused = Trek needs microphone access to dictate.
dictation-speech-refused = Trek needs speech recognition to dictate.
dictation-progress = { $done } of { $total } MB
dictation-model = Whisper base (multilingual)
dictation-unbundled = Dictation needs a bundled Trek build.
dictation-no-recognizer = Speech recognition isn't available on this Mac.
dictation-no-setup = Couldn't set up recording.
dictation-no-start = Couldn't start recording.
dictation-elsewhere = Dictation is on macOS and Windows only for now.
dictation-model-downloading = The speech model is downloading. Try again once it's done.
dictation-model-not-deleted = Couldn't delete the speech model: { $error }

## Dictation on Windows, and why it couldn't start or stopped

# The paths are pages of Windows' Settings, named as Windows names them in this language.
dictation-online-off = Dictation uses Windows' online speech recognition, which is off. Turn it on in Settings › Privacy & security › Speech.
dictation-online-managed = Your organization has turned off online speech recognition, which dictation uses.
dictation-microphone-off = Windows isn't letting Trek use the microphone. Turn on microphone access for desktop apps in Settings › Privacy & security › Microphone.
dictation-no-microphone = There's no microphone to listen with. Connect one, or choose one in Settings › System › Sound.
dictation-microphone-busy = Another app has the microphone to itself. Close it, then try again.
dictation-microphone-muted = The microphone is muted in Windows. Unmute it (its key, or Settings › System › Sound › Input), then try again.
dictation-offline = Windows' online speech recognition couldn't be reached. Check the internet connection, then try again.
dictation-language-unnamed = Windows can't dictate in its speech language. Choose another in Settings › Time & language › Speech.
dictation-language = Windows can't dictate in { $language }. Choose another speech language in Settings › Time & language › Speech.
dictation-unavailable = Windows speech recognition isn't available on this PC. Press Win+H to dictate.
dictation-no-answer = Windows speech recognition didn't answer. Try again in a moment.
dictation-unclear = The sound from the microphone was too poor for Windows to make out.
dictation-ended-unexplained = Windows speech recognition stopped without saying why.
dictation-code = Windows speech recognition failed (error { $code }).
dictation-model-offline = Dictation runs on this PC, but its speech model ({ $size }) downloads the first time, and Trek couldn't reach the internet. Connect, then try again.
dictation-model-stopped = The speech model's download stopped ({ $why }). Try again: it carries on from where it stopped.
# In dictation-model-stopped's brackets, as are the three below: a few words, no capital.
dictation-model-status = the server answered { $status }
dictation-model-dropped = the connection dropped
dictation-model-not-saved = it couldn't be saved: { $error }
dictation-model-not-yet = it hasn't been downloaded yet
dictation-model-corrupt = The speech model didn't download correctly, so it was deleted. Try again to download it afresh.
dictation-no-room = There isn't room on this PC for dictation's speech model ({ $size }). Free up some space, then try again.
dictation-model-unusable = Trek couldn't load its speech model, so it was deleted. Try again to download it afresh.
dictation-no-folder = Dictation has nowhere to keep its speech model.
dictation-not-transcribed = Dictation couldn't turn the recording into text ({ $why }).
dictation-cant-run = This PC's processor can't run Trek's dictation, which needs AVX2. Press Win+H to dictate with Windows' voice typing instead.

## Trek Bots, the helper that reaches Contacts, Calendar, Reminders and Messages

helper-other-folder = This Trek isn't running on its usual data folder, so it can't use Contacts, Calendar, Reminders or Messages.
helper-late = Trek Bots took too long to answer.
helper-stopped = Trek Bots stopped before it answered.
