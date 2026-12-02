use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::Method;

#[model]
pub struct MethodUpdate {
    pub id: i64,
    pub method_id: i64,
    pub submission_id: Uuid,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub method: BelongsTo<Method>,
}
