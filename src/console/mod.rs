mod inspire;
mod prune_media_images;
mod review_reports;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("media:prune").daily();
}
