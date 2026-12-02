use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage;
use serde::Serialize;

use crate::models::{CommunityNotification, Experience, MediaImage, Method, Topic, User};
use crate::support::report_targets::{self, ReportTarget};

#[derive(Serialize)]
struct NotificationItem {
    id: i64,
    actor: ActorRef,
    title: String,
    kind: &'static str,
    read: bool,
    created_at: String,
}

#[derive(Serialize)]
struct ActorRef {
    name: String,
    username: Option<String>,
    avatar_url: Option<String>,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let visible_method_ids: Vec<i64> = Method::query()
        .filter(Method::hidden_at.is_null())
        .pluck(Method::id)
        .await?;

    let paginator = if visible_method_ids.is_empty() {
        CommunityNotification::query()
            .filter(CommunityNotification::id.eq(-1_i64))
            .paginate(20)
            .await?
    } else {
        CommunityNotification::query()
            .filter(
                CommunityNotification::user_id.eq(user.id) & CommunityNotification::method_id.is_in(visible_method_ids),
            )
            .order_by(CommunityNotification::id.desc())
            .paginate(20)
            .await?
    };

    if paginator.current_page() > paginator.last_page() && paginator.last_page() >= 1 {
        return Ok(Redirect::to(format!("/notifications?page={}", paginator.last_page())).into_response());
    }

    let actor_ids: Vec<i64> = paginator.items().iter().map(|n| n.actor_id).collect();
    let method_ids: Vec<i64> = paginator.items().iter().map(|n| n.method_id).collect();
    let actors = if actor_ids.is_empty() {
        Vec::new()
    } else {
        User::query().filter(User::id.is_in(actor_ids)).get().await?
    };
    let mut avatar_map = HashMap::new();
    for a in &actors {
        if let Some(av_id) = a.avatar_image_id
            && let Some(img) = MediaImage::find(av_id).await?
            && let Ok(disk) = storage::disk(&img.disk)
            && let Ok(url) = disk.url(&img.path).await
        {
            avatar_map.insert(a.id, url);
        }
    }
    let actor_map: HashMap<i64, User> = actors.into_iter().map(|a| (a.id, a)).collect();

    let methods = if method_ids.is_empty() {
        Vec::new()
    } else {
        Method::query().filter(Method::id.is_in(method_ids)).get().await?
    };
    let topic_ids: Vec<i64> = methods.iter().map(|m| m.topic_id).collect();
    let topics = if topic_ids.is_empty() {
        Vec::new()
    } else {
        Topic::query().filter(Topic::id.is_in(topic_ids)).get().await?
    };
    let topic_map: HashMap<i64, Topic> = topics.into_iter().map(|t| (t.id, t)).collect();
    let method_map: HashMap<i64, Method> = methods.into_iter().map(|m| (m.id, m)).collect();

    let mut items = Vec::with_capacity(paginator.items().len());
    for n in paginator.items() {
        let actor = actor_map.get(&n.actor_id);
        let method = method_map.get(&n.method_id);
        let topic = method.and_then(|m| topic_map.get(&m.topic_id));
        let title = if n.experience_id.is_none() {
            topic.map(|t| t.title.clone()).unwrap_or_default()
        } else {
            method.map(|m| m.title.clone()).unwrap_or_default()
        };
        items.push(NotificationItem {
            id: n.id,
            actor: ActorRef {
                name: actor.map(|a| a.name.clone()).unwrap_or_default(),
                username: actor.and_then(|a| a.username.clone()),
                avatar_url: avatar_map.get(&n.actor_id).cloned(),
            },
            title,
            kind: if n.experience_id.is_none() {
                "method"
            } else {
                "response"
            },
            read: n.read_at.is_some(),
            created_at: n.created_at.to_string(),
        });
    }

    let mut iter = items.into_iter();
    let mapped = paginator.map(|_| iter.next().expect("aligned notifications"));

    let mut response = inertia::render("notifications/index", props! { notifications => mapped }).into_response();
    response
        .headers_mut()
        .insert("cache-control", "private, no-store".parse().unwrap());
    Ok(response)
}

pub async fn open(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let Some(mut item) = CommunityNotification::first_where(
        CommunityNotification::id.eq(id) & CommunityNotification::user_id.eq(user.id),
    )
    .await?
    else {
        laravel::abort!(404);
    };

    let Some(method) = Method::first_where(Method::id.eq(item.method_id) & Method::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    let Some(topic) = Topic::first_where(Topic::id.eq(method.topic_id) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };

    if item.read_at.is_none() {
        update!(item {
            read_at: Some(laravel::now().timestamp())
        })
        .await?;
    }

    if let Some(exp_id) = item.experience_id {
        let Some(exp) = Experience::first_where(Experience::id.eq(exp_id) & Experience::hidden_at.is_null()).await?
        else {
            laravel::abort!(404);
        };
        let url = report_targets::url(&ReportTarget::Experience(exp)).await?;
        return Ok(Redirect::to(url));
    }

    Ok(Redirect::to(format!("/topics/{}/methods/{}", topic.slug, method.id)))
}

pub async fn read_all(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    let uid = user.id;
    let now_ts = laravel::now().timestamp();
    db::query!("UPDATE community_notifications SET read_at = {now_ts} WHERE user_id = {uid} AND read_at IS NULL")
        .update()
        .await?;

    Ok(Redirect::to("/notifications"))
}
