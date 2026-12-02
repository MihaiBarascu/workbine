use std::collections::HashMap;

use laravel::db::{self, AnyTransaction};
use serde_json::Value;

const CAPTION_LIMIT: usize = 140;

pub async fn migrate(_tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let method_rows = db::query!(
        "SELECT id FROM methods WHERE body_document IS NOT NULL OR id IN (SELECT rich_method_id FROM media_images WHERE rich_method_id IS NOT NULL) ORDER BY id"
    )
    .select()
    .await?;
    for row in method_rows {
        let id: i64 = row.try_get("id")?;
        convert_method(id).await?;
    }

    let exp_rows = db::query!(
        "SELECT id FROM experiences WHERE body_document IS NOT NULL OR id IN (SELECT rich_experience_id FROM media_images WHERE rich_experience_id IS NOT NULL) ORDER BY id"
    )
    .select()
    .await?;
    for row in exp_rows {
        let id: i64 = row.try_get("id")?;
        convert_experience(id).await?;
    }

    Ok(())
}

async fn convert_method(id: i64) -> laravel::Result<()> {
    let row = db::query!("SELECT body_document FROM methods WHERE id = {id}")
        .select_one()
        .await?
        .ok_or_else(|| laravel::Error::msg("missing method"))?;
    let body_doc_raw: Option<Value> = row.try_get("body_document")?;

    let attached_rows = db::query!("SELECT id FROM media_images WHERE rich_method_id = {id} ORDER BY id")
        .select()
        .await?;
    let attached: Vec<i64> = attached_rows
        .into_iter()
        .map(|r| r.try_get("id"))
        .collect::<Result<_, _>>()?;

    let mut photos: Vec<(i64, Option<String>)> = Vec::new();
    let mut seen: HashMap<i64, usize> = HashMap::new();
    let mut removed = false;
    let mut updated_doc: Option<Value> = None;

    if let Some(doc) = body_doc_raw {
        let cleaned = strip_images(&doc, &attached, &mut photos, &mut seen, &mut removed);
        if removed {
            updated_doc = Some(cleaned);
        }
    }

    for image_id in attached {
        if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(image_id) {
            e.insert(photos.len());
            photos.push((image_id, None));
        }
    }

    for (pos, (image_id, caption)) in photos.into_iter().enumerate() {
        let pos_i32 = pos as i32;
        db::query!(
            "UPDATE media_images SET gallery_method_id = {id}, rich_method_id = NULL, rich_text = true, position = {pos_i32}, caption = {caption} WHERE id = {image_id}"
        )
        .update()
        .await?;
    }

    if let Some(doc) = updated_doc {
        let plain = extract_text(&doc).trim().to_string();
        let doc_str = serde_json::to_string(&doc).map_err(|e| laravel::Error::msg(e.to_string()))?;
        db::query!("UPDATE methods SET body_document = {doc_str}, body = {plain} WHERE id = {id}")
            .update()
            .await?;
    }

    Ok(())
}

async fn convert_experience(id: i64) -> laravel::Result<()> {
    let row = db::query!("SELECT body_document, evidence_image_id FROM experiences WHERE id = {id}")
        .select_one()
        .await?
        .ok_or_else(|| laravel::Error::msg("missing experience"))?;
    let body_doc_raw: Option<Value> = row.try_get("body_document")?;
    let evidence_image_id: Option<i64> = row.try_get("evidence_image_id")?;

    let attached_rows =
        db::query!("SELECT id FROM media_images WHERE rich_experience_id = {id} ORDER BY id")
            .select()
            .await?;
    let attached: Vec<i64> = attached_rows
        .into_iter()
        .map(|r| r.try_get("id"))
        .collect::<Result<_, _>>()?;

    let mut photos: Vec<(i64, Option<String>)> = Vec::new();
    let mut seen: HashMap<i64, usize> = HashMap::new();
    let mut removed = false;
    let mut updated_doc: Option<Value> = None;

    if let Some(doc) = body_doc_raw {
        let cleaned = strip_images(&doc, &attached, &mut photos, &mut seen, &mut removed);
        if removed {
            updated_doc = Some(cleaned);
        }
    }

    for image_id in attached {
        if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(image_id) {
            e.insert(photos.len());
            photos.push((image_id, None));
        }
    }

    let mut clear_evidence = false;
    if let Some(ev_id) = evidence_image_id {
        if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(ev_id) {
            e.insert(photos.len());
            photos.push((ev_id, None));
        }
        clear_evidence = true;
    }

    for (pos, (image_id, caption)) in photos.into_iter().enumerate() {
        let pos_i32 = pos as i32;
        db::query!(
            "UPDATE media_images SET gallery_experience_id = {id}, rich_experience_id = NULL, rich_text = true, position = {pos_i32}, caption = {caption} WHERE id = {image_id}"
        )
        .update()
        .await?;
    }

    if let Some(doc) = updated_doc {
        let plain = extract_text(&doc).trim().to_string();
        let doc_str = serde_json::to_string(&doc).map_err(|e| laravel::Error::msg(e.to_string()))?;
        if clear_evidence {
            db::query!(
                "UPDATE experiences SET body_document = {doc_str}, body = {plain}, evidence_image_id = NULL WHERE id = {id}"
            )
            .update()
            .await?;
        } else {
            db::query!(
                "UPDATE experiences SET body_document = {doc_str}, body = {plain} WHERE id = {id}"
            )
            .update()
            .await?;
        }
    } else if clear_evidence {
        db::query!("UPDATE experiences SET evidence_image_id = NULL WHERE id = {id}")
            .update()
            .await?;
    }

    Ok(())
}

