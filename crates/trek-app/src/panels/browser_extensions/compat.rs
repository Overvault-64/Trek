//! Chrome APIs WebKit's extensions lack, made from what WebKit has or answered by Trek, for the
//! extensions Trek unpacked (macOS). WebKit runs an extension's background as it is, and a
//! background that touches an API WebKit doesn't have stops there (Grammarly at
//! `chrome.storage.managed`, Bitwarden and 1Password at `chrome.notifications`, Privacy Badger at
//! `chrome.webRequest.OnBeforeSendHeadersOptions`). So before WebKit reads one, Trek puts a
//! script of its own (`trek-shim.js`, [`SHIM`]) in front of its background (an MV3 service
//! worker is started by a wrapper beside it, `trek-background.js`, that imports the shim by its
//! version, then the extension's own worker; a `scripts` list starts with it) and of each of its
//! pages, adds `nativeMessaging` to its permissions for Trek's own channel (`bridge`), and, when
//! it has DevTools panels, writes Trek's page to show them in ([`DEVTOOLS_FILE`]).
//!
//! What the shim adds is listed in `trek-shim.js` itself: constants and events made from what
//! WebKit has, fixes to what WebKit hands extensions (an iframe's request typed `main_frame`, a
//! sender without an `origin`), and the APIs Trek answers over its channel (`notifications`,
//! `offscreen`, `identity.launchWebAuthFlow`, `idle`, `downloads`, `sidePanel`) or answers
//! honestly as not changeable here (`privacy`), `permissions` for the names WebKit throws at,
//! which cookie changed (`cookies.onChanged`), and a worker's `WebSocket`, which stops the whole
//! extension in WebKit ([`SOCKETS_FILE`]). A folder of the user's own (an unpacked extension they
//! develop) is never changed.

use serde_json::Value;
use std::path::Path;

/// The shim's file, beside the background it runs before.
pub const SHIM_FILE: &str = "trek-shim.js";
/// The MV3 wrapper that starts the shim and then the extension's own service worker.
pub const WRAPPER_FILE: &str = "trek-background.js";

/// The shim (see the module's notes, and the file itself). Plain script: it runs as a classic
/// worker's first `importScripts`, an ES module's first import, an MV2 background's first script,
/// or an extension page's first `<script>`.
pub const SHIM: &str = include_str!("trek-shim.js");

/// The permission the shim needs for Trek's own channel (`runtime.sendNativeMessage` to
/// `dev.trek.browser`, see `bridge`), added to an extension that didn't ask for it.
pub const BRIDGE_PERMISSION: &str = "nativeMessaging";
/// The manifest key that lists what Trek added (`BRIDGE_PERMISSION`), so the Extensions page
/// still says only what the extension itself asked for.
pub const ADDED_KEY: &str = "trek_added_permissions";
/// What an extension page gets as its first script (`page_tag`, with the shim's version).
const PAGE_TAG_START: &str = "<script src=\"/trek-shim.js";

/// Trek's page for an extension's DevTools panels (in its folder, so it is one of its pages).
pub const DEVTOOLS_FILE: &str = "trek-devtools.html";

/// Trek's page for the WebSockets of an extension's background (in its folder, for the same
/// reason), and its script: WebKit can't open one from a worker (`trek-shim.js`).
pub const SOCKETS_FILE: &str = "trek-sockets.html";
const SOCKETS_JS: &str = include_str!("trek-sockets.js");

fn sockets_files() -> [(String, String); 2] {
    let page = format!(
        "<!doctype html>\n<html><head>{}<meta charset=\"utf-8\"><title>Sockets</title></head>\
         <body><script src=\"/trek-sockets.js?v={}\"></script></body></html>\n",
        page_tag(),
        version()
    );
    [
        (SOCKETS_FILE.to_string(), page),
        ("trek-sockets.js".to_string(), SOCKETS_JS.to_string()),
    ]
}

/// What starts the DevTools page inside Trek's: the inspected tab is the one in front.
const DEVTOOLS_JS: &str = r#"// Added by Trek: runs the extension's DevTools page for the tab in front (see trek-shim.js).
chrome.tabs.query({ active: true, lastFocusedWindow: true }).then(([tab]) => {
  const page = document.body.dataset.page;
  document.title = `${chrome.runtime.getManifest().name}: ${tab ? tab.title || tab.url : 'no tab'}`;
  if (!tab) { document.getElementById('trek-devtools-panels').textContent = 'Open a page in the Browser first.'; return; }
  const frame = document.createElement('iframe');
  frame.hidden = true;
  frame.src = `/${page.replace(/^\//, '')}${page.includes('?') ? '&' : '?'}trek_tab=${tab.id}`;
  document.body.appendChild(frame);
});
"#;

