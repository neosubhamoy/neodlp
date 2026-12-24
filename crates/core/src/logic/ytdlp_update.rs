//! What to tell the user about a yt-dlp update.

use crate::tools::ytdlp::UpdateOutcome;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    /// Only a success counts as the day's update check.
    pub success: bool,
    pub title: &'static str,
    pub description: &'static str,
}

impl UpdateReport {
    pub fn new(outcome: &UpdateOutcome) -> Self {
        let (success, title, description) = match outcome {
            UpdateOutcome::Updated { .. } => {
                (true, "Update successful", "yt-dlp has been updated successfully.")
            }
            UpdateOutcome::Failed { .. } => (false, "Update failed", "Failed to update yt-dlp."),
            UpdateOutcome::Error { .. } => {
                (false, "Update failed", "An error occurred while updating yt-dlp.")
            }
        };
        Self { success, title, description }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_successful_update_is_celebrated_and_recorded() {
        for elevated in [false, true] {
            assert_eq!(UpdateReport::new(&UpdateOutcome::Updated { elevated }), UpdateReport {
                success: true,
                title: "Update successful",
                description: "yt-dlp has been updated successfully.",
            });
        }
    }

    #[test]
    fn a_failed_update_and_one_that_never_ran_read_differently() {
        let failed = UpdateReport::new(&UpdateOutcome::Failed { message: "denied".into() });
        assert_eq!((failed.success, failed.title, failed.description), (false, "Update failed", "Failed to update yt-dlp."));
        let error = UpdateReport::new(&UpdateOutcome::Error { message: "gone".into() });
        assert_eq!(
            (error.success, error.title, error.description),
            (false, "Update failed", "An error occurred while updating yt-dlp.")
        );
    }
}
