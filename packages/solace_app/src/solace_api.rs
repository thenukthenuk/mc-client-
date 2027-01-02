//! Calls to the Solace server: cosmetics, purchases, friends and chat, plus the
//! small file that remembers what this PC is wearing

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::launcher;

/// The same server that already answers CurseForge requests, including a custom
/// one set in settings
pub fn base() -> String {
    // Overridable so a server can be tested before it is live
    std::env::var("SOLACE_API_URL").unwrap_or_else(|_| {
        launcher::state().map_or_else(
            |_| solace_common::constants::META_URL_BASE.to_string(),
            |state| {
                let config = state.services.requester.config();
                config.meta_url_base.trim_end_matches('/').to_string()
            },
        )
    })
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub category: String,
    pub name: String,
    pub price: Option<String>,
    pub free: bool,
    pub model: Option<String>,
    pub texture: Option<String>,
    pub animation: Option<String>,
    pub frames: Option<String>,
    pub frame_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Catalog {
    pub store_url: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub tier: Option<String>,
    pub owned: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Friend {
    pub username: String,
    pub online: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Social {
    pub friends: Vec<Friend>,
    pub incoming: Vec<String>,
    pub outgoing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Message {
    pub from: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Locker {
    /// A default skin name or a file in the skins folder
    pub skin: Option<String>,
    /// Category to item id
    pub equipped: BTreeMap<String, String>,
}

fn folder() -> Option<std::path::PathBuf> {
    solace_common::paths::data_dir().ok().map(ToOwned::to_owned)
}

impl Locker {
    /// Each account has its own, so nothing carries over on a switch
    pub fn load(account: &str) -> Self {
        folder()
            .and_then(|dir| std::fs::read(dir.join(format!("locker-{account}.json"))).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, account: &str) {
        let Some(dir) = folder() else { return };
        let Ok(bytes) = serde_json::to_vec_pretty(self) else {
            return;
        };
        if let Err(err) = std::fs::write(dir.join(format!("locker-{account}.json")), bytes) {
            tracing::warn!("could not save the wardrobe: {err}");
        }
    }
}

/// Lower case username to the server's sign-in token. Kept apart from the
/// wardrobe so that saving an outfit can never drop a sign-in.
fn tokens() -> BTreeMap<String, String> {
    folder()
        .and_then(|dir| std::fs::read(dir.join("social.json")).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn keep_token(key: String, token: &str) -> Result<(), String> {
    let mut all = tokens();
    all.insert(key, token.to_string());
    let dir = folder().ok_or("No data folder")?;
    let bytes = serde_json::to_vec(&all).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("social.json"), bytes).map_err(|e| e.to_string())
}

pub fn skins_dir() -> Option<std::path::PathBuf> {
    folder().map(|dir| dir.join("skins"))
}

async fn send(
    path: String,
    token: Option<String>,
    body: Option<Value>,
) -> Result<Bytes, String> {
    launcher::off_ui(async move {
        let state = launcher::state().map_err(|e| e.to_string())?;
        let client = state.services.requester.http();
        let url = format!("{}{path}", base());
        let mut request = match &body {
            Some(body) => client.post(url).json(body),
            None => client.get(url),
        };
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let response = request
            .timeout(std::time::Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| "Could not reach the Solace server".to_string())?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        if status.is_success() {
            return Ok(bytes);
        }
        let code = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_string));
        Err(code.unwrap_or_else(|| status.to_string()))
    })
    .await
}

pub async fn read<T: serde::de::DeserializeOwned>(
    path: String,
    token: Option<String>,
) -> Result<T, String> {
    let bytes = send(path, token, None).await?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn cache_dir() -> Option<std::path::PathBuf> {
    folder().map(|dir| dir.join("cosmetics"))
}

/// The live list, also kept on disk. Quick: files are fetched separately.
pub async fn catalog() -> Result<Catalog, String> {
    let found: Catalog = read("/api/cosmetics".into(), None).await?;
    if let Some(dir) = cache_dir()
        && let Ok(bytes) = serde_json::to_vec(&found)
        && std::fs::create_dir_all(&dir).is_ok()
    {
        let _ = std::fs::write(dir.join("catalog.json"), bytes);
    }
    Ok(found)
}

/// The list from the last visit, for showing something at once and offline
pub fn saved_catalog() -> Option<Catalog> {
    let bytes = std::fs::read(cache_dir()?.join("catalog.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// A catalogue file, downloaded once. Its address changes when the file does.
pub async fn cached_file(path: &str) -> Option<Bytes> {
    static MEMORY: LazyLock<Mutex<HashMap<String, Bytes>>> = LazyLock::new(Default::default);
    let remembered = MEMORY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .cloned();
    if remembered.is_some() {
        return remembered;
    }
    let name: String = path
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' })
        .collect();
    let on_disk = cache_dir().map(|dir| dir.join(name));
    let bytes = match on_disk.as_ref().and_then(|p| std::fs::read(p).ok()) {
        Some(bytes) => Bytes::from(bytes),
        None => {
            let bytes = file(path).await?;
            if let Some(target) = &on_disk
                && let Some(dir) = target.parent()
                && std::fs::create_dir_all(dir).is_ok()
            {
                let _ = std::fs::write(target, &bytes);
            }
            bytes
        }
    };
    MEMORY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path.to_string(), bytes.clone());
    Some(bytes)
}

/// Downloads anything new in the background when the launcher starts
pub async fn preload() {
    let Ok(found) = catalog().await else { return };
    for item in found.items {
        for path in [item.model, item.texture, item.animation, item.frames]
            .into_iter()
            .flatten()
        {
            cached_file(&path).await;
        }
    }
}

/// Usernames are letters, digits and `_`, so they need no escaping
pub async fn profile(username: &str) -> Result<Profile, String> {
    read(format!("/api/players/{username}"), None).await
}

pub async fn file(path: &str) -> Option<Bytes> {
    send(path.to_string(), None, None).await.ok()
}

fn saved_token(username: &str) -> Option<String> {
    tokens().remove(&username.to_lowercase())
}

/// The saved sign-in. A Microsoft account is confirmed by Mojang; an offline
/// one signs in with its password.
pub async fn sign_in(account: &solace_auth::MinecraftAccount) -> Result<String, String> {
    if let Some(token) = saved_token(&account.username) {
        return Ok(token);
    }
    if account.is_offline() {
        return Err("not_signed_in".into());
    }
    let id = account.id;
    let server_id = uuid::Uuid::new_v4().simple().to_string();
    let joined = server_id.clone();
    launcher::off_ui(async move {
        let state = launcher::state().map_err(|e| e.to_string())?;
        let fresh = state
            .auth
            .account_for_launch(id)
            .await
            .map_err(|e| e.to_string())?;
        let response = state
            .services
            .requester
            .http()
            .post("https://sessionserver.mojang.com/session/minecraft/join")
            .json(&json!({
                "accessToken": fresh.access_token,
                "selectedProfile": id.simple().to_string(),
                "serverId": joined,
            }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        response
            .status()
            .is_success()
            .then_some(())
            .ok_or_else(|| "Mojang did not confirm this account".to_string())
    })
    .await?;
    enter(
        "microsoft",
        json!({ "username": account.username, "serverId": server_id }),
        &account.username,
    )
    .await
}

/// `login` or `microsoft`, keeping the sign-in it returns
pub async fn enter(how: &str, body: Value, username: &str) -> Result<String, String> {
    let bytes = send(format!("/api/account/{how}"), None, Some(body)).await?;
    let token = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|v| v["token"].as_str().map(str::to_string))
        .ok_or("The server sent no sign-in token")?;
    keep_token(username.to_lowercase(), &token)?;
    Ok(token)
}

pub async fn is_registered(username: &str) -> Result<bool, String> {
    read::<Value>(format!("/api/account/check?username={username}"), None)
        .await
        .map(|v| v["registered"].as_bool().unwrap_or(false))
}

/// Server error codes in words
pub fn explain(code: &str) -> String {
    match code {
        "player_not_found" => "No Solace player has that username yet.",
        "already_friends" => "You are already friends.",
        "that_is_you" => "That is you.",
        "bad_username" => "Usernames are 3-16 letters, numbers or _.",
        "username_taken" => "That username is already registered.",
        "wrong_password" => "Wrong password.",
        "too_many_attempts" => "Too many tries. Wait 15 minutes.",
        "not_found" => "The server needs updating.",
        "firebase_not_configured" | "database_unavailable" => {
            "The Solace server cannot do this right now."
        }
        other => other,
    }
    .to_string()
}

pub async fn social(token: String) -> Result<Social, String> {
    read("/api/social/state".into(), Some(token)).await
}

pub async fn messages(token: String, with: &str) -> Result<Vec<Message>, String> {
    #[derive(Deserialize)]
    struct Chat {
        messages: Vec<Message>,
    }
    read::<Chat>(format!("/api/social/messages?with={with}"), Some(token))
        .await
        .map(|chat| chat.messages)
}

/// `request`, `accept`, `remove` or `messages`
pub async fn act(token: String, action: &str, body: Value) -> Result<(), String> {
    send(format!("/api/social/{action}"), Some(token), Some(body))
        .await
        .map(|_| ())
}

/// Makes the chosen skin count in game. A Microsoft account gets it from Mojang,
/// so everyone sees it. An offline name is published to the Solace server, where
/// the skin mod of other Solace players picks it up.
pub async fn apply_skin(
    account: solace_auth::MinecraftAccount,
    png: Bytes,
    slim: bool,
) -> Result<&'static str, String> {
    if account.is_offline() {
        let token = sign_in(&account).await?;
        use base64::Engine as _;
        let body = json!({
            "png": base64::engine::general_purpose::STANDARD.encode(&png),
            "slim": slim,
        });
        act(token, "skin", body).await?;
        return Ok("Skin saved. Solace players will see it in modded versions.");
    }
    launcher::off_ui(async move {
        let state = launcher::state().map_err(|e| e.to_string())?;
        let fresh = state
            .auth
            .account_for_launch(account.id)
            .await
            .map_err(|e| e.to_string())?;
        let variant = if slim {
            solace_mc::SkinVariant::Slim
        } else {
            solace_mc::SkinVariant::Classic
        };
        solace_mc::upload_skin(
            &state.services.requester,
            &fresh.access_token,
            png.to_vec(),
            variant,
        )
        .await
        .map_err(|e| e.to_string())?;
        Ok("Skin changed on your Minecraft account.")
    })
    .await
}