fn devtools_host(page: &str) -> String {
    let page = page.replace(['"', '<', '>', '&'], "");
    format!(
        "<!doctype html>\n<html><head>{}<meta charset=\"utf-8\"><title>DevTools</title>\n<style>\n\
         :root {{ color-scheme: light dark; font: 12px -apple-system, sans-serif; }}\n\
         body {{ margin: 0; height: 100vh; display: flex; flex-direction: column; }}\n\
         #trek-devtools-tabs {{ display: flex; gap: 2px; padding: 4px 6px; border-bottom: 1px solid rgba(128,128,128,.3); }}\n\
         #trek-devtools-tabs button {{ font: inherit; border: 0; background: none; padding: 4px 10px; border-radius: 5px; color: inherit; }}\n\
         #trek-devtools-tabs button[aria-selected=true] {{ background: rgba(128,128,128,.22); }}\n\
         #trek-devtools-panels {{ flex: 1; position: relative; }}\n\
         #trek-devtools-panels iframe {{ position: absolute; inset: 0; width: 100%; height: 100%; border: 0; }}\n\
         </style></head>\n<body data-page=\"{page}\"><div id=\"trek-devtools-tabs\"></div>\
         <div id=\"trek-devtools-panels\"></div><script src=\"/trek-devtools.js\"></script></body></html>\n",
        page_tag()
    )
}

/// The shim's version: a hash of it (and of the script beside it, [`SOCKETS_JS`]). Its address carries it (`trek-shim.js?v=…`) because WebKit
/// keeps a background's imported scripts from its first run, fetching them again only when the
/// background's own script changes: the wrapper (or page) naming a new version is that change.
pub fn version() -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for b in SHIM.bytes().chain(SOCKETS_JS.bytes()) {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// The shim's file name with its version, as a script names it.
fn shim_ref() -> String {
    format!("{SHIM_FILE}?v={}", version())
}

fn page_tag() -> String {
    format!("<script src=\"/{}\"></script>", shim_ref())
}

/// What [`patch`] does to a manifest: the files to write beside it (path in the folder, text),
/// and the manifest as it should be, when it changes.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub files: Vec<(String, String)>,
    pub manifest: Option<Value>,
}

/// The shim's place for `manifest`'s background (see the module's notes), with the shim at the
/// folder's root for its pages, and Trek's channel among its permissions.
pub fn plan(manifest: &Value) -> Plan {
    if !manifest.is_object() {
        return Plan::default();
    }
    let mut plan = background_plan(manifest);
    if !plan.files.iter().any(|(f, _)| f == SHIM_FILE) {
        plan.files.push((SHIM_FILE.to_string(), SHIM.to_string()));
    }
    // Beside `scripts` a worker isn't run (`background_plan`), and those have a page's sockets.
    let background = &manifest["background"];
    if background["service_worker"].is_string() && !background["scripts"].is_array() {
        plan.files.extend(sockets_files());
    }
    // An extension with DevTools panels gets Trek's page to show them in (`trek-shim.js`'s
    // `chrome.devtools`).
    if let Some(page) = manifest["devtools_page"].as_str() {
        plan.files
            .push((DEVTOOLS_FILE.to_string(), devtools_host(page)));
        plan.files
            .push(("trek-devtools.js".to_string(), DEVTOOLS_JS.to_string()));
    }
    let base = plan.manifest.as_ref().unwrap_or(manifest);
    let has = |list: &Value| {
        list.as_array()
            .is_some_and(|a| a.iter().any(|p| p.as_str() == Some(BRIDGE_PERMISSION)))
    };
    if !has(&base["permissions"]) {
        let mut patched = base.clone();
        match patched["permissions"].as_array_mut() {
            Some(list) => list.push(Value::String(BRIDGE_PERMISSION.into())),
            None => patched["permissions"] = Value::Array(vec![BRIDGE_PERMISSION.into()]),
        }
        // Asked for later (`optional_permissions`), it was the extension's own wish: not added.
        if !has(&base["optional_permissions"]) {
            match patched[ADDED_KEY].as_array_mut() {
                Some(list) => list.push(Value::String(BRIDGE_PERMISSION.into())),
                None => patched[ADDED_KEY] = Value::Array(vec![BRIDGE_PERMISSION.into()]),
            }
        }
        plan.manifest = Some(patched);
    }
    plan
}

