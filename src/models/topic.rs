use laravel::auth::policy;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Method, SavedTopic, TopicLike, TopicTag, User};

#[model(route_key = "slug")]
pub struct Topic {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    pub slug: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub hidden_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub methods: HasMany<Method>,
    #[has_many]
    pub saves: HasMany<SavedTopic>,
    #[has_many]
    pub tags: HasMany<TopicTag>,
    #[has_many]
    pub likes: HasMany<TopicLike>,
}

pub struct TopicPolicy;

#[policy]
impl TopicPolicy {
    pub fn update(user: &User, topic: &Topic) -> bool {
        user.id == topic.user_id
    }
}

#[factory(Topic)]
pub struct TopicFactory;

impl TopicFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Topic> {
        let title = fake.sentence();
        let slug = fake.unique().slug();
        create!(Topic {
            user: User::factory(),
            title,
            slug,
        })
    }
}
