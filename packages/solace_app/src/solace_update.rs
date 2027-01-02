//! Updates published on the Solace admin page. Each build is checked against a
//! signature before it is run, because it may travel over plain HTTP.

use serde::Deserialize;
use sha2::Digest;

use solace_events::EventBus;

use crate::i18n::{t, tf};
use crate::solace_api;

#[derive(Debug, Deserialize)]
struct Release {
    version: String,
    os: String,
    arch: String,
    file: String,
    sha256: String,
    signature: String,
}

pub fn spawn(events: EventBus) {
    tokio::spawn(async move {
        if let Err(err) = run(events).await {
            tracing::warn!("update failed: {err}");
        }
    });
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (text.len() % 2 == 0).then_some(())?;
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The file is the one the server's key signed, for this version and system
fn genuine(release: &Release, bytes: &[u8], public_key: &str) -> bool {
    let digest: String = sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let (Some(key), Some(signature)) = (unhex(public_key), unhex(&release.signature)) else {
        return false;
    };
    let message = format!(
        "{}|{}|{}|{digest}",
        release.version, release.os, release.arch
    );
    digest == release.sha256
        && aws_lc_rs::signature::UnparsedPublicKey::new(&aws_lc_rs::signature::ED25519, key)
            .verify(message.as_bytes(), &signature)
            .is_ok()
}

async fn run(events: EventBus) -> Result<(), String> {
    if cfg!(debug_assertions) && std::env::var_os("SOLACE_TEST_UPDATE").is_none() {
        return Ok(());
    }
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let current = env!("CARGO_PKG_VERSION");
    #[derive(Deserialize)]
    struct Reply {
        update: Option<Release>,
    }
    let path = format!("/api/updates?os={os}&arch={arch}&current={current}");
    let Some(release) = solace_api::read::<Reply>(path, None).await?.update else {
        return Ok(());
    };
    if release.os != os || release.arch != arch {
        return Err("the server offered a build for another system".into());
    }

    // A build uploaded under the wrong version number would otherwise install
    // itself again at every start
    let tried = solace_common::paths::data_dir()
        .map_err(|e| e.to_string())?
        .join("update-tried");
    if std::fs::read_to_string(&tried).is_ok_and(|v| v == release.version) {
        return Ok(());
    }

    let id = uuid::Uuid::new_v4();
    let label = tf("solace.updater.downloading", &[&release.version]);
    events.progress(id, &label, 0, 0);
    let result = async {
        let bytes = solace_api::file(&format!("/api/updates/file/{}", release.file))
            .await
            .ok_or("download failed")?;
        if !genuine(&release, &bytes, solace_common::constants::SOLACE_UPDATE_KEY) {
            return Err("the download is not signed by the Solace server".to_string());
        }
        std::fs::write(&tried, &release.version).map_err(|e| e.to_string())?;
        install(&bytes)
    }
    .await;

    match &result {
        Ok(()) => events.finish_progress(
            id,
            t("solace.updater.finished.title"),
            tf("solace.updater.finished.body", &[&release.version]),
        ),
        Err(err) => events.fail_progress(id, t("solace.updater.failed.title"), err.clone()),
    }
    result
}

/// Runs the installer, which closes the launcher and opens the new one
#[cfg(windows)]
fn install(bytes: &[u8]) -> Result<(), String> {
    let file = std::env::temp_dir().join(format!("solace-update-{}.exe", uuid::Uuid::new_v4()));
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    crate::updater::shell_execute(&file, "/P /R /NS").map_err(|e| e.to_string())?;
    crate::ipc::send(crate::ipc::IpcCommand::Quit);
    Ok(())
}

/// An AppImage replaces itself and is used from the next start
#[cfg(target_os = "linux")]
fn install(bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let current = std::env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .ok_or("only the AppImage can update itself")?;
    let next = current.with_extension("update");
    std::fs::write(&next, bytes).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&next, &current).map_err(|e| e.to_string())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn install(_bytes: &[u8]) -> Result<(), String> {
    Err("download the new version from the website".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_an_unsigned_download() {
        let release = Release {
            version: "9.0.0".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            file: "f".into(),
            sha256: "00".into(),
            signature: "00".repeat(64),
        };
        assert!(!genuine(
            &release,
            b"anything",
            solace_common::constants::SOLACE_UPDATE_KEY
        ));
    }
}
