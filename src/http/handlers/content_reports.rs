use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;

use crate::config::workbine::WorkbineConfig;
use crate::models::{ContentReport, Method, User};
use crate::support::field_error;
use crate::support::report_targets::{self, ReportTarget};

pub async fn create(Params((target_type, id)): Params<(String, i64)>) -> laravel::Result<Page> {
    if !laravel::config().section::<WorkbineConfig>().reports_enabled {
        laravel::abort!(404);
    }
    let Some(target) = report_targets::find(&target_type, id, false).await? else {
        laravel::abort!(404);
    };
    let title = match &target {
        ReportTarget::Topic(t) => t.title.clone(),
        ReportTarget::Method(m) => m.title.clone(),
        ReportTarget::Experience(e) => {
            let m_title = Method::find(e.method_id).await?.map(|m| m.title).unwrap_or_default();
            format!("Experience on {m_title}")
        }
    };
    let url = report_targets::url(&target).await?;

    Ok(inertia::render(
        "reports/create",
        props! {
            target => serde_json::json!({
                "type": target_type,
                "id": id,
                "title": title,
                "url": url,
            }),
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((target_type, id)): Params<(String, i64)>,
    request: Request,
) -> laravel::Result<Redirect> {
    if !laravel::config().section::<WorkbineConfig>().reports_enabled {
        laravel::abort!(404);
    }
    let Some(target) = report_targets::find(&target_type, id, false).await? else {
        laravel::abort!(404);
    };

    let payload: serde_json::Value = request.parse()?;
    let reason = payload.get("reason").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !matches!(reason.as_str(), "spam" | "harassment" | "unsafe" | "privacy" | "other") {
        return Err(field_error("reason", "Please select a valid reason."));
    }

    let details = payload
        .get("details")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if reason == "other" && details.is_none() {
        return Err(field_error("details", "Please provide details for your report."));
    }
    if let Some(ref d) = details
        && d.chars().count() > 2000
    {
        return Err(field_error("details", "Details must be at most 2000 characters."));
    }

    let exists = ContentReport::query()
        .filter(
            ContentReport::user_id.eq(user.id)
                & ContentReport::target_type.eq(&target_type)
                & ContentReport::target_id.eq(id),
        )
        .exists()
        .await?;

    if !exists {
        create!(ContentReport {
            user_id: user.id,
            target_type,
            target_id: id,
            reason,
            details,
        })
        .await?;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Report received. Thank you for flagging it." }),
    )?;

    Ok(Redirect::to(report_targets::url(&target).await?))
}
