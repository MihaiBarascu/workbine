use sha2::{Digest, Sha256};

use crate::models::{Method, Topic, TopicTag};
use crate::support::photos::{self, GalleryTarget};

pub async fn topic_token(topic: &Topic) -> laravel::Result<String> {
    let mut tags: Vec<String> = TopicTag::query()
        .filter(TopicTag::topic_id.eq(topic.id))
        .order_by(TopicTag::name.asc())
        .pluck(TopicTag::name)
        .await?;
    tags.sort();

    let payload = serde_json::json!({
        "title": topic.title,
        "description": topic.description,
        "category": topic.category,
        "tags": tags,
    });
    let json = serde_json::to_vec(&payload).map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(hex::encode(Sha256::digest(json)))
}

pub async fn method_token(method: &Method) -> laravel::Result<String> {
    let gallery = photos::fingerprint(GalleryTarget::Method(method.id)).await?;
    let payload = serde_json::json!({
        "title": method.title,
        "body": method.body,
        "body_document": method.body_document,
        "source_url": method.source_url,
        "photos": gallery,
    });
    let json = serde_json::to_vec(&payload).map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(hex::encode(Sha256::digest(json)))
}
