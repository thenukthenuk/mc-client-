use freya::query::{Query, QueryCapability, UseQuery, use_query};
use solace_core::{HomeBackgrounds, LauncherError, fetch_home_backgrounds};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BackgroundsKeys {
    pub meta_url_base: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BackgroundsQuery;

impl QueryCapability for BackgroundsQuery {
    type Ok = HomeBackgrounds;
    type Err = LauncherError;
    type Keys = BackgroundsKeys;

    async fn run(&self, _keys: &Self::Keys) -> Result<Self::Ok, Self::Err> {
        let state = crate::launcher::state()?;
        fetch_home_backgrounds(&state.services.requester).await
    }
}

pub fn use_backgrounds() -> UseQuery<BackgroundsQuery> {
    use_query(Query::new(
        BackgroundsKeys {
            meta_url_base: super::use_meta_url_key(),
        },
        BackgroundsQuery,
    ))
}
