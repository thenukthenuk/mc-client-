//! Adds the well-known Fabric performance mods to Solace Client instances.
//!
//! Done once per instance: a mod the player removes afterwards stays removed.

use solace_content::packages::store::PackageStore;

use crate::LauncherResult;
use crate::state::LauncherState;
use solace_cluster::{Cluster, ClusterKind};
use solace_common::domain::{GameLoader, ProviderId};

/// Modrinth project slugs
const MODS: [&str; 3] = ["sodium", "lithium", "ferrite-core"];

pub async fn apply_fps_boost(state: &LauncherState, cluster_id: i64) -> LauncherResult<()> {
    let Some(cluster) = state
        .clusters
        .list()
        .await?
        .into_iter()
        .find(|c| c.id == cluster_id)
    else {
        return Ok(());
    };
    if cluster.kind != ClusterKind::SolaceClient || cluster.mc_loader != GameLoader::Fabric {
        return Ok(());
    }
    let marker = cluster.dir()?.join(".solace").join("fps-boost");
    if marker.exists() {
        return Ok(());
    }

    let mut complete = true;
    for slug in MODS {
        let installed = install(state, &cluster, slug).await;
        if let Err(err) = installed {
            tracing::warn!(cluster_id, slug, "performance mod not added: {err}");
            complete = false;
        }
    }

    // Offline or a failed download is tried again on the next launch
    if complete {
        if let Some(parent) = marker.parent() {
            polyio::create_dir_all(parent).await?;
        }
        tokio::fs::write(&marker, b"1").await?;
    }
    Ok(())
}

/// Adds the newest build of a Modrinth project for this instance, if it has one
async fn install(state: &LauncherState, cluster: &Cluster, slug: &str) -> Result<(), String> {
    let ctx = state.services.content();
    let provider = ctx
        .providers
        .get(ProviderId::Modrinth)
        .map_err(|e| e.to_string())?;
    let project = provider
        .get_project(slug, &ctx)
        .await
        .map_err(|e| e.to_string())?;
    let page = provider
        .list_versions(
            &project.id,
            Some(&cluster.mc_version),
            Some(cluster.mc_loader),
            0,
            1,
            &ctx,
        )
        .await
        .map_err(|e| e.to_string())?;
    // No build for this Minecraft version is not a failure
    let Some(newest) = page.items.first() else {
        return Ok(());
    };
    let version = provider
        .get_version(&project.id, &newest.version_id, &ctx)
        .await
        .map_err(|e| e.to_string())?;
    PackageStore::install_to_cluster(
        ProviderId::Modrinth,
        &project,
        &version,
        cluster.id,
        false,
        false,
        None,
        &ctx,
    )
    .await
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Lets modded instances show the skins of offline Solace players. Vanilla
/// cannot load mods, so it is left alone.
pub async fn apply_skin_mod(state: &LauncherState, cluster_id: i64) -> LauncherResult<()> {
    let Some(cluster) = state
        .clusters
        .list()
        .await?
        .into_iter()
        .find(|c| c.id == cluster_id)
    else {
        return Ok(());
    };
    if cluster.mc_loader == GameLoader::Vanilla {
        return Ok(());
    }

    // The mod reads this folder at start and puts our server first in its list
    let extra = cluster.game_dir()?.join("CustomSkinLoader").join("ExtraList");
    polyio::create_dir_all(&extra).await?;
    let source = serde_json::json!({
        "name": "Solace",
        "type": "CustomSkinAPI",
        "root": format!(
            "{}/csl/",
            state.services.requester.config().meta_url_base.trim_end_matches('/')
        ),
    });
    tokio::fs::write(extra.join("Solace.json"), source.to_string()).await?;

    // Once per instance, so a player who removes the mod is not overruled
    let marker = cluster.dir()?.join(".solace").join("skin-mod");
    if marker.exists() {
        return Ok(());
    }
    match install(state, &cluster, "customskinloader").await {
        Ok(()) => {
            if let Some(parent) = marker.parent() {
                polyio::create_dir_all(parent).await?;
            }
            tokio::fs::write(&marker, b"1").await?;
        }
        Err(err) => tracing::warn!(cluster_id, "skin mod not added: {err}"),
    }
    Ok(())
}
