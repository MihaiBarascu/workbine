use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::config::workbine::WorkbineConfig;
use crate::models::User;

#[middleware]
pub async fn throttle_image_uploads(request: Request, next: Next) -> laravel::Result<Response> {
    let is_multipart = request
        .header("content-type")
        .is_some_and(|v| v.contains("multipart/form-data"));
    if !is_multipart {
        return Ok(next.run(request).await);
    }

    let config = laravel::config();
    let cfg = config.section::<WorkbineConfig>();
    if let Ok(Some(user)) = request.user::<User>().await {
        let hour_key = format!("media:hour:{}", user.id);
        let day_key = format!("media:day:{}", user.id);

        let hour_count: u32 = laravel::cache::get(&hour_key).await.ok().flatten().unwrap_or(0);
        if hour_count >= cfg.media_uploads_per_hour {
            laravel::abort!(429, "Too many image uploads. Please try again later.");
        }

        let day_count: u32 = laravel::cache::get(&day_key).await.ok().flatten().unwrap_or(0);
        if day_count >= cfg.media_uploads_per_day {
            laravel::abort!(429, "Too many image uploads. Please try again later.");
        }

        let global_count: u32 = laravel::cache::get("media:global:day")
            .await
            .ok()
            .flatten()
            .unwrap_or(0);
        if global_count >= cfg.media_global_uploads_per_day {
            laravel::abort!(429, "Too many image uploads. Please try again later.");
        }

        let _ = laravel::cache::put(&hour_key, hour_count + 1, 1.hours()).await;
        let _ = laravel::cache::put(&day_key, day_count + 1, 24.hours()).await;
    }

    Ok(next.run(request).await)
}
