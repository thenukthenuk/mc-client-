//! Lists the Minecraft versions that are really installed in the official
//! launcher folder, and clears out tiles that were never installed.
//!
//! Only reads from `.minecraft`; nothing there is written, moved or deleted.

use std::path::Path;

use solace_db::dao::cluster as cluster_dao;

use crate::LauncherResult;
use crate::state::LauncherState;
use solace_cluster::{Cluster, ClusterKind, ClusterStage, CreateClusterOptions};
use solace_common::domain::GameLoader;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledVersion {
    pub mc_version: String,
    pub loader: GameLoader,
    pub loader_version: Option<String>,
}

/// A release (`1.21.4`, `26.2`), pre-release, snapshot (`24w03b`) or old
/// alpha/beta id
fn is_game_version(text: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(old) = text.strip_prefix('b').or_else(|| text.strip_prefix('a')) {
        return old.starts_with("1.");
    }
    let b = text.as_bytes();
    if b.len() == 6 && b[2] == b'w' {
        return digits(&text[..2]) && digits(&text[3..5]) && b[5].is_ascii_lowercase();
    }
    let release = text
        .split_once("-pre")
        .or_else(|| text.split_once("-rc"))
        .map_or(text, |(release, _)| release);
    let parts: Vec<&str> = release.split('.').collect();
    (2..=3).contains(&parts.len())
        && parts.iter().all(|p| digits(p))
        // 1.x, or the year based numbering from 2026
        && (parts[0] == "1" || parts[0].parse::<u32>().is_ok_and(|n| (26..100).contains(&n)))
}

/// The game version written somewhere in a folder name such as
/// `Fabric 1.21.11` or `1.20.1-forge-47.3.0`
fn version_in(text: &str) -> Option<&str> {
    if is_game_version(text) {
        return Some(text);
    }
    text.split([' ', '-', '_', '(', ')', '[', ']', '+'])
        .filter(|part| is_game_version(part))
        // Loader builds come first in ids like `fabric-loader-0.16.9-1.21.4`
        .last()
}

/// The version of the first library whose `group:artifact` matches
fn library<'a>(profile: &'a serde_json::Value, name: &str) -> Option<&'a str> {
    profile
        .get("libraries")?
        .as_array()?
        .iter()
        .filter_map(|lib| lib.get("name")?.as_str())
        .find_map(|full| full.strip_prefix(name)?.strip_prefix(':')?.split(':').next())
}

fn argument_after<'a>(profile: &'a serde_json::Value, flag: &str) -> Option<&'a str> {
    let args = profile.get("arguments")?.get("game")?.as_array()?;
    let at = args.iter().position(|a| a.as_str() == Some(flag))?;
    args.get(at + 1)?.as_str()
}

/// Reads one `versions/<folder>/<folder>.json`. Folder names are free text in
/// many launchers, so the libraries are trusted over the name. Software the
/// launcher cannot run (OptiFine, LiteLoader) gives `None`.
fn parse_profile(folder: &str, profile: &serde_json::Value) -> Option<InstalledVersion> {
    let text = |key: &str| profile.get(key).and_then(serde_json::Value::as_str);
    let id = text("id").unwrap_or(folder);
    let lower = format!("{id} {folder}").to_ascii_lowercase();

    let forge = library(profile, "net.minecraftforge:fmlloader")
        .or_else(|| library(profile, "net.minecraftforge:forge"))
        .or_else(|| library(profile, "net.minecraftforge:minecraftforge"));

    let (loader, loader_version) = if let Some(v) = library(profile, "net.fabricmc:fabric-loader") {
        (GameLoader::Fabric, Some(v.to_string()))
    } else if let Some(v) = library(profile, "org.quiltmc:quilt-loader") {
        (GameLoader::Quilt, Some(v.to_string()))
    } else if let Some(v) = argument_after(profile, "--fml.neoForgeVersion")
        .or_else(|| id.strip_prefix("neoforge-"))
    {
        (GameLoader::NeoForge, Some(v.to_string()))
    } else if let Some(v) = forge {
        // `1.20.1-47.3.0` or `11.15.1.2318-1.8.9`: the longer number is Forge
        let build = v.split('-').find(|part| !is_game_version(part));
        let build = build.or_else(|| argument_after(profile, "--fml.forgeVersion"));
        (GameLoader::Forge, build.map(str::to_string))
    } else if lower.contains("neoforge") {
        (GameLoader::NeoForge, None)
    } else if lower.contains("fabric") {
        (GameLoader::Fabric, None)
    } else if lower.contains("quilt") {
        (GameLoader::Quilt, None)
    } else if lower.contains("forge") {
        (GameLoader::Forge, None)
    } else if lower.contains("optifine") || lower.contains("liteloader") {
        return None;
    } else {
        (GameLoader::Vanilla, None)
    };

    let mc_version = text("inheritsFrom")
        .and_then(version_in)
        .or_else(|| library(profile, "net.fabricmc:intermediary"))
        .or_else(|| library(profile, "org.quiltmc:hashed"))
        .or_else(|| argument_after(profile, "--fml.mcVersion"))
        .or_else(|| forge.and_then(|v| v.split('-').find(|p| is_game_version(p))))
        .or_else(|| text("clientVersion").and_then(version_in))
        .or_else(|| text("jar").and_then(version_in))
        .or_else(|| version_in(id))
        .or_else(|| version_in(folder))
        .filter(|v| is_game_version(v))?;

    Some(InstalledVersion {
        mc_version: mc_version.to_string(),
        loader,
        loader_version,
    })
}

