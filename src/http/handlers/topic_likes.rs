use laravel::auth::Authenticated;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Topic, TopicLike, User};

pub async fn create(Params(slug): Params<String>) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    Ok(Redirect::to(format!("/topics/{}", topic.slug)))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
) -> laravel::Result<Redirect> {
    let Some(topic) = Topic::first_where(Topic::slug.eq(&slug) & Topic::hidden_at.is_null()).await? else {
        laravel::abort!(404);
    };
    if user.id == topic.user_id {
        laravel::abort!(403);
    }

    let exists = TopicLike::query()
        .filter(TopicLike::user_id.eq(user.id) & TopicLike::topic_id.eq(topic.id))
        .exists()
        .await?;
    if !exists {
        create!(TopicLike {
            user_id: user.id,
            topic_id: topic.id,
        })
        .await?;
    }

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
    db::query!("DELETE FROM topic_likes WHERE user_id = {uid} AND topic_id = {tid}")
        .delete()
        .await?;

    Ok(Redirect::to(format!("/topics/{}", topic.slug)))
}
