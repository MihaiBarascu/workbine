pub mod contribution_revision;
pub mod experience_revision;
pub mod photos;
pub mod report_targets;
pub mod rich_text;
pub mod topic_discovery;
pub mod usernames;

pub fn field_error(field: impl Into<String>, message: impl Into<String>) -> laravel::Error {
    laravel::validation::InvalidInput::new().with(field, message).into()
}
