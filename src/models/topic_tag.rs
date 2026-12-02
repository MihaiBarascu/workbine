use laravel::model::{BelongsTo, model};

use crate::models::Topic;

#[model]
pub struct TopicTag {
    pub id: i64,
    pub topic_id: i64,
    pub name: String,

    #[belongs_to]
    pub topic: BelongsTo<Topic>,
}
