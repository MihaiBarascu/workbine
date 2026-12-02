use laravel::auth::policy;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Experience, MediaImage, MethodUpdate as MethodUpdateModel, Topic, User};

#[model]
pub struct Method {
    pub id: i64,
    pub topic_id: i64,
    pub user_id: i64,
    pub title: String,
    pub body: String,
    pub body_document: Option<Value>,
    pub source_url: Option<String>,
    pub protected_at: Option<Timestamp>,
    pub hidden_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub topic: BelongsTo<Topic>,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub updates: HasMany<MethodUpdateModel>,
    #[has_many]
    pub experiences: HasMany<Experience>,
    #[has_many(foreign_key = "gallery_method_id")]
    pub photos: HasMany<MediaImage>,
}

pub struct MethodPolicy;

#[policy]
impl MethodPolicy {
    pub fn update(user: &User, method: &Method) -> bool {
        user.id == method.user_id
    }
}

#[factory(Method)]
pub struct MethodFactory;

impl MethodFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Method> {
        create!(Method {
            topic: Topic::factory(),
            user: User::factory(),
            title: fake.sentence(),
            body: fake.paragraph(),
        })
    }
}