fn strip_images(
    node: &Value,
    attached: &[i64],
    photos: &mut Vec<(i64, Option<String>)>,
    seen: &mut HashMap<i64, usize>,
    removed: &mut bool,
) -> Value {
    let Some(obj) = node.as_object() else {
        return node.clone();
    };
    let Some(children) = obj.get("content").and_then(|v| v.as_array()) else {
        return node.clone();
    };

    let mut content = Vec::new();
    let mut removed_here = false;

    for child in children {
        let child_type = child.get("type").and_then(|v| v.as_str());
        if child_type != Some("image") {
            content.push(strip_images(child, attached, photos, seen, removed));
            continue;
        }
        *removed = true;
        removed_here = true;

        let image_id = child
            .get("attrs")
            .and_then(|a| a.get("imageId"))
            .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
        let alt = child
            .get("attrs")
            .and_then(|a| a.get("alt"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        let own = image_id.is_some_and(|id| attached.contains(&id));
        let mut stored_caption = false;
        if own
            && let Some(id) = image_id
            && !seen.contains_key(&id)
        {
            let cap = if alt.is_empty() || alt.chars().count() > CAPTION_LIMIT {
                None
            } else {
                stored_caption = true;
                Some(alt.clone())
            };
            seen.insert(id, photos.len());
            photos.push((id, cap));
        }

        if !alt.is_empty() && (!own || !stored_caption) {
            content.push(serde_json::json!({
                "type": "paragraph",
                "content": [{ "type": "text", "text": alt }]
            }));
        }
    }

    let node_type = obj.get("type").and_then(|v| v.as_str());
    if removed_here && node_type == Some("listItem") {
        let first_is_para = content
            .first()
            .and_then(|c| c.get("type"))
            .and_then(|t| t.as_str())
            == Some("paragraph");
        if !first_is_para {
            content.insert(0, serde_json::json!({ "type": "paragraph" }));
        }
    }
    if removed_here && node_type == Some("doc") && content.is_empty() {
        content.push(serde_json::json!({ "type": "paragraph" }));
    }

    let mut out = obj.clone();
    out.insert("content".to_string(), Value::Array(content));
    Value::Object(out)
}

fn extract_text(node: &Value) -> String {
    let node_type = node.get("type").and_then(|v| v.as_str());
    if node_type == Some("text") {
        let text = node.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let mut out = text.to_string();
        if let Some(marks) = node.get("marks").and_then(|v| v.as_array()) {
            for mark in marks {
                if mark.get("type").and_then(|v| v.as_str()) == Some("link") {
                    let href = mark
                        .get("attrs")
                        .and_then(|a| a.get("href"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    out.push_str(&format!(" ({href})"));
                }
            }
        }
        return out;
    }
    if node_type == Some("hardBreak") {
        return "\n".to_string();
    }
    let mut out = String::new();
    if let Some(children) = node.get("content").and_then(|v| v.as_array()) {
        for child in children {
            if child.is_object() {
                out.push_str(&extract_text(child));
            }
        }
    }
    if node_type == Some("paragraph") {
        out.push('\n');
    }
    out
}
