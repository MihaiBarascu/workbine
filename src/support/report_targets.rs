use crate::models::{Experience, Method, Topic};

pub enum ReportTarget {
    Topic(Topic),
    Method(Method),
    Experience(Experience),
}

pub async fn find(target_type: &str, id: i64, include_hidden: bool) -> laravel::Result<Option<ReportTarget>> {
    match target_type {
        "topic" => {
            let mut q = Topic::query().filter(Topic::id.eq(id));
            if !include_hidden {
                q = q.filter(Topic::hidden_at.is_null());
            }
            Ok(q.first().await?.map(ReportTarget::Topic))
        }
        "method" => {
            let mut q = Method::query().filter(Method::id.eq(id));
            if !include_hidden {
                q = q.filter(Method::hidden_at.is_null());
            }
            Ok(q.first().await?.map(ReportTarget::Method))
        }
        "experience" => {
            let mut q = Experience::query().filter(Experience::id.eq(id));
            if !include_hidden {
                q = q.filter(Experience::hidden_at.is_null());
            }
            Ok(q.first().await?.map(ReportTarget::Experience))
        }
        _ => Ok(None),
    }
}

pub async fn url(target: &ReportTarget) -> laravel::Result<String> {
    match target {
        ReportTarget::Topic(topic) => Ok(format!("/topics/{}", topic.slug)),
        ReportTarget::Method(method) => {
            let Some(topic) = Topic::find(method.topic_id).await? else {
                laravel::abort!(404);
            };
            Ok(format!("/topics/{}/methods/{}", topic.slug, method.id))
        }
        ReportTarget::Experience(exp) => {
            let Some(method) = Method::find(exp.method_id).await? else {
                laravel::abort!(404);
            };
            let Some(topic) = Topic::find(method.topic_id).await? else {
                laravel::abort!(404);
            };
            let preceding = Experience::query()
                .filter(
                    Experience::method_id.eq(method.id)
                        & Experience::hidden_at.is_null()
                        & Experience::outcome.eq(&exp.outcome)
                        & (Experience::updated_at.gt(exp.updated_at)
                            | (Experience::updated_at.eq(exp.updated_at) & Experience::id.gt(exp.id))),
                )
                .count()
                .await?;
            let page = (preceding / 10) + 1;
            let mut query = format!("outcome={}", exp.outcome);
            if page > 1 {
                query.push_str(&format!("&page={page}"));
            }
            Ok(format!(
                "/topics/{}/methods/{}?{query}#experience-{}",
                topic.slug, method.id, exp.id
            ))
        }
    }
}