/// The shim in front of `manifest`'s background (see the module's notes); nothing for an
/// extension without a script background (a background page, or none).
fn background_plan(manifest: &Value) -> Plan {
    // A manifest with both (Firefox's `scripts` beside Chrome's worker, as Privacy Badger has):
    // WebKit runs the scripts, so the shim goes in front of those.
    let background = &manifest["background"];
    if background["service_worker"].is_string() && background["scripts"].is_array() {
        let mut only = manifest.clone();
        if let Some(b) = only["background"].as_object_mut() {
            b.remove("service_worker");
        }
        let plan = background_plan(&only);
        return Plan {
            files: plan.files,
            manifest: plan.manifest.map(|mut m| {
                m["background"]["service_worker"] = background["service_worker"].clone();
                m
            }),
        };
    }
    if let Some(worker) = background["service_worker"].as_str() {
        let lead = if worker.starts_with('/') { "/" } else { "" };
        let path = worker.trim_start_matches('/');
        let (dir, name) = match path.rsplit_once('/') {
            Some((dir, name)) => (format!("{dir}/"), name),
            None => (String::new(), path),
        };
        let mut files = vec![(format!("{dir}{SHIM_FILE}"), SHIM.to_string())];
        // Already started by Trek's wrapper: only the shim is brought up to date.
        if name == WRAPPER_FILE {
            return Plan {
                files,
                manifest: None,
            };
        }
        let module = background["type"].as_str() == Some("module");
        // Beside the worker, so what it imports (or `importScripts`) resolves as it did.
        let wrapper = if module {
            format!("import './{}';\nimport './{name}';\n", shim_ref())
        } else {
            format!(
                "importScripts('{}', '{}');\n",
                shim_ref(),
                name.replace('\'', "\\'")
            )
        };
        files.push((format!("{dir}{WRAPPER_FILE}"), wrapper));
        let mut patched = manifest.clone();
        patched["background"]["service_worker"] =
            Value::String(format!("{lead}{dir}{WRAPPER_FILE}"));
        return Plan {
            files,
            manifest: Some(patched),
        };
    }
    if let Some(scripts) = background["scripts"].as_array() {
        let files = vec![(SHIM_FILE.to_string(), SHIM.to_string())];
        let first = scripts.first().and_then(Value::as_str);
        if first.is_some_and(|s| s.trim_start_matches('/') == SHIM_FILE) {
            return Plan {
                files,
                manifest: None,
            };
        }
        let mut patched = manifest.clone();
        let mut list = vec![Value::String(SHIM_FILE.to_string())];
        list.extend(scripts.iter().cloned());
        patched["background"]["scripts"] = Value::Array(list);
        return Plan {
            files,
            manifest: Some(patched),
        };
    }
    Plan::default()
}

/// Whether the background of the extension in `folder` (one Trek unpacked and patched) tells
/// Trek that it runs: a worker does, started by Trek's wrapper.
pub fn says_it_runs(folder: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(folder.join("manifest.json")) else {
        return false;
    };
    let manifest: Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let background = &manifest["background"];
    let worker = background["service_worker"].as_str().unwrap_or("");
    !background["scripts"].is_array() && worker.rsplit('/').next() == Some(WRAPPER_FILE)
}

/// Put the shim in front of the background of the unpacked extension in `folder` (one Trek
/// unpacked: never call it on a folder of the user's). Run again, it brings the shim up to date.
pub fn patch(folder: &Path) -> Result<(), String> {
    let path = folder.join("manifest.json");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let manifest: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Its manifest.json doesn't parse ({e})."))?;
    let plan = plan(&manifest);
    for (file, text) in &plan.files {
        let to = folder.join(file);
        if std::fs::read_to_string(&to).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(&to, text).map_err(|e| format!("{file}: {e}"))?;
        }
    }
    if let Some(manifest) = plan.manifest {
        let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
    }
    // A wrapper written by an earlier Trek names an older shim: it names this one now.
    if let Some(worker) = manifest["background"]["service_worker"].as_str() {
        let worker = worker.trim_start_matches('/');
        let dir = worker.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let wrapper = folder.join(dir).join(WRAPPER_FILE);
        if let Ok(text) = std::fs::read_to_string(&wrapper) {
            let fresh = with_shim_version(&text);
            if fresh != text {
                std::fs::write(&wrapper, fresh).map_err(|e| format!("{WRAPPER_FILE}: {e}"))?;
            }
        }
    }
    patch_pages(folder, folder, 0);
    Ok(())
}

/// `text` (a wrapper or a page) naming this version of the shim wherever it names one.
pub fn with_shim_version(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(at) = rest.find(SHIM_FILE) {
        let end = at + SHIM_FILE.len();
        out.push_str(&rest[..at]);
        out.push_str(&shim_ref());
        rest = &rest[end..];
        // Drop an older version's `?v=…`.
        if let Some(after) = rest.strip_prefix("?v=") {
            let n = after.chars().take_while(|c| c.is_ascii_hexdigit()).count();
            rest = &after[n..];
        }
    }
    out.push_str(rest);
    out
}

/// Put the shim in front of every page in `dir` (its popup, options, offscreen documents, side
/// panel): an extension's pages call the same APIs its background does.
fn patch_pages(root: &Path, dir: &Path, depth: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if depth < 8 && !name.starts_with('_') && name != "node_modules" {
                patch_pages(root, &path, depth + 1);
            }
            continue;
        }
        if !(name.ends_with(".html") || name.ends_with(".htm")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(patched) = page_with_shim(&text) {
            let _ = std::fs::write(&path, patched);
        }
    }
    let _ = root;
}

