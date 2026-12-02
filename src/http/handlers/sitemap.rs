use std::collections::HashMap;

use laravel::prelude::*;

use crate::models::{Method, Topic, User};

pub async fn index() -> laravel::Result<Response> {
    let base = laravel::config().app.url.trim_end_matches('/').to_string();

    let topics = Topic::query()
        .filter(Topic::hidden_at.is_null())
        .order_by(Topic::id.asc())
        .get()
        .await?;
    let topic_slugs: HashMap<i64, String> = topics.iter().map(|t| (t.id, t.slug.clone())).collect();

    let methods = Method::query()
        .filter(Method::hidden_at.is_null())
        .order_by(Method::id.asc())
        .get()
        .await?;

    let members = User::query()
        .filter(User::username.is_not_null())
        .order_by(User::id.asc())
        .get()
        .await?;

    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    xml.push_str(&format!("  <url><loc>{base}/</loc></url>\n"));
    xml.push_str(&format!("  <url><loc>{base}/community/guide</loc></url>\n"));
    xml.push_str(&format!("  <url><loc>{base}/community/reputation</loc></url>\n"));

    for m in members {
        if let Some(username) = m.username {
            xml.push_str(&format!("  <url><loc>{base}/members/{username}</loc></url>\n"));
        }
    }
    for t in &topics {
        xml.push_str(&format!(
            "  <url><loc>{base}/topics/{}</loc><lastmod>{}</lastmod></url>\n",
            t.slug, t.updated_at
        ));
    }
    for m in methods {
        if let Some(slug) = topic_slugs.get(&m.topic_id) {
            xml.push_str(&format!(
                "  <url><loc>{base}/topics/{slug}/methods/{}</loc><lastmod>{}</lastmod></url>\n",
                m.id, m.updated_at
            ));
        }
    }
    xml.push_str("</urlset>\n");

    let mut resp = Response::new(xml);
    resp.headers_mut()
        .insert("content-type", "application/xml; charset=UTF-8".parse().unwrap());
    Ok(resp)
}