/// Every version under `<root>/versions` that has usable metadata. A vanilla
/// version also needs its client jar, otherwise it was never downloaded.
pub async fn scan_installed(root: &Path) -> Vec<InstalledVersion> {
    let versions = root.join("versions");
    let Ok(mut entries) = polyio::read_dir(&versions).await else {
        return Vec::new();
    };

    let mut found: Vec<InstalledVersion> = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let folder = entry.file_name().to_string_lossy().into_owned();
        let json = entry.path().join(format!("{folder}.json"));
        let Ok(bytes) = tokio::fs::read(&json).await else {
            continue;
        };
        let Ok(profile) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(version) = parse_profile(&folder, &profile) else {
            continue;
        };
        if version.loader == GameLoader::Vanilla
            && !entry.path().join(format!("{folder}.jar")).is_file()
        {
            continue;
        }
        if !found
            .iter()
            .any(|v| v.mc_version == version.mc_version && v.loader == version.loader)
        {
            found.push(version);
        }
    }
    found
}

/// The loader build id as the metadata service spells it, so a pin never
/// points at something that cannot be resolved at launch
async fn known_loader_version(
    state: &LauncherState,
    version: &InstalledVersion,
) -> Option<String> {
    let wanted = version.loader_version.as_deref()?;
    let mut metadata = state.metadata.lock().await;
    let ids = solace_mc::get_loader_versions(
        &mut metadata,
        &state.services.mc(),
        &version.mc_version,
        version.loader,
    )
    .await
    .ok()?;
    let suffix = format!("-{wanted}");
    ids.into_iter()
        .find(|id| id == wanted || id.ends_with(&suffix))
}

fn never_used(cluster: &Cluster) -> bool {
    // Added by an earlier build that read a folder name as the game version
    let misread = !is_game_version(&cluster.mc_version);
    !cluster.user_created
        && (cluster.kind == ClusterKind::SolaceClient || misread)
        && cluster.stage == ClusterStage::NotReady
        && cluster.last_played.is_none()
        && cluster.overall_played.is_zero()
        && cluster.linked_modpack_hash.is_none()
        && cluster.cover_path.is_none()
        && !cluster.has_own_name()
}

/// True when the folder holds no file outside the launcher's own `.solace`
fn holds_no_user_files(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return !dir.exists();
    };
    entries.flatten().all(|entry| {
        if entry.file_name() == ".solace" {
            return true;
        }
        entry.file_type().is_ok_and(|kind| kind.is_dir()) && holds_no_user_files(&entry.path())
    })
}

/// Removes catalog tiles nobody ever installed. Unlike a user delete this
/// records no dismissal, so the version shows up again once it is installed.
async fn remove_never_installed(state: &LauncherState) -> LauncherResult<()> {
    let _guard = state.clusters.provisioning_guard().await;
    for cluster in state.clusters.list().await? {
        if !never_used(&cluster) {
            continue;
        }
        let dir = cluster.dir()?;
        if !holds_no_user_files(&dir) {
            continue;
        }
        cluster_dao::delete_by_id(&state.services.db, cluster.id).await?;
        solace_cluster::remove_mods_link(&cluster.folder_name).await;
        if dir.exists() {
            polyio::remove_dir_all(&dir).await?;
        }
        tracing::info!(cluster_id = cluster.id, "removed a version that was never installed");
    }
    Ok(())
}

