use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::User;

#[model]
pub struct ContentReport {
    pub id: i64,
    pub user_id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub reason: String,
    pub details: Option<String>,
    #[default]
    pub status: String,
    pub review_note: Option<String>,
    pub reviewed_at: Option<Timestamp>,
    pub reviewed_by: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
