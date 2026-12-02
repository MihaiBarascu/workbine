use laravel::console::{Console, command};
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::ContentReport;
use crate::services::image_uploads;
use crate::support::report_targets::{self, ReportTarget};

#[command("moderation:prune")]
pub async fn moderation_prune(console: &mut Console) -> laravel::Result<()> {
    let cutoff = laravel::now().timestamp() - (30 * 24).hours();
    let count = db::query!("DELETE FROM moderation_reviews WHERE created_at <= {cutoff}")
        .delete()
        .await?;
    console.info(format!("Expired moderation records removed: {count}"));
    Ok(())
}

#[command("reports:review")]
pub async fn review_reports(
    console: &mut Console,
    id: Option<i64>,
    #[arg(long)] action: Option<String>,
    #[arg(long)] note: Option<String>,
    #[arg(long)] delete_images: bool,
) -> laravel::Result<()> {
    let Some(report_id) = id else {
        if action.is_some() {
            console.error("Choose a report ID before taking action.");
            return Ok(());
        }
        let reports = ContentReport::query()
            .filter(ContentReport::status.eq("open"))
            .order_by(ContentReport::id.asc())
            .limit(50)
            .get()
            .await?;
        for r in reports {
            console.line(format!(
                "#{} | {} | {} | {}",
                r.id, r.target_type, r.target_id, r.reason
            ));
        }
        return Ok(());
    };

    let Some(mut report) = ContentReport::find(report_id).await? else {
        console.error("Report not found.");
        return Ok(());
    };
    let target = report_targets::find(&report.target_type, report.target_id, true).await?;

    let Some(action_str) = action else {
        let photos = match &target {
            Some(_) => image_uploads::contribution_images(&report.target_type, report.target_id)
                .await?
                .len(),
            None => 0,
        };
        let payload = serde_json::json!({
            "report": {
                "id": report.id,
                "target_type": report.target_type,
                "target_id": report.target_id,
                "reason": report.reason,
                "details": report.details,
                "status": report.status,
                "review_note": report.review_note,
            },
            "photos": photos,
        });
        console.line(serde_json::to_string_pretty(&payload).unwrap_or_default());
        return Ok(());
    };

    let note_str = note.unwrap_or_default().trim().to_string();
    if !matches!(action_str.as_str(), "hide" | "dismiss")
        || note_str.chars().count() < 3
        || note_str.chars().count() > 2000
    {
        console.error("Use --action=hide or --action=dismiss and a --note of 3 to 2000 characters.");
        return Ok(());
    }
    if delete_images && action_str != "hide" {
        console.error("--delete-images only applies to --action=hide.");
        return Ok(());
    }
    if action_str == "hide" && target.is_none() {
        console.error("Content no longer exists. Dismiss the report with an explanation.");
        return Ok(());
    }

    let now_ts = laravel::now().timestamp();
    if action_str == "hide"
        && let Some(ref t) = target
    {
        let tid = match t {
            ReportTarget::Topic(x) => x.id,
            ReportTarget::Method(x) => x.id,
            ReportTarget::Experience(x) => x.id,
        };
        match report.target_type.as_str() {
            "topic" => {
                db::query!("UPDATE topics SET hidden_at = {now_ts} WHERE id = {tid}")
                    .update()
                    .await?;
            }
            "method" => {
                db::query!("UPDATE methods SET hidden_at = {now_ts} WHERE id = {tid}")
                    .update()
                    .await?;
            }
            "experience" => {
                db::query!("UPDATE experiences SET hidden_at = {now_ts} WHERE id = {tid}")
                    .update()
                    .await?;
            }
            _ => {}
        }
    }

    let new_status = if action_str == "hide" { "hidden" } else { "dismissed" };
    update!(report {
        status: new_status.to_string(),
        review_note: Some(note_str),
        reviewed_at: Some(now_ts),
    })
    .await?;

    console.info("Decision saved. Hidden content and its history are retained.");
    if action_str == "hide" && delete_images {
        let (deleted, failed) =
            image_uploads::delete_contribution_images(&report.target_type, report.target_id).await?;
        console.info(format!(
            "Photos deleted: {deleted}. Left for the nightly media cleanup: {failed}."
        ));
    }

    Ok(())
}
