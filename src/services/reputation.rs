use laravel::db;
use serde::Serialize;

pub const VERSION: u32 = 1;
pub const SUPPORTER_LIMIT: i64 = 25;

#[derive(Clone, Debug, Serialize)]
pub struct ReputationSummary {
    pub score: i64,
    pub saves: i64,
    pub worked: i64,
    pub partly: i64,
    pub supporters: i64,
    pub limited_points: i64,
}

pub async fn for_member(member_id: i64) -> laravel::Result<ReputationSummary> {
    let limit = SUPPORTER_LIMIT;
    let row = db::query!(
        "SELECT
            COALESCE(SUM(CASE WHEN points > {limit} THEN {limit} ELSE points END), 0) AS score,
            COALESCE(SUM(saves), 0) AS saves,
            COALESCE(SUM(worked), 0) AS worked,
            COALESCE(SUM(partly), 0) AS partly,
            COUNT(*) AS supporters,
            COALESCE(SUM(points), 0) AS raw_points
        FROM (
            SELECT
                supporter_id,
                SUM(saves) AS saves,
                SUM(saves + outcome_points) AS points,
                SUM(CASE WHEN outcome_points = 5 THEN 1 ELSE 0 END) AS worked,
                SUM(CASE WHEN outcome_points = 2 THEN 1 ELSE 0 END) AS partly
            FROM (
                SELECT
                    supporter_id,
                    topic_id,
                    MAX(save_points) AS saves,
                    MAX(experience_points) AS outcome_points
                FROM (
                    SELECT
                        supporters.id AS supporter_id,
                        topics.id AS topic_id,
                        1 AS save_points,
                        0 AS experience_points
                    FROM saved_topics
                    INNER JOIN topics ON topics.id = saved_topics.topic_id
                    INNER JOIN users AS supporters ON supporters.id = saved_topics.user_id
                    WHERE topics.user_id = {member_id}
                      AND supporters.id <> {member_id}
                      AND supporters.email_verified_at IS NOT NULL
                      AND topics.hidden_at IS NULL
                    UNION ALL
                    SELECT
                        supporters.id AS supporter_id,
                        topics.id AS topic_id,
                        0 AS save_points,
                        CASE WHEN experiences.outcome = 'worked' THEN 5 ELSE 2 END AS experience_points
                    FROM experiences
                    INNER JOIN methods ON methods.id = experiences.method_id
                    INNER JOIN topics ON topics.id = methods.topic_id
                    INNER JOIN users AS supporters ON supporters.id = experiences.user_id
                    WHERE methods.user_id = {member_id}
                      AND supporters.id <> {member_id}
                      AND supporters.email_verified_at IS NOT NULL
                      AND topics.hidden_at IS NULL
                      AND methods.hidden_at IS NULL
                      AND experiences.hidden_at IS NULL
                      AND experiences.outcome IN ('worked', 'partly')
                ) AS signals
                GROUP BY supporter_id, topic_id
            ) AS topic_signals
            GROUP BY supporter_id
        ) AS supporter_signals"
    )
    .select_one()
    .await?;

    let Some(r) = row else {
        return Ok(ReputationSummary {
            score: 0,
            saves: 0,
            worked: 0,
            partly: 0,
            supporters: 0,
            limited_points: 0,
        });
    };

    let score: i64 = r.try_get("score").unwrap_or(0);
    let raw_points: i64 = r.try_get("raw_points").unwrap_or(0);

    Ok(ReputationSummary {
        score,
        saves: r.try_get("saves").unwrap_or(0),
        worked: r.try_get("worked").unwrap_or(0),
        partly: r.try_get("partly").unwrap_or(0),
        supporters: r.try_get("supporters").unwrap_or(0),
        limited_points: raw_points - score,
    })
}