/// `html` with the shim as its first script, or `None` when it already has it.
pub fn page_with_shim(html: &str) -> Option<String> {
    if html.contains(PAGE_TAG_START) {
        let fresh = with_shim_version(html);
        return (fresh != html).then_some(fresh);
    }
    let lower = html.to_ascii_lowercase();
    // After `<head …>`, else `<html …>`, else a doctype, else at the very start.
    let after = |tag: &str| -> Option<usize> {
        let at = lower.find(tag)?;
        let next = lower[at + tag.len()..].chars().next()?;
        if next != '>' && !next.is_whitespace() {
            return None;
        }
        Some(at + lower[at..].find('>')? + 1)
    };
    let at = after("<head")
        .or_else(|| after("<html"))
        .or_else(|| after("<!doctype"))
        .unwrap_or(0);
    Some(format!("{}{}{}", &html[..at], page_tag(), &html[at..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_module_worker_is_started_by_a_wrapper_beside_it() {
        let m = json!({
            "manifest_version": 3,
            "background": { "service_worker": "/js/background.js", "type": "module" },
            "key": "abc",
        });
        let plan = plan(&m);
        let [sockets, sockets_js] = sockets_files();
        assert_eq!(
            plan.files,
            vec![
                ("js/trek-shim.js".to_string(), SHIM.to_string()),
                (
                    "js/trek-background.js".to_string(),
                    format!("import './{}';\nimport './background.js';\n", shim_ref())
                ),
                // At the root too, for its pages.
                ("trek-shim.js".to_string(), SHIM.to_string()),
                sockets,
                sockets_js,
            ]
        );
        let patched = plan.manifest.unwrap();
        assert_eq!(
            patched["background"]["service_worker"],
            "/js/trek-background.js"
        );
        assert_eq!(patched["background"]["type"], "module");
        // The rest of the manifest (its key: its id) is as it was.
        assert_eq!(patched["key"], "abc");
    }

    #[test]
    fn a_classic_worker_imports_the_shim_first() {
        let m = json!({ "background": { "service_worker": "background.js" } });
        let plan = plan(&m);
        assert_eq!(
            plan.files[1],
            (
                "trek-background.js".to_string(),
                format!("importScripts('{}', 'background.js');\n", shim_ref())
            )
        );
        // One shim at the root serves the worker and the pages; the page for its sockets follows.
        assert_eq!(plan.files.len(), 4);
        assert_eq!(plan.files[2..], sockets_files());
        assert_eq!(
            plan.manifest.unwrap()["background"]["service_worker"],
            "trek-background.js"
        );
    }

    #[test]
    fn trek_s_channel_is_added_and_marked_as_trek_s() {
        let m = json!({ "permissions": ["storage"] });
        let patched = plan(&m).manifest.unwrap();
        assert_eq!(
            patched["permissions"],
            json!(["storage", "nativeMessaging"])
        );
        assert_eq!(patched[ADDED_KEY], json!(["nativeMessaging"]));
        // One that asks for it itself keeps it as its own.
        let m = json!({ "permissions": ["nativeMessaging"] });
        assert_eq!(plan(&m).manifest, None);
        let m = json!({ "optional_permissions": ["nativeMessaging"] });
        let patched = plan(&m).manifest.unwrap();
        assert_eq!(patched["permissions"], json!(["nativeMessaging"]));
        assert!(patched.get(ADDED_KEY).is_none());
    }

    #[test]
    fn patched_again_only_trek_s_own_files_are_written() {
        let m = json!({ "background": { "service_worker": "build/trek-background.js" }, "permissions": ["nativeMessaging"] });
        let again = plan(&m);
        assert_eq!(again.manifest, None);
        let [sockets, sockets_js] = sockets_files();
        assert_eq!(
            again.files,
            vec![
                ("build/trek-shim.js".to_string(), SHIM.to_string()),
                ("trek-shim.js".to_string(), SHIM.to_string()),
                sockets,
                sockets_js,
            ]
        );
        let m = json!({ "background": { "scripts": ["trek-shim.js", "bg.js"] }, "permissions": ["nativeMessaging"] });
        assert_eq!(plan(&m).manifest, None);
    }

    #[test]
    fn with_scripts_and_a_worker_the_scripts_get_the_shim() {
        let m = json!({ "background": { "scripts": ["js/background.js"], "service_worker": "js/background.js", "type": "module" } });
        let plan = plan(&m);
        // Those run in a page, whose sockets work.
        assert!(plan.files.iter().all(|(f, _)| f != SOCKETS_FILE));
        let patched = plan.manifest.unwrap();
        assert_eq!(
            patched["background"],
            json!({ "scripts": ["trek-shim.js", "js/background.js"], "service_worker": "js/background.js", "type": "module" })
        );
    }

    #[test]
    fn an_mv2_background_starts_with_the_shim() {
        let m = json!({ "background": { "scripts": ["lib.js", "bg.js"], "persistent": false } });
        let patched = plan(&m).manifest.unwrap();
        assert_eq!(
            patched["background"]["scripts"],
            json!(["trek-shim.js", "lib.js", "bg.js"])
        );
        assert_eq!(patched["background"]["persistent"], false);
    }

    #[test]
    fn a_background_page_or_none_gets_only_the_page_shim() {
        let p = plan(&json!({ "background": { "page": "bg.html" } }));
        assert_eq!(
            p.files,
            vec![("trek-shim.js".to_string(), SHIM.to_string())]
        );
        assert_eq!(
            p.manifest.unwrap()["background"],
            json!({ "page": "bg.html" })
        );
    }

    #[test]
    fn a_page_gets_the_shim_as_its_first_script_once() {
        let page =
            "<!DOCTYPE html>\n<html lang=en><head>\n<script src=popup.js></script></head></html>";
        let once = page_with_shim(page).unwrap();
        assert_eq!(
            once,
            format!(
                "<!DOCTYPE html>\n<html lang=en><head>{}\n<script src=popup.js></script></head></html>",
                page_tag()
            )
        );
        assert_eq!(page_with_shim(&once), None);
        // A page an earlier Trek patched names this shim now.
        let older = once.replace(&shim_ref(), "trek-shim.js?v=0badf00d");
        assert_eq!(page_with_shim(&older), Some(once.clone()));
        assert_eq!(
            with_shim_version("importScripts('trek-shim.js', 'sw.js');"),
            format!("importScripts('{}', 'sw.js');", shim_ref())
        );
        // `<header>` isn't `<head>`; no head: after `<html>`; nothing: at the start.
        assert_eq!(
            page_with_shim("<html><body><header>x</header></body></html>").unwrap(),
            format!("<html>{}<body><header>x</header></body></html>", page_tag())
        );
        assert_eq!(
            page_with_shim("<div id=root></div>").unwrap(),
            format!("{}<div id=root></div>", page_tag())
        );
    }

    #[test]
    fn patching_a_folder_twice_changes_it_once() {
        let dir = std::env::temp_dir().join(format!("trek-compat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("js")).unwrap();
        std::fs::create_dir_all(dir.join("popup")).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            r#"{"background":{"service_worker":"js/bg.js","type":"module"}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("popup/popup.html"), "<html><head></head></html>").unwrap();
        patch(&dir).unwrap();
        let once = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
        let page = std::fs::read_to_string(dir.join("popup/popup.html")).unwrap();
        patch(&dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("manifest.json")).unwrap(),
            once
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("popup/popup.html")).unwrap(),
            page
        );
        assert!(page.contains(&page_tag()));
        assert!(once.contains("js/trek-background.js"));
        assert!(once.contains("nativeMessaging"));
        assert_eq!(
            std::fs::read_to_string(dir.join("js/trek-background.js")).unwrap(),
            format!("import './{}';\nimport './bg.js';\n", shim_ref())
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("js/trek-shim.js")).unwrap(),
            SHIM
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("trek-shim.js")).unwrap(),
            SHIM
        );
        assert!(says_it_runs(&dir));
        // One with `scripts` beside its worker runs those, in a page; and one not patched can't.
        for background in [
            r#"{"service_worker":"trek-background.js","scripts":["bg.js"]}"#,
            r#"{"service_worker":"bg.js"}"#,
        ] {
            let manifest = format!(r#"{{"background":{background}}}"#);
            std::fs::write(dir.join("manifest.json"), manifest).unwrap();
            assert!(!says_it_runs(&dir), "{background}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A background WebKit started without the extension's APIs is told from one that runs by
    /// what it says itself, before any code of the extension's: a worker does, a page doesn't.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_background_worker_tells_trek_that_it_runs() {
        let said_in = |setup: &str| {
            run_shim(
                &format!(
                    r#"
                    const said = [];
                    {setup}
                    globalThis.chrome = {{
                      runtime: {{ id: 'x', sendNativeMessage: (app, m) => {{ said.push([app, m.method]); return Promise.resolve({{ value: null }}); }} }},
                    }};
                    "#
                ),
                "async () => said",
            )
        };
        assert_eq!(said_in(""), json!([["dev.trek.browser", "background.up"]]));
        assert_eq!(
            said_in(
                "globalThis.window = globalThis; globalThis.top = globalThis; globalThis.close = () => {};\
                 globalThis.document = { readyState: 'complete', addEventListener() {}, querySelectorAll: () => [] };"
            ),
            json!([])
        );
    }

    /// The shim run by the system's own JavaScript, after `before` (what WebKit gives it) and
    /// in front of `js`, which answers a promise.
    #[cfg(target_os = "macos")]
    fn run_shim(before: &str, js: &str) -> Value {
        use std::hash::{Hash as _, Hasher as _};
        let mut name = std::collections::hash_map::DefaultHasher::new();
        js.hash(&mut name);
        let file = std::env::temp_dir().join(format!(
            "trek-shim-{}-{:x}.js",
            std::process::id(),
            name.finish()
        ));
        std::fs::write(
            &file,
            format!("{before}\n{SHIM}\n({js})().then((v) => print(JSON.stringify(v)), (e) => print(JSON.stringify(String(e))));\n"),
        )
        .unwrap();
        let out = std::process::Command::new(
            "/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc",
        )
        .arg(&file)
        .output()
        .unwrap();
        let _ = std::fs::remove_file(&file);
        let text = String::from_utf8_lossy(&out.stdout);
        serde_json::from_str(text.trim())
            .unwrap_or_else(|e| panic!("{e}: {text}{}", String::from_utf8_lossy(&out.stderr)))
    }

    /// `run_shim` with a `chrome.permissions` that does as WebKit's: it throws at a permission's
    /// name it doesn't know.
    #[cfg(target_os = "macos")]
    fn with_webkit_permissions(js: &str) -> Value {
        run_shim(
            r#"
            const asks = [];
            const chrome = { runtime: { id: 'x', getManifest: () => ({ permissions: ['tabs', 'idle'], optional_permissions: ['privacy', 'history', 'bookmarks'] }) } };
            const call = (name, answer) => (details, callback) => {
              for (const p of details.permissions || []) {
                if (!['tabs', 'bookmarks'].includes(p)) throw new Error(`Invalid call to permissions.${name}(). The 'permissions' value is invalid, because '${p}' is not a valid permission.`);
              }
              for (const o of details.origins || []) {
                if (/:\d+\//.test(o)) throw new Error(`Invalid call to permissions.${name}(). The 'origins' value is invalid, because '${o}' is not a valid pattern.`);
              }
              if (name !== 'contains') asks.push([name, details]);
              const value = answer(details);
              if (callback) { callback(value); return undefined; }
              return Promise.resolve(value);
            };
            const held = (d) => (d.permissions || []).every((p) => p === 'tabs') && !(d.origins || []).includes('https://b.example/*');
            chrome.permissions = {
              contains: call('contains', held), request: call('request', () => true), remove: call('remove', () => true),
              getAll: () => Promise.resolve({ permissions: ['tabs'], origins: ['https://a.example/*'] }),
            };
            globalThis.chrome = chrome;
            const said = (f) => new Promise((r) => { try { r(f()); } catch (e) { r(`threw: ${e.message}`); } }).catch((e) => `failed: ${e.message}`);
            "#,
            js,
        )
    }

    /// Bitwarden asks `permissions.contains({permissions: ['privacy']})` before its sign-in
    /// screen: WebKit throws at the name, and its popup stayed empty. Chrome answers.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_permission_webkit_doesnt_know_is_answered_not_thrown_at() {
        let got = with_webkit_permissions(
            r#"async () => [
                await said(() => chrome.permissions.contains({ permissions: ['privacy'] })),
                await new Promise((r) => chrome.permissions.contains({ permissions: ['privacy'] }, r)),
                await said(() => chrome.permissions.contains({ permissions: ['idle'] })),
                await said(() => chrome.permissions.contains({ permissions: ['idle', 'tabs'] })),
                await said(() => chrome.permissions.contains({ permissions: ['idle', 'bookmarks'] })),
                await said(() => chrome.permissions.contains({ permissions: ['idle'], origins: ['https://b.example/*'] })),
                await said(() => chrome.permissions.contains({ origins: ['http://a.example:3000/*'] })),
                await said(() => chrome.permissions.contains({ origins: ['https://b.example:8443/*', 'http://[::1]:80/*'] })),
                await said(() => chrome.permissions.request({ permissions: ['privacy', 'bookmarks'] })),
                await said(() => chrome.permissions.request({ permissions: ['idle'] })),
                await said(() => chrome.permissions.remove({ permissions: ['privacy'] })),
                await said(() => chrome.permissions.remove({ permissions: ['idle'] })),
                (await chrome.permissions.getAll()).permissions,
                asks,
            ]"#,
        );
        assert_eq!(
            got,
            json!([
                false,
                false,
                true,
                true,
                false,
                false,
                // A site named with its port.
                true,
                false,
                // Not asked for: the user is never asked for half of what it wants.
                false,
                true,
                true,
                "failed: You cannot remove required permissions.",
                ["tabs", "idle"],
                []
            ])
        );
    }

    /// What WebKit knows goes to it as it was asked, at once (`request` needs the user's click).
    #[cfg(target_os = "macos")]
    #[test]
    fn a_permission_webkit_knows_is_webkits_to_answer() {
        let got = with_webkit_permissions(
            r#"async () => {
                const one = chrome.permissions.request({ permissions: ['bookmarks'], origins: ['https://b.example/*'] });
                const at_once = asks.length;
                return [
                    at_once, await one, await said(() => chrome.permissions.contains({ permissions: ['tabs'] })),
                    await said(() => chrome.permissions.contains({ origins: ['https://b.example/*'] })), asks,
                ];
            }"#,
        );
        assert_eq!(
            got,
            json!([
                1,
                true,
                true,
                false,
                [["request", { "permissions": ["bookmarks"], "origins": ["https://b.example/*"] }]]
            ])
        );
    }

    /// WebKit tells a `cookies.onChanged` listener nothing of the cookie, where Chrome gives it:
    /// Grammarly's threw at each change, and never heard of a sign-in.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_cookies_change_says_which_cookie() {
        let got = run_shim(
            r#"
            const heard = new Set();
            let jar = [{ name: 'a', value: '1', domain: 'x.example', path: '/', storeId: '0' }];
            const webkit = {
              onChanged: { addListener: (f) => heard.add(f), removeListener: (f) => heard.delete(f), hasListener: (f) => heard.has(f) },
              getAll: () => Promise.resolve(jar.map((c) => ({ ...c }))),
            };
            // As WebKit's: its events stay in place, whatever is put there.
            Object.defineProperty(webkit, 'onChanged', { value: webkit.onChanged, writable: false, configurable: false });
            globalThis.chrome = { runtime: { id: 'x' }, cookies: webkit };
            const change = async (next) => { jar = next; for (const f of heard) f(); for (let i = 0; i < 20; i++) await null; };
            "#,
            r#"async () => {
                const got = [];
                const listener = ({ cookie, removed, cause }) => got.push([cookie.name, cookie.value, removed, cause]);
                chrome.cookies.onChanged.addListener(listener);
                for (let i = 0; i < 20; i++) await null;
                const a = jar[0];
                const b = { ...a, name: 'b', value: 'two' };
                await change([a, b]);
                await change([{ ...a, value: '3' }, b]);
                await change([b]);
                await change([b]);
                chrome.cookies.onChanged.removeListener(listener);
                return [got, heard.size, chrome.cookies.onChanged.hasListeners()];
            }"#,
        );
        assert_eq!(
            got,
            json!([
                [
                    ["b", "two", false, "explicit"],
                    ["a", "1", true, "overwrite"],
                    ["a", "3", false, "explicit"],
                    ["a", "3", true, "explicit"]
                ],
                0,
                false
            ])
        );
    }

    /// A background asleep when a cookie changes is started for it: it still hears which, from
    /// what its last run saw. No cookie's value is written down for that.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_cookies_change_that_wakes_a_background_is_told_too() {
        let got = run_shim(
            r#"
            let jar = [{ name: 'a', value: 'one', domain: 'x.example', path: '/', storeId: '0' }];
            const stored = {};
            globalThis.chrome = {
              runtime: { id: 'x' },
              cookies: { onChanged: { addListener() {}, removeListener() {} }, getAll: () => Promise.resolve(jar.map((c) => ({ ...c }))) },
              storage: { session: { get: (k) => Promise.resolve(k in stored ? { [k]: stored[k] } : {}), set: (o) => { Object.assign(stored, o); return Promise.resolve(); } } },
            };
            const settle = async () => { for (let i = 0; i < 60; i++) await null; };
            "#,
            r#"async () => {
                const got = [];
                const listener = ({ cookie, removed, cause }) => got.push([cookie.name, cookie.value, removed, cause]);
                chrome.cookies.onChanged.addListener(listener);
                await settle();
                chrome.cookies.onChanged.removeListener(listener);
                jar = [{ ...jar[0], value: 'two' }, { ...jar[0], name: 'b', value: 'three' }];
                chrome.cookies.onChanged.addListener(listener);
                await settle();
                return [got, /one|two|three/.test(JSON.stringify(stored))];
            }"#,
        );
        assert_eq!(
            got,
            json!([
                [
                    ["a", "", true, "overwrite"],
                    ["a", "two", false, "explicit"],
                    ["b", "three", false, "explicit"]
                ],
                false
            ])
        );
    }

    /// Bitwarden's popup closes itself (`window.close()`) once it has filled a login. WebKit only
    /// lets a script close a page that has been to one address, which the popup's hash routes
    /// aren't: Trek closes it. A page of the extension's in a tab closes its tab.
    #[cfg(target_os = "macos")]
    #[test]
    fn window_close_closes_a_popup_and_a_page_in_a_tab() {
        let closed_in = |setup: &str| {
            run_shim(
                &format!(
                    r#"
                    const did = [];
                    globalThis.window = globalThis;
                    globalThis.top = globalThis;
                    globalThis.document = {{ readyState: 'complete', addEventListener() {{}}, querySelectorAll: () => [] }};
                    globalThis.close = () => did.push('webkit');
                    globalThis.chrome = {{
                      runtime: {{ id: 'x', sendNativeMessage: (app, m) => {{ if (m.method.startsWith('popup')) did.push(m.method); return Promise.resolve({{ value: null }}); }} }},
                      extension: {{ getViews: () => [] }},
                      tabs: {{ getCurrent: () => Promise.resolve(undefined), remove: (id) => {{ did.push(id); return Promise.resolve(); }} }},
                    }};
                    {setup}
                    "#
                ),
                "async () => { window.close(); for (let i = 0; i < 20; i++) await null; return did; }",
            )
        };
        assert_eq!(
            closed_in(
                "chrome.extension.getViews = (o) => (o.type === 'popup' ? [globalThis] : []);"
            ),
            json!(["popup.close"])
        );
        assert_eq!(
            closed_in("chrome.tabs.getCurrent = () => Promise.resolve({ id: 7 });"),
            json!([7])
        );
        assert_eq!(closed_in(""), json!(["webkit"]));
        assert_eq!(closed_in("globalThis.top = {};"), json!(["webkit"]));
    }

    /// A socket opened from a worker stops the extension in WebKit, so a worker's `WebSocket` is
    /// the shim's: the page beside it (`trek-sockets.js`, played here) holds the connection, and
    /// WebKit's own is never made.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_workers_websocket_is_held_by_a_page() {
        let got = run_shim(
            r#"
            const asked = [];
            const told = [];
            globalThis.chrome = { runtime: { id: 'x', sendNativeMessage: (app, m) => { asked.push(m.method); return Promise.resolve({ value: null }); } } };
            globalThis.location = { href: 'chrome-extension://x/bg.js' };
            globalThis.URL = class {
              constructor(u) { const m = /^([a-z]+:)(\/\/[^#]*)/.exec(u); if (!m) throw new TypeError('no'); this.protocol = m[1]; this.rest = m[2]; }
              get href() { return this.protocol + this.rest; }
            };
            globalThis.URLSearchParams = class { get() { return null; } };
            globalThis.DOMException = class extends Error { constructor(text, name) { super(text); this.name = name; } };
            globalThis.Event = class { constructor(type, init) { this.type = type; Object.assign(this, init); } };
            globalThis.MessageEvent = globalThis.CloseEvent = Event;
            globalThis.Blob = class {};
            globalThis.EventTarget = class {
              addEventListener(type, f) { ((this.heard ??= {})[type] ??= new Set()).add(f); }
              removeEventListener(type, f) { this.heard?.[type]?.delete(f); }
              dispatchEvent(e) { for (const f of this.heard?.[e.type] ?? []) f(e); }
            };
            globalThis.WebSocket = class { constructor() { throw new Error("WebKit's own: it never comes back"); } };
            globalThis.BroadcastChannel = class {
              postMessage(m) {
                const { to, run, ...rest } = m;
                told.push(rest);
                const answer = {
                  hello: { event: 'ready' }, open: { event: 'open', protocol: 'chat', extensions: '' },
                  send: { event: 'message', data: `heard ${m.data}` }, close: { event: 'close', code: m.code, reason: m.reason, wasClean: true },
                }[m.do];
                Promise.resolve().then(() => this.onmessage({ data: { to: 'background', run, id: m.id, ...answer } }));
              }
            };
            "#,
            r#"async () => {
                const seen = [];
                await new Promise((done) => {
                    const socket = new WebSocket('https://push.example/hub#x', ['chat']);
                    seen.push([socket.readyState, socket.url, socket instanceof WebSocket, WebSocket.OPEN]);
                    try { socket.send('early'); } catch (e) { seen.push(e.name); }
                    socket.onopen = () => { seen.push(['open', socket.protocol, socket.readyState]); socket.send('hi'); };
                    socket.addEventListener('message', (e) => { seen.push(e.data); socket.close(1000, 'bye'); seen.push(socket.readyState); });
                    socket.onclose = (e) => { seen.push(['close', e.code, e.reason, e.wasClean, socket.readyState]); done(); };
                });
                try { new WebSocket('ftp://push.example/'); } catch (e) { seen.push(e.name); }
                return { seen, asked, told };
            }"#,
        );
        assert_eq!(
            got,
            json!({
                "seen": [
                    [0, "wss://push.example/hub", true, 1],
                    "InvalidStateError",
                    ["open", "chat", 1],
                    "heard hi",
                    2,
                    ["close", 1000, "bye", true, 3],
                    "SyntaxError"
                ],
                "asked": ["background.up", "sockets.open"],
                "told": [
                    { "do": "hello" },
                    { "do": "open", "id": 1, "url": "wss://push.example/hub", "protocols": ["chat"] },
                    { "do": "send", "id": 1, "data": "hi" },
                    { "do": "close", "id": 1, "code": 1000, "reason": "bye" }
                ]
            })
        );
    }
}
