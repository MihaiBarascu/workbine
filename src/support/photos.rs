use std::collections::{HashMap, HashSet};

use laravel::model::update;
use laravel::storage;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::models::MediaImage;
use crate::support::field_error;

pub const LIMIT: usize = 6;
pub const CAPTION_LIMIT: usize = 140;

pub const INVALID_INPUT: &str = "A photo could not be attached. Remove it and add it again.";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PhotoInput {
    #[serde(deserialize_with = "photo_id")]
    pub id: i64,
    pub caption: Option<String>,
}

/// Accept an ID as a JSON number or as a decimal string. Inertia builds the
/// request from `FormData`, so hidden inputs always arrive as strings ("17").
fn photo_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Number(i64),
        Text(String),
    }

    let id = match Raw::deserialize(deserializer)? {
        Raw::Number(id) => id,
        Raw::Text(text) if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) => {
            text.parse().map_err(D::Error::custom)?
        }
        Raw::Text(_) => return Err(D::Error::custom("photo id must be a positive integer")),
    };
    if id <= 0 {
        return Err(D::Error::custom("photo id must be a positive integer"));
    }
    Ok(id)
}

/// Parse a gallery field from the request. A missing or null field is an empty
/// list; whether that empties an existing gallery is the caller's decision
/// (`{field}_present`). Any malformed entry rejects the whole request, so
/// callers must parse before writing anything.
pub fn parse_inputs(value: Option<&Value>, field: &str) -> laravel::Result<Vec<PhotoInput>> {
    let photos = match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| PhotoInput::deserialize(item).map_err(|_| field_error(field, INVALID_INPUT)))
            .collect::<laravel::Result<Vec<_>>>()?,
        Some(_) => return Err(field_error(field, INVALID_INPUT)),
    };
    validate_inputs(&photos, field)?;
    Ok(photos)
}

#[derive(Clone, Debug, Serialize)]
pub struct GalleryPhoto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub url: String,
    pub width: i32,
    pub height: i32,
    pub caption: Option<String>,
}

#[derive(Clone, Copy)]
pub enum GalleryTarget {
    Method(i64),
    Experience(i64),
}

pub fn validate_inputs(photos: &[PhotoInput], field: &str) -> laravel::Result<()> {
    if photos.len() > LIMIT {
        return Err(field_error(field, format!("You can attach at most {LIMIT} photos.")));
    }
    let mut seen = HashSet::new();
    for p in photos {
        if !seen.insert(p.id) {
            return Err(field_error(field, "Duplicate photos are not allowed."));
        }
        if let Some(cap) = p.caption.as_deref()
            && cap.chars().count() > CAPTION_LIMIT
        {
            return Err(field_error(
                field,
                format!("Photo captions must be at most {CAPTION_LIMIT} characters."),
            ));
        }
    }
    Ok(())
}

pub async fn sync(target: GalleryTarget, author_id: i64, photos: &[PhotoInput], field: &str) -> laravel::Result<()> {
    validate_inputs(photos, field)?;

    let ids: Vec<i64> = photos.iter().map(|p| p.id).collect();
    let existing_for_target = match target {
        GalleryTarget::Method(mid) => {
            MediaImage::query()
                .filter(MediaImage::gallery_method_id.eq(mid))
                .get()
                .await?
        }
        GalleryTarget::Experience(eid) => {
            MediaImage::query()
                .filter(MediaImage::gallery_experience_id.eq(eid))
                .get()
                .await?
        }
    };

    let mut by_id: HashMap<i64, MediaImage> = existing_for_target.into_iter().map(|m| (m.id, m)).collect();

    if !ids.is_empty() {
        let requested = MediaImage::query()
            .filter(MediaImage::id.is_in(ids.clone()))
            .get()
            .await?;
        for m in requested {
            by_id.entry(m.id).or_insert(m);
        }
    }

    for id in &ids {
        let Some(img) = by_id.get(id) else {
            return Err(field_error(
                field,
                "A photo is no longer available. Remove it and upload it again.",
            ));
        };
        let in_this = match target {
            GalleryTarget::Method(mid) => img.gallery_method_id == Some(mid),
            GalleryTarget::Experience(eid) => img.gallery_experience_id == Some(eid),
        };
        let unattached = img.rich_text
            && !img.pending_deletion
            && img.gallery_method_id.is_none()
            && img.gallery_experience_id.is_none()
            && img.rich_method_id.is_none()
            && img.rich_experience_id.is_none();

        if img.user_id != Some(author_id) || (!in_this && !unattached) {
            return Err(field_error(
                field,
                "A photo is no longer available. Remove it and upload it again.",
            ));
        }
    }

    for (pos, photo) in photos.iter().enumerate() {
        if let Some(mut img) = by_id.remove(&photo.id) {
            let cap = photo
                .caption
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            match target {
                GalleryTarget::Method(mid) => {
                    update!(img {
                        gallery_method_id: Some(mid),
                        position: Some(pos as i16),
                        caption: cap,
                    })
                    .await?;
                }
                GalleryTarget::Experience(eid) => {
                    update!(img {
                        gallery_experience_id: Some(eid),
                        position: Some(pos as i16),
                        caption: cap,
                    })
                    .await?;
                }
            }
        }
    }

    // Any remaining images previously in this gallery are marked pending_deletion.
    for (_, mut removed) in by_id {
        let was_in_target = match target {
            GalleryTarget::Method(mid) => removed.gallery_method_id == Some(mid),
            GalleryTarget::Experience(eid) => removed.gallery_experience_id == Some(eid),
        };
        if was_in_target {
            match target {
                GalleryTarget::Method(_) => {
                    update!(removed {
                        gallery_method_id: None::<i64>,
                        position: None::<i16>,
                        caption: None::<String>,
                        pending_deletion: true,
                    })
                    .await?;
                }
                GalleryTarget::Experience(_) => {
                    update!(removed {
                        gallery_experience_id: None::<i64>,
                        position: None::<i16>,
                        caption: None::<String>,
                        pending_deletion: true,
                    })
                    .await?;
                }
            }
        }
    }

    Ok(())
}

pub async fn fingerprint(target: GalleryTarget) -> laravel::Result<Vec<(i64, Option<String>)>> {
    let imgs = match target {
        GalleryTarget::Method(mid) => {
            MediaImage::query()
                .filter(MediaImage::gallery_method_id.eq(mid))
                .order_by(MediaImage::position.asc())
                .order_by(MediaImage::id.asc())
                .get()
                .await?
        }
        GalleryTarget::Experience(eid) => {
            MediaImage::query()
                .filter(MediaImage::gallery_experience_id.eq(eid))
                .order_by(MediaImage::position.asc())
                .order_by(MediaImage::id.asc())
                .get()
                .await?
        }
    };
    Ok(imgs.into_iter().map(|m| (m.id, m.caption)).collect())
}

pub fn captions_text(photos: &[PhotoInput]) -> String {
    photos
        .iter()
        .filter_map(|p| p.caption.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .collect::<Vec<_>>()
        .join("\n")
}

pub async fn serialize(photos: &[MediaImage], with_ids: bool) -> Vec<GalleryPhoto> {
    let mut out = Vec::with_capacity(photos.len());
    for img in photos {
        let url = storage::disk(&img.disk).ok();
        let resolved_url = match url {
            Some(disk) => disk.url(&img.path).await.unwrap_or_default(),
            None => String::new(),
        };
        out.push(GalleryPhoto {
            id: with_ids.then_some(img.id),
            url: resolved_url,
            width: img.width,
            height: img.height,
            caption: img.caption.clone(),
        });
    }
    out
}
