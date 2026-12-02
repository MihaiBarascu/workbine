use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct WorkbineConfig {
    #[env("WORKBINE_REVISION")]
    pub revision: Option<String>,

    #[env("TURNSTILE_ENABLED", default = false)]
    pub turnstile_enabled: bool,
    #[env("TURNSTILE_SITE_KEY")]
    pub turnstile_site_key: Option<String>,
    #[env("TURNSTILE_SECRET_KEY")]
    pub turnstile_secret_key: Option<String>,

    #[env("MEDIA_ENABLED", default = false)]
    pub media_enabled: bool,
    #[env("MEDIA_DISK", default = "r2")]
    pub media_disk: String,
    #[env("MEDIA_MAX_UPLOAD_KB", default = 5120)]
    pub media_max_upload_kb: u64,
    #[env("MEDIA_MAX_PIXELS", default = 16_000_000)]
    pub media_max_pixels: u64,
    #[env("MEDIA_AVATAR_DIMENSION", default = 512)]
    pub media_avatar_dimension: u32,
    #[env("MEDIA_EVIDENCE_DIMENSION", default = 1600)]
    pub media_evidence_dimension: u32,
    #[env("MEDIA_MAX_IMAGE_BYTES", default = 1_048_576)]
    pub media_max_image_bytes: usize,
    #[env("MEDIA_USER_QUOTA_BYTES", default = 52_428_800)]
    pub media_user_quota_bytes: i64,
    #[env("MEDIA_UPLOADS_PER_HOUR", default = 10)]
    pub media_uploads_per_hour: u32,
    #[env("MEDIA_UPLOADS_PER_DAY", default = 30)]
    pub media_uploads_per_day: u32,
    #[env("MEDIA_GLOBAL_UPLOADS_PER_DAY", default = 500)]
    pub media_global_uploads_per_day: u32,

    #[env("CONTENT_MODERATION_ENABLED", default = false)]
    pub moderation_enabled: bool,
    #[env("MODERATION_ADMIN_USER_IDS")]
    pub moderation_admin_user_ids: Option<String>,
    #[env("OPENAI_API_KEY")]
    pub openai_api_key: Option<String>,

    #[env("COMMUNITY_REPORTS_ENABLED", default = false)]
    pub reports_enabled: bool,
}

impl WorkbineConfig {
    pub fn admin_user_ids(&self) -> Vec<i64> {
        self.moderation_admin_user_ids
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter_map(|s| s.trim().parse::<i64>().ok())
            .collect()
    }

    pub fn is_moderator(&self, user_id: i64) -> bool {
        self.admin_user_ids().contains(&user_id)
    }
}
