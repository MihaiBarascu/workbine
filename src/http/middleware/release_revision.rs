use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::config::workbine::WorkbineConfig;

#[middleware]
pub async fn add_release_revision(request: Request, next: Next) -> Response {
    let is_up = request.path() == "/up";
    let mut response = next.run(request).await;

    if is_up
        && let Some(rev) = laravel::config().section::<WorkbineConfig>().revision.as_deref()
        && !rev.is_empty()
        && let Ok(val) = rev.parse()
    {
        response.headers_mut().insert("x-workbine-revision", val);
    }

    response
}
