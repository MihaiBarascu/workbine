use std::collections::BTreeMap;

use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use laravel::storage;
use serde::Serialize;

use crate::config::workbine::WorkbineConfig;
use crate::models::{CommunityNotification, MediaImage, Method, Topic, User};
use crate::support::topic_discovery;

#[derive(Serialize)]
struct SharedUser<'a> {
    #[serde(flatten)]
    user: &'a User,
    avatar_url: Option<String>,
    two_factor_enabled: bool,
}

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let config = laravel::config();
        let cfg = config.section::<WorkbineConfig>();
        let user = request.user::<User>().await.ok().flatten();

        let categories = active_categories().await.unwrap_or_default();

        let (unread_notifications, can_moderate, auth_user) = if let Some(ref u) = user {
            let unread = count_unread_notifications(u.id).await.unwrap_or(0);
            let avatar_url = resolve_avatar_url(u.avatar_image_id).await;
            let shared = SharedUser {
                user: u,
                avatar_url,
                two_factor_enabled: u.has_two_factor_enabled(),
            };
            let val = serde_json::to_value(shared).ok();
            (unread, cfg.is_moderator(u.id), val)
        } else {
            (0, false, None)
        };

        let sidebar_open = request.cookie("sidebar_state").map(|v| v == "true").unwrap_or(true);

        Ok(props! {
            name => laravel::config().app.name.clone(),
            communityCategories => categories,
            unreadNotifications => unread_notifications,
            canModerate => can_moderate,
            reportsEnabled => cfg.reports_enabled,
            auth => serde_json::json!({ "user": auth_user }),
            media => serde_json::json!({
                "enabled": cfg.media_enabled,
                "maxUploadMb": cfg.media_max_upload_kb / 1024,
            }),
            sidebarOpen => sidebar_open,
            status => request.session().ok().and_then(|s| s.get::<String>("status")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("errors/show")
    }
}

async fn active_categories() -> laravel::Result<BTreeMap<&'static str, &'static str>> {
    let used: Vec<Option<String>> = Topic::query()
        .filter(Topic::hidden_at.is_null() & Topic::category.is_not_null())
        .pluck(Topic::category)
        .await?;

    let all = topic_discovery::categories();
    let mut active = BTreeMap::new();
    for cat in used.into_iter().flatten() {
        if let Some((&k, &v)) = all.get_key_value(cat.as_str()) {
            active.insert(k, v);
        }
    }
    Ok(active)
}

async fn count_unread_notifications(user_id: i64) -> laravel::Result<u64> {
    let visible_method_ids: Vec<i64> = Method::query()
        .filter(Method::hidden_at.is_null())
        .pluck(Method::id)
        .await?;
    if visible_method_ids.is_empty() {
        return Ok(0);
    }

    CommunityNotification::query()
        .filter(
            CommunityNotification::user_id.eq(user_id)
                & CommunityNotification::read_at.is_null()
                & CommunityNotification::method_id.is_in(visible_method_ids),
        )
        .count()
        .await
}

async fn resolve_avatar_url(avatar_image_id: Option<i64>) -> Option<String> {
    let id = avatar_image_id?;
    let img = MediaImage::find(id).await.ok().flatten()?;
    storage::disk(&img.disk).ok()?.url(&img.path).await.ok()
}
