//! Generating the monthly newsletter, for the admin to paste into Gmail.
//!
//! Nothing is sent from here: the server gathers the month's sessions and the
//! consenting addresses, and builds the HTML. Sending stays in the admin's own
//! mailbox, which is where replies -- and unsubscribe requests -- arrive.

use leptos::prelude::*;

use crate::models::NewsletterDraft;

/// The newsletter for the current month (`"current"`), the next (`"next"`) or the
/// one after (`"after-next"`).
#[server]
pub async fn generate_newsletter(month: String) -> Result<NewsletterDraft, ServerFnError> {
    use crate::api::log_failure;
    use crate::api::sessions::with_booked_persons;
    use crate::auth::require_admin;
    use crate::db::{booking, session};
    use crate::models::newsletter::{month_window, newsletter_html, normalize_recipients};
    use crate::models::{NewsletterMonth, group_by_service_and_theme};

    require_admin()?;

    let month = NewsletterMonth::parse(&month)
        .ok_or_else(|| ServerFnError::new("Choisissez le mois en cours, le mois suivant ou celui d'après."))?;

    // Compared directly with the stored dates, which are French wall-clock times
    // tagged UTC (see `crate::db::datetime`): the window is a calendar month, and
    // an hour or two of offset at its edges moves nothing anyone schedules.
    let (start, end, month_label) = month_window(time::OffsetDateTime::now_utc(), month);

    let sessions = session::list_between(
        bson::DateTime::from_time_0_3(start),
        bson::DateTime::from_time_0_3(end),
    )
    .await
    .map_err(|error| log_failure("listing the sessions of a month", error))?;

    let session_count = sessions.len();
    let groups = group_by_service_and_theme(with_booked_persons(sessions).await?);

    // Only those who ticked the newsletter box when booking: the GDPR asks for
    // consent before a commercial email, and the form promised exactly that.
    let recipients = normalize_recipients(
        booking::newsletter_emails()
            .await
            .map_err(|error| log_failure("listing the newsletter addresses", error))?,
    );

    Ok(NewsletterDraft {
        html: newsletter_html(&month_label, &groups),
        month_label,
        recipients,
        session_count,
    })
}
