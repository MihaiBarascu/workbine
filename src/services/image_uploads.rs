use std::io::Cursor;

use image::{DynamicImage, GenericImageView, ImageFormat};
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::str::Uuid;

use crate::config::workbine::WorkbineConfig;
use crate::models::{Experience, MediaImage, Method, Topic, User};
use crate::services::content_moderation;
use crate::support::field_error;

pub const GLOBAL_DAILY_KEY: &str = "media:global:day";

pub fn enabled() -> bool {
    let config = laravel::config();
    let cfg = config.section::<WorkbineConfig>();
    cfg.media_enabled && configured(cfg)
}

pub fn configured(cfg: &WorkbineConfig) -> bool {
    if cfg.media_disk != "r2" {
        return cfg.media_disk == "public";
    }
    // R2 disk configuration is validated via storage::disk("r2") availability.
    storage::disk("r2").is_ok()
}

pub async fn store(user: &User, bytes: &[u8], field: &str, rich_text: bool) -> laravel::Result<MediaImage> {
    let config = laravel::config();
    let cfg = config.section::<WorkbineConfig>();
    if !cfg.media_enabled || !configured(cfg) {
        return Err(field_error(field, "Image uploads are not available yet."));
    }

    let max_upload_bytes = (cfg.media_max_upload_kb * 1024) as usize;
    if bytes.is_empty() || bytes.len() > max_upload_bytes {
        return Err(field_error(
            field,
            format!("Image must be at most {} MB.", cfg.media_max_upload_kb / 1024),
        ));
    }

    let (webp, width, height) = encode_webp(bytes, field, cfg)?;
    content_moderation::check_image(user, &webp, field).await?;

    let used_bytes: i64 = MediaImage::query()
        .filter(MediaImage::user_id.eq(user.id))
        .sum(MediaImage::bytes)
        .await?
        .unwrap_or(0) as i64;

    if used_bytes + (webp.len() as i64) > cfg.media_user_quota_bytes {
        return Err(field_error(
            field,
            "Your image storage is full. Remove an existing image before uploading another.",
        ));
    }

    let path = format!("images/{}.webp", Uuid::new_v4());
    let image = create!(MediaImage {
        user_id: Some(user.id),
        disk: cfg.media_disk.clone(),
        path: path.clone(),
        bytes: webp.len() as i32,
        width: width as i32,
        height: height as i32,
        rich_text,
    })
    .await?;

    let disk = match storage::disk(&image.disk) {
        Ok(d) => d,
        Err(_) => {
            let _ = discard(Some(image)).await;
            return Err(field_error(field, "The image could not be saved. Please try again."));
        }
    };

    if disk.put(&image.path, webp).await.is_err() {
        let _ = discard(Some(image)).await;
        return Err(field_error(field, "The image could not be saved. Please try again."));
    }

    let global_hits: u32 = laravel::cache::get(GLOBAL_DAILY_KEY).await.ok().flatten().unwrap_or(0);
    let _ = laravel::cache::put(GLOBAL_DAILY_KEY, global_hits + 1, 24.hours()).await;

    Ok(image)
}

