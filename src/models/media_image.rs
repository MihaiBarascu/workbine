use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct MediaImage {
    pub id: i64,
    pub user_id: Option<i64>,
    pub disk: String,
    pub path: String,
    pub bytes: i32,
    pub width: i32,
    pub height: i32,
    #[default]
    pub pending_deletion: bool,
    #[default]
    pub rich_text: bool,
    pub rich_method_id: Option<i64>,
    pub rich_experience_id: Option<i64>,
    pub gallery_method_id: Option<i64>,
    pub gallery_experience_id: Option<i64>,
    pub position: Option<i16>,
    pub caption: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
