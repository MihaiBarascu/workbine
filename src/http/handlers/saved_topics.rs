use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;
use serde::Serialize;

use crate::models::{MediaImage, Method, SavedTopic, Topic, User};

#[derive(Serialize)]
struct SavedTopicItem {
    id: i64,
    title: String,
    slug: String,
    description: Option<String>,
    created_at: String,
    updated_at: String,
    methods_count: i64,
    saves_count: i64,
    user: SavedAuthor,
}

#[derive(Serialize)]
struct SavedAuthor {
    id: i64,
    name: String,
    username: Option<String>,
    avatar_url: Option<String>,
}

pub async fn create(Params(slug): Params<String>) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    Ok(Redirect::to(format!("/topics/{}", topic.slug)))
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let saved_ids: Vec<i64> = SavedTopic::query()
        .filter(SavedTopic::user_id.eq(user.id))
        .order_by(SavedTopic::created_at.desc())
        .order_by(SavedTopic::id.desc())
        .pluck(SavedTopic::topic_id)
        .await?;

    let paginator = if saved_ids.is_empty() {
        Topic::query().filter(Topic::id.eq(-1_i64)).paginate(12).await?
    } else {
        Topic::query()
            .filter(Topic::id.is_in(saved_ids) & Topic::hidden_at.is_null())
            .order_by(Topic::created_at.desc())
            .order_by(Topic::id.desc())
            .paginate(12)
            .await?
    };

    if paginator.current_page() > paginator.last_page() && paginator.last_page() >= 1 {
        return Ok(Redirect::to(format!("/saved?page={}", paginator.last_page())).into_response());
    }

    let uids: Vec<i64> = paginator.items().iter().map(|t| t.user_id).collect();
    let users = if uids.is_empty() {
        Vec::new()
    } else {
        User::query().filter(User::id.is_in(uids)).get().await?
    };
    let mut avatar_map = HashMap::new();
    for u in &users {
        if let Some(av_id) = u.avatar_image_id
            && let Some(img) = MediaImage::find(av_id).await?
            && let Ok(disk) = storage::disk(&img.disk)
            && let Ok(url) = disk.url(&img.path).await
        {
            avatar_map.insert(u.id, url);
        }
    }
    let user_map: HashMap<i64, User> = users.into_iter().map(|u| (u.id, u)).collect();

    let mut items = Vec::with_capacity(paginator.items().len());
    for t in paginator.items() {
        let methods_count = Method::query()
            .filter(Method::topic_id.eq(t.id) & Method::hidden_at.is_null())
            .count()
            .await? as i64;
        let saves_count = SavedTopic::query()
            .filter(SavedTopic::topic_id.eq(t.id) & SavedTopic::user_id.ne(t.user_id))
            .count()
            .await? as i64;
        let author = user_map.get(&t.user_id);
        items.push(SavedTopicItem {
            id: t.id,
            title: t.title.clone(),
            slug: t.slug.clone(),
            description: t.description.clone(),
            created_at: t.created_at.to_string(),
            updated_at: t.updated_at.to_string(),
            methods_count,
            saves_count,
            user: SavedAuthor {
                id: t.user_id,
                name: author.map(|u| u.name.clone()).unwrap_or_default(),
                username: author.and_then(|u| u.username.clone()),
                avatar_url: avatar_map.get(&t.user_id).cloned(),
            },
        });
    }

    let mut iter = items.into_iter();
    let mapped = paginator.map(|_| iter.next().expect("aligned saved topics"));

    let mut response = inertia::render("saved/index", props! { topics => mapped }).into_response();
    response
        .headers_mut()
        .insert("cache-control", "private, no-store".parse().unwrap());
    Ok(response)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };

    let exists = SavedTopic::query()
        .filter(SavedTopic::user_id.eq(user.id) & SavedTopic::topic_id.eq(topic.id))
        .exists()
        .await?;
    if !exists {
        create!(SavedTopic {
            user_id: user.id,
            topic_id: topic.id,
        })
        .await?;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Topic saved to your private list." }),
    )?;

    Ok(Redirect::to(format!("/topics/{}", topic.slug)))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let uid = user.id;
    let tid = topic.id;
    db::query!("DELETE FROM saved_topics WHERE user_id = {uid} AND topic_id = {tid}")
        .delete()
        .await?;

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Topic removed from your saved list." }),
    )?;

    Ok(Redirect::to(format!("/topics/{}", topic.slug)))
}