fn encode_webp(bytes: &[u8], field: &str, cfg: &WorkbineConfig) -> laravel::Result<(Vec<u8>, u32, u32)> {
    let format =
        image::guess_format(bytes).map_err(|_| field_error(field, "Choose a valid JPEG, PNG or WebP image."))?;
    if !matches!(format, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) {
        return Err(field_error(field, "Choose a valid JPEG, PNG or WebP image."));
    }

    let img = image::load_from_memory_with_format(bytes, format)
        .map_err(|_| field_error(field, "This image could not be read. Please choose another image."))?;

    let (w, h) = img.dimensions();
    if w < 1 || h < 1 || (w as u64) * (h as u64) > cfg.media_max_pixels {
        return Err(field_error(
            field,
            "Choose an image with no more than 16 million pixels.",
        ));
    }

    let dim = if field == "avatar" {
        cfg.media_avatar_dimension
    } else {
        cfg.media_evidence_dimension
    };

    let resized: DynamicImage = if field == "avatar" {
        if w > dim || h > dim {
            img.resize_to_fill(dim, dim, image::imageops::FilterType::Lanczos3)
        } else {
            let side = w.min(h);
            img.resize_to_fill(side, side, image::imageops::FilterType::Lanczos3)
        }
    } else if w > dim || h > dim {
        img.resize(dim, dim, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };

    let (out_w, out_h) = resized.dimensions();
    let mut buf = Cursor::new(Vec::new());
    resized
        .write_to(&mut buf, ImageFormat::WebP)
        .map_err(|_| field_error(field, "This image could not be encoded. Please choose another image."))?;

    let out = buf.into_inner();
    if out.len() > cfg.media_max_image_bytes {
        return Err(field_error(
            field,
            "This image is still too large after compression. Please choose a smaller image.",
        ));
    }

    Ok((out, out_w, out_h))
}

pub async fn discard(image: Option<MediaImage>) -> bool {
    let Some(mut image) = image else {
        return true;
    };

    let is_referenced = is_image_referenced(&image).await.unwrap_or(true);
    if is_referenced {
        return false;
    }

    if update!(image { pending_deletion: true }).await.is_err() {
        return false;
    }

    let Ok(disk) = storage::disk(&image.disk) else {
        return false;
    };

    if disk.delete(&image.path).await.is_err() {
        return false;
    }

    image.delete().await.is_ok()
}

async fn is_image_referenced(image: &MediaImage) -> laravel::Result<bool> {
    if image.rich_method_id.is_some()
        || image.rich_experience_id.is_some()
        || image.gallery_method_id.is_some()
        || image.gallery_experience_id.is_some()
    {
        return Ok(true);
    }
    if User::query()
        .filter(User::avatar_image_id.eq(image.id))
        .exists()
        .await?
    {
        return Ok(true);
    }
    if Experience::query()
        .filter(Experience::evidence_image_id.eq(image.id))
        .exists()
        .await?
    {
        return Ok(true);
    }
    Ok(false)
}

pub async fn delete_account_images(user_id: i64) -> laravel::Result<Vec<MediaImage>> {
    let user_topic_ids: Vec<i64> = Topic::query()
        .filter(Topic::user_id.eq(user_id))
        .pluck(Topic::id)
        .await?;

    let mut method_ids: Vec<i64> = Method::query()
        .filter(Method::user_id.eq(user_id))
        .pluck(Method::id)
        .await?;
    if !user_topic_ids.is_empty() {
        let topic_method_ids: Vec<i64> = Method::query()
            .filter(Method::topic_id.is_in(user_topic_ids))
            .pluck(Method::id)
            .await?;
        method_ids.extend(topic_method_ids);
    }

    let mut exp_ids: Vec<i64> = Experience::query()
        .filter(Experience::user_id.eq(user_id))
        .pluck(Experience::id)
        .await?;
    if !method_ids.is_empty() {
        let method_exp_ids: Vec<i64> = Experience::query()
            .filter(Experience::method_id.is_in(method_ids.clone()))
            .pluck(Experience::id)
            .await?;
        exp_ids.extend(method_exp_ids);
    }

    let mut images = MediaImage::query()
        .filter(MediaImage::user_id.eq(user_id) & MediaImage::rich_text.eq(true))
        .get()
        .await?;

    if !method_ids.is_empty() {
        let m_imgs = MediaImage::query()
            .filter(
                MediaImage::gallery_method_id.is_in(method_ids.clone()) | MediaImage::rich_method_id.is_in(method_ids),
            )
            .get()
            .await?;
        images.extend(m_imgs);
    }
    if !exp_ids.is_empty() {
        let e_imgs = MediaImage::query()
            .filter(
                MediaImage::gallery_experience_id.is_in(exp_ids.clone())
                    | MediaImage::rich_experience_id.is_in(exp_ids),
            )
            .get()
            .await?;
        images.extend(e_imgs);
    }

    if let Some(u) = User::find(user_id).await?
        && let Some(av_id) = u.avatar_image_id
        && let Some(av) = MediaImage::find(av_id).await?
    {
        images.push(av);
    }

    Ok(images)
}

pub async fn contribution_images(kind: &str, target_id: i64) -> laravel::Result<Vec<MediaImage>> {
    match kind {
        "topic" => {
            let method_ids: Vec<i64> = Method::query()
                .filter(Method::topic_id.eq(target_id))
                .pluck(Method::id)
                .await?;
            if method_ids.is_empty() {
                return Ok(Vec::new());
            }
            let exp_ids: Vec<i64> = Experience::query()
                .filter(Experience::method_id.is_in(method_ids.clone()))
                .pluck(Experience::id)
                .await?;
            let mut imgs = MediaImage::query()
                .filter(MediaImage::gallery_method_id.is_in(method_ids))
                .get()
                .await?;
            if !exp_ids.is_empty() {
                imgs.extend(
                    MediaImage::query()
                        .filter(MediaImage::gallery_experience_id.is_in(exp_ids))
                        .get()
                        .await?,
                );
            }
            Ok(imgs)
        }
        "method" => {
            let exp_ids: Vec<i64> = Experience::query()
                .filter(Experience::method_id.eq(target_id))
                .pluck(Experience::id)
                .await?;
            let mut imgs = MediaImage::query()
                .filter(MediaImage::gallery_method_id.eq(target_id))
                .get()
                .await?;
            if !exp_ids.is_empty() {
                imgs.extend(
                    MediaImage::query()
                        .filter(MediaImage::gallery_experience_id.is_in(exp_ids))
                        .get()
                        .await?,
                );
            }
            Ok(imgs)
        }
        "experience" => {
            MediaImage::query()
                .filter(MediaImage::gallery_experience_id.eq(target_id))
                .get()
                .await
        }
        _ => Ok(Vec::new()),
    }
}

pub async fn delete_contribution_images(kind: &str, target_id: i64) -> laravel::Result<(usize, usize)> {
    let images = contribution_images(kind, target_id).await?;
    let mut deleted = 0;
    let mut failed = 0;
    for mut img in images {
        let _ = update!(img {
            gallery_method_id: None::<i64>,
            gallery_experience_id: None::<i64>,
            position: None::<i16>,
            caption: None::<String>,
            pending_deletion: true,
        })
        .await;
        if discard(Some(img)).await {
            deleted += 1;
        } else {
            failed += 1;
        }
    }
    Ok((deleted, failed))
}

pub async fn prune() -> laravel::Result<(usize, usize)> {
    let cutoff = laravel::now().timestamp() - 1.hours();
    let candidates = MediaImage::query()
        .filter(
            MediaImage::rich_method_id.is_null()
                & MediaImage::rich_experience_id.is_null()
                & MediaImage::gallery_method_id.is_null()
                & MediaImage::gallery_experience_id.is_null()
                & (MediaImage::pending_deletion.eq(true) | MediaImage::created_at.lt(cutoff)),
        )
        .get()
        .await?;

    let mut deleted = 0;
    let mut failed = 0;
    for img in candidates {
        if !is_image_referenced(&img).await.unwrap_or(true) {
            if discard(Some(img)).await {
                deleted += 1;
            } else {
                failed += 1;
            }
        }
    }
    let _ = db::query!("SELECT 1").scalar::<i64>().await;
    Ok((deleted, failed))
}
