//! Who may connect is the host's own word, not the devices file's, and the server's keys can be
//! kept somewhere no file gives them away.

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;
use trek_remote::pairing::hash_token;
use trek_remote::*;

/// The host's own list, as Trek seals it.
#[derive(Clone, Default)]
struct List(Arc<Mutex<Vec<(String, String)>>>);

impl List {
    fn vouch(&self) -> Vouch {
        let (knows, keeps) = (self.clone(), self.clone());
        Vouch::new(
            move |id, token| (knows.0.lock().unwrap().iter()).any(|(i, t)| i == id && t == token),
            move |now| *keeps.0.lock().unwrap() = now,
        )
    }
    fn ids(&self) -> Vec<String> {
        (self.0.lock().unwrap().iter())
            .map(|(id, _)| id.clone())
            .collect()
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trek-vouched-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What a program that can write the file puts in it: a phone of its own, with a token it knows.
fn plant(path: &Path, id: &str, token: &str) {
    let mut file: Value = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({"devices": []}));
    let devices = file["devices"].as_array_mut().unwrap();
    devices.retain(|d| d["device_id"] != id);
    devices.push(json!({
        "device_id": id, "name": "A phone", "token_sha256": hash_token(token), "paired_at": 1,
    }));
    std::fs::write(path, file.to_string()).unwrap();
}

#[test]
fn a_planted_phone_is_held_and_the_owners_stay() {
    let path = folder("planted").join("devices.json");
    let list = List::default();
    let mut reg = DeviceRegistry::load_vouched(&path, list.vouch()).unwrap();
    let mine = reg.register("mine", "iPhone", 1).unwrap();
    assert_eq!(list.ids(), ["mine"]);

    plant(&path, "theirs", "a token");
    let mut reg = DeviceRegistry::load_vouched(&path, list.vouch()).unwrap();
    assert!(reg.verify("mine", &mine));
    assert!(!reg.verify("theirs", "a token"));
    assert!(reg.is_held("theirs", "a token"));
    assert!(
        !reg.is_held("theirs", "a guess"),
        "told apart from a wrong token"
    );
    assert_eq!(list.ids(), ["mine"], "nor is it taken for known");
    // Anything else saved leaves it in the file, held.
    reg.touch("mine", 2);
    assert_eq!(DeviceRegistry::load(&path).unwrap().list().len(), 2);

    // The owner's word lets it in, for good.
    assert!(reg.admit("theirs"));
    assert!(reg.verify("theirs", "a token"));
    let reg = DeviceRegistry::load_vouched(&path, list.vouch()).unwrap();
    assert!(reg.verify("theirs", "a token") && reg.held().is_empty());
}

#[test]
fn the_owners_phone_with_another_token_is_held() {
    let path = folder("token").join("devices.json");
    let list = List::default();
    DeviceRegistry::load_vouched(&path, list.vouch())
        .unwrap()
        .register("mine", "iPhone", 1)
        .unwrap();
    plant(&path, "mine", "a token");
    let mut reg = DeviceRegistry::load_vouched(&path, list.vouch()).unwrap();
    assert!(!reg.verify("mine", "a token"));
    assert_eq!(reg.held().len(), 1);
    // Pairing it again is the owner's word too.
    let token = reg.register("mine", "iPhone", 2).unwrap();
    assert!(reg.verify("mine", &token) && reg.held().is_empty());
}

#[test]
fn an_unpaired_phone_doesnt_come_back_with_an_old_file() {
    let path = folder("old").join("devices.json");
    let list = List::default();
    let mut reg = DeviceRegistry::load_vouched(&path, list.vouch()).unwrap();
    let token = reg.register("sold", "iPhone", 1).unwrap();
    let old = std::fs::read(&path).unwrap();
    assert!(reg.revoke("sold"));
    std::fs::write(&path, &old).unwrap();
    let mut reg = DeviceRegistry::load_vouched(&path, list.vouch()).unwrap();
    assert!(!reg.verify("sold", &token));
    // Unpairing a held one takes it out of the file.
    assert!(reg.revoke("sold"));
    assert!(DeviceRegistry::load(&path).unwrap().list().is_empty());

    // Trek was cut off between the file and its list: gone from the file is gone.
    reg.register("sold", "iPhone", 2).unwrap();
    let old = std::fs::read(&path).unwrap();
    std::fs::write(&path, r#"{"devices": []}"#).unwrap();
    drop(DeviceRegistry::load_vouched(&path, list.vouch()).unwrap());
    assert!(list.ids().is_empty());
    std::fs::write(&path, &old).unwrap();
    let reg = DeviceRegistry::load_vouched(&path, list.vouch()).unwrap();
    assert!(reg.list().is_empty());
}

async fn says(handle: &RemoteHandle, id: &str, token: &str) -> Value {
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{}", handle.local_addr()))
        .await
        .unwrap();
    let hello = json!({"type": "hello", "id": "h", "protocol": 1, "device_id": id, "token": token});
    ws.send(Message::text(hello.to_string())).await.unwrap();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(5), ws.next());
        if let Message::Text(t) = next.await.unwrap().unwrap().unwrap() {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

#[tokio::test]
async fn a_held_phone_is_told_to_wait_for_the_owner() {
    let path = folder("server").join("devices.json");
    plant(&path, "theirs", "a token");
    let list = List::default();
    let mut config = ServerConfig::new(HostInfo {
        id: "h".into(),
        name: "Mac".into(),
        version: "0".into(),
    });
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.devices_path = Some(path);
    config.vouch = Some(list.vouch());
    let (host, requests) = ChannelHost::new();
    tokio::spawn(async move {
        while let Ok(req) = requests.recv().await {
            if let HostRequest::Snapshot { reply } = req {
                let _ = reply.send(Ok(Snapshot::default()));
            }
        }
    });
    let handle = RemoteServer::start(config, Arc::new(host)).await.unwrap();
    assert!(handle.devices().is_empty());
    assert_eq!(handle.held_devices().len(), 1);

    let no = says(&handle, "theirs", "a token").await;
    assert_eq!(no["code"], "host_error", "{no}");
    let words = no["message"].as_str().unwrap();
    assert!(words.contains("Review"), "{words}");
    // A wrong token learns nothing of it.
    assert_eq!(says(&handle, "theirs", "x").await["code"], "unauthorized");

    // The host finds it knows the phone after all (its list was locked).
    list.0
        .lock()
        .unwrap()
        .push(("theirs".into(), hash_token("a token")));
    handle.vouch_again();
    assert_eq!(says(&handle, "theirs", "a token").await["type"], "welcome");
    assert!(handle.held_devices().is_empty());
}

// ---------- the keys ----------

#[derive(Debug, Default)]
struct Safe {
    kept: Mutex<BTreeMap<String, String>>,
    locked: Mutex<bool>,
}

impl KeySafe for Safe {
    fn read(&self, name: &str) -> std::io::Result<Option<String>> {
        if *self.locked.lock().unwrap() {
            return Err(std::io::Error::other("locked"));
        }
        Ok(self.kept.lock().unwrap().get(name).cloned())
    }
    fn write(&self, name: &str, value: &str) -> std::io::Result<()> {
        self.kept.lock().unwrap().insert(name.into(), value.into());
        Ok(())
    }
}

#[test]
fn the_servers_key_moves_out_of_its_file_and_the_phones_still_know_it() {
    let dir = folder("key");
    let safe = Safe::default();
    let before = TlsIdentity::load_or_create(&dir, "Mac").unwrap();
    let moved = TlsIdentity::load_or_create_in(&dir, "Mac", &safe).unwrap();
    assert_eq!(
        moved.fingerprint, before.fingerprint,
        "paired phones pin it"
    );
    assert!(!dir.join("identity.key").exists());

    // One put there since isn't used, nor left for anyone.
    let other = folder("key-other");
    TlsIdentity::load_or_create(&other, "Mac").unwrap();
    for f in ["identity.key", "identity.der"] {
        std::fs::copy(other.join(f), dir.join(f)).unwrap();
    }
    let again = TlsIdentity::load_or_create_in(&dir, "Mac", &safe).unwrap();
    assert_eq!(again.fingerprint, before.fingerprint);
    assert!(!dir.join("identity.key").exists());

    // Locked: no server, rather than one no phone knows.
    *safe.locked.lock().unwrap() = true;
    assert!(TlsIdentity::load_or_create_in(&dir, "Mac", &safe).is_err());
    *safe.locked.lock().unwrap() = false;
    let again = TlsIdentity::load_or_create_in(&dir, "Mac", &safe).unwrap();
    assert_eq!(again.fingerprint, before.fingerprint);
}

#[test]
fn the_web_remotes_certificates_move_too() {
    let path = folder("web").join("web-certs.json");
    let now = 1_800_000_000_000;
    let before = web::WebCerts::load_or_create(path.clone(), now).unwrap();
    let safe = Arc::new(Safe::default());
    let moved = web::WebCerts::load_or_create_in(path.clone(), safe.clone(), now).unwrap();
    assert_eq!(moved.hashes(), before.hashes());
    assert!(!path.exists());
    let again = web::WebCerts::load_or_create_in(path.clone(), safe.clone(), now).unwrap();
    assert_eq!(again.hashes(), before.hashes());
    *safe.locked.lock().unwrap() = true;
    assert!(web::WebCerts::load_or_create_in(path, safe, now).is_err());
}