#[tracing::instrument(skip(state))]
pub async fn sync_installed_versions(state: &LauncherState) -> LauncherResult<()> {
    remove_never_installed(state).await?;

    let Some(root) = crate::migration::vanilla::old_root() else {
        return Ok(());
    };

    for version in scan_installed(&root).await {
        let exists = state.clusters.list().await?.iter().any(|cluster| {
            cluster.mc_version == version.mc_version && cluster.mc_loader == version.loader
        });
        // A tile the player deleted stays deleted
        if exists
            || cluster_dao::is_provision_dismissed(
                &state.services.db,
                &version.mc_version,
                version.loader as i64,
            )
            .await?
        {
            continue;
        }

        let name = match version.loader {
            GameLoader::Vanilla => format!("Minecraft {}", version.mc_version),
            loader => format!("{loader} {}", version.mc_version),
        };
        let mut options =
            CreateClusterOptions::new(name, version.mc_version.clone(), version.loader);
        options.kind = if version.loader == GameLoader::Vanilla {
            ClusterKind::Vanilla
        } else {
            ClusterKind::Modded
        };
        options.mc_loader_version = known_loader_version(state, &version).await;
        let global = state.settings.read().global_game_settings.clone();
        if let Err(err) = state.clusters.create_detected(&global, options).await {
            tracing::warn!(mc_version = %version.mc_version, "could not add installed version: {err:#}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(id: &str, extra: &str) -> Option<(String, GameLoader)> {
        let profile = serde_json::from_str(&format!(r#"{{"id":"{id}"{extra}}}"#)).unwrap();
        parse_profile(id, &profile).map(|v| (v.mc_version, v.loader))
    }

    #[test]
    fn reads_free_form_names_and_each_loader() {
        let is = |mc: &str, loader| Some((mc.to_string(), loader));
        assert_eq!(parsed("1.21.4", ""), is("1.21.4", GameLoader::Vanilla));
        assert_eq!(parsed("Fabric 1.21.11", ""), is("1.21.11", GameLoader::Fabric));
        assert_eq!(parsed("Fabric 26.1.2", ""), is("26.1.2", GameLoader::Fabric));
        assert_eq!(parsed("fabric-loader-0.16.9-1.21.4", ""), is("1.21.4", GameLoader::Fabric));
        assert_eq!(parsed("1.20.1-forge-47.3.0", r#","inheritsFrom":"1.20.1""#), is("1.20.1", GameLoader::Forge));
        assert_eq!(parsed("neoforge-21.4.50", r#","inheritsFrom":"1.21.4""#), is("1.21.4", GameLoader::NeoForge));
        assert_eq!(
            parsed("My pack", r#","libraries":[{"name":"net.fabricmc:intermediary:1.19.2"},{"name":"net.fabricmc:fabric-loader:0.15.0"}]"#),
            is("1.19.2", GameLoader::Fabric)
        );
        assert_eq!(parsed("1.20.1-OptiFine_HD_U_I6", r#","inheritsFrom":"1.20.1""#), None);
        assert_eq!(parsed("Something", ""), None);
    }

    #[tokio::test]
    async fn only_versions_present_on_disk_are_listed() {
        let dir = polyio::tempdir().await.expect("dir");
        let root = dir.dir_path();
        for (id, json, jar) in [
            ("1.21.4", r#"{"id":"1.21.4"}"#, true),
            ("1.20.1", r#"{"id":"1.20.1"}"#, false),
            (
                "fabric-loader-0.16.9-1.21.4",
                r#"{"id":"fabric-loader-0.16.9-1.21.4","inheritsFrom":"1.21.4"}"#,
                false,
            ),
            ("broken", "not json", true),
        ] {
            let folder = root.join("versions").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("{id}.json")), json).unwrap();
            if jar {
                std::fs::write(folder.join(format!("{id}.jar")), b"x").unwrap();
            }
        }

        let mut found: Vec<_> = scan_installed(root)
            .await
            .into_iter()
            .map(|v| (v.mc_version, v.loader.to_string()))
            .collect();
        found.sort();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|(mc, _)| mc == "1.21.4"));
    }
}
