//! Trek's own words for the calls agents make: the titles agents' rows are saved with, and what
//! its tools' names stand for (`tool_label`, `label` in the crates that have them), as messages of
//! the catalog.

use trek_core::orchestrate as orch;
use trek_i18n::{Said, said};

/// The title a call's row was saved with ("Run command", "Read"); a title that isn't Trek's (an
/// agent's own tool) as it is.
pub fn title_label(title: &str) -> Said {
    match title {
        "Run command" => said!("tool-run"),
        "Read" => said!("tool-read"),
        "Edit" => said!("tool-edit"),
        "Write" => said!("tool-write"),
        "Delete" => said!("tool-delete"),
        "Move" => said!("tool-move"),
        "List files" => said!("tool-list"),
        "Search" => said!("tool-search"),
        "Search the web" => said!("tool-search-web"),
        "Fetch" => said!("tool-fetch"),
        "Update plan" => said!("tool-update-plan"),
        "Plan" => said!("tool-plan"),
        "Think" => said!("tool-think"),
        "Question" => said!("tool-question"),
        "Tool" => said!("tool-other"),
        other => other.into(),
    }
}

/// What a call to one of Trek's tools for sub-agents and threads did ("Checked on a sub-agent").
pub fn orchestration(title: &str) -> Option<Said> {
    let label = orch::tool_label(title).or_else(|| orch::spawn_failed_label(title))?;
    Some(match label {
        "Listed the models" => said!("threads-models"),
        "Checked on a sub-agent" => said!("threads-task-status"),
        "Read a sub-agent's answer" => said!("threads-task-result"),
        "Stopped a sub-agent" => said!("threads-task-cancel"),
        "Listed its threads" => said!("threads-list"),
        "Checked on a thread" => said!("threads-status"),
        "Read a thread's answer" => said!("threads-read"),
        "Sent a thread a message" => said!("threads-send"),
        "Searched the transcript" => said!("threads-search"),
        "Read the transcript" => said!("threads-transcript"),
        "Couldn't start a sub-agent" => said!("threads-no-sub-agent"),
        "Couldn't start a thread" => said!("threads-no-thread"),
        "Couldn't hand off" => said!("threads-no-handoff"),
        other => other.into(),
    })
}

/// What a call to one of Trek's browser or iPhone tools did ("Clicked in the page").
pub(super) fn own_tool(title: &str) -> Option<Said> {
    let label = trek_ipc::browser::label(title).or_else(|| trek_ipc::phone::label(title))?;
    Some(match label {
        "Opened a page" => said!("browser-open"),
        "Listed the browser's tabs" => said!("browser-tabs"),
        "Switched tabs" => said!("browser-switch"),
        "Closed a tab" => said!("browser-close"),
        "Went back" => said!("browser-back"),
        "Went forward" => said!("browser-forward"),
        "Reloaded the page" => said!("browser-reload"),
        "Read the page" => said!("browser-snapshot"),
        "Clicked in the page" => said!("browser-click"),
        "Typed in the page" => said!("browser-type"),
        "Had Trek fill a sign-in" => said!("browser-fill-secret"),
        "Pressed a key in the page" => said!("browser-press"),
        "Chose an option" => said!("browser-select"),
        "Hovered in the page" => said!("browser-hover"),
        "Scrolled the page" => said!("browser-scroll"),
        "Waited on the page" => said!("browser-wait"),
        "Took a screenshot of the page" => said!("browser-screenshot"),
        "Read the page's text" => said!("browser-text"),
        "Ran a script in the page" => said!("browser-script"),
        "Checked the iPhone" => said!("phone-status"),
        "Looked at the iPhone" => said!("phone-screenshot"),
        "Read the iPhone's screen" => said!("phone-elements"),
        "Waited on the iPhone" => said!("phone-wait"),
        "Tapped on the iPhone" => said!("phone-tap"),
        "Swiped on the iPhone" => said!("phone-swipe"),
        "Typed on the iPhone" => said!("phone-type"),
        "Pressed a key on the iPhone" => said!("phone-key"),
        "Went to the iPhone's Home Screen" => said!("phone-home"),
        "Opened an app on the iPhone" => said!("phone-open-app"),
        "Listed the iPhone's apps" => said!("phone-apps"),
        "Installed an app on the iPhone" => said!("phone-install"),
        "Listed files on the iPhone" => said!("phone-files"),
        "Copied a file to the iPhone" => said!("phone-push-file"),
        "Copied a file from the iPhone" => said!("phone-pull-file"),
        "Removed a file from the iPhone" => said!("phone-remove-file"),
        "Let go of the iPhone" => said!("phone-release"),
        other => other.into(),
    })
}

/// What a call to one of Paper's tools did ("Drew in Paper").
pub(super) fn paper_tool(title: &str) -> Option<Said> {
    let label = trek_core::paper::label(title)?;
    Some(match label.as_str() {
        "Read Paper's guide" => said!("paper-guide"),
        "Looked at the file in Paper" => said!("paper-file-info"),
        "Read what's selected in Paper" => said!("paper-selection"),
        "Read layers in Paper" => said!("paper-layers"),
        "Read the layer tree in Paper" => said!("paper-tree"),
        "Looked at a frame in Paper" => said!("paper-screenshot"),
        "Read a frame's code from Paper" => said!("paper-code"),
        "Read styles from Paper" => said!("paper-styles"),
        "Read an image from Paper" => said!("paper-image"),
        "Searched the design in Paper" => said!("paper-find"),
        "Looked up a font in Paper" => said!("paper-font"),
        "Read Paper's design tokens" => said!("paper-tokens"),
        "Listed files in Paper" => said!("paper-files"),
        "Read comments in Paper" => said!("paper-comments"),
        "Read a comment in Paper" => said!("paper-comment"),
        "Read who commented in Paper" => said!("paper-commenters"),
        "Created an artboard in Paper" => said!("paper-artboard"),
        "Drew in Paper" => said!("paper-draw"),
        "Restyled in Paper" => said!("paper-restyle"),
        "Changed text in Paper" => said!("paper-text"),
        "Renamed layers in Paper" => said!("paper-rename-layers"),
        "Duplicated in Paper" => said!("paper-duplicate"),
        "Moved layers in Paper" => said!("paper-move-layers"),
        "Deleted from Paper" => said!("paper-delete"),
        "Finished in Paper" => said!("paper-finish"),
        "Opened a file in Paper" => said!("paper-open-file"),
        "Created a file in Paper" => said!("paper-create-file"),
        "Created a folder in Paper" => said!("paper-create-folder"),
        "Renamed a file in Paper" => said!("paper-rename-file"),
        "Archived files in Paper" => said!("paper-archive"),
        "Restored files in Paper" => said!("paper-restore"),
        "Moved files in Paper" => said!("paper-move-files"),
        "Added a page in Paper" => said!("paper-add-page"),
        "Renamed pages in Paper" => said!("paper-rename-pages"),
        "Reordered pages in Paper" => said!("paper-reorder-pages"),
        "Resolved a comment in Paper" => said!("paper-resolve-comment"),
        "Created design tokens in Paper" => said!("paper-create-tokens"),
        "Changed design tokens in Paper" => said!("paper-change-tokens"),
        "Exported from Paper" => said!("paper-export"),
        "Exported a PDF from Paper" => said!("paper-export-pdf"),
        // A tool a later Paper added goes by its own name.
        other => match other.strip_prefix("Used Paper: ") {
            Some(tool) => said!("paper-other", tool = tool),
            None => other.into(),
        },
    })
}
