//! The monthly newsletter the admin generates, then pastes into Gmail.
//!
//! Everything here is pure, so it is tested without a database: which dates a
//! month covers, who the newsletter goes to, and the HTML itself.
//!
//! The HTML is built for an email client, not a browser: tables and inline styles
//! only, since Gmail strips `<style>` blocks, and every link absolute, since the
//! message is read far from this site.

use serde::{Deserialize, Serialize};
use time::{Date, Month, OffsetDateTime, Time};

use crate::models::{OWNER, SessionGroup, discounted_cents, euros, site_url};

/// French month names, indexed from January.
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// Which month the newsletter announces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewsletterMonth {
    Current,
    Next,
    /// The month after next, for announcing dates well ahead.
    AfterNext,
}

impl NewsletterMonth {
    /// The value the form posts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Next => "next",
            Self::AfterNext => "after-next",
        }
    }

    /// Reads the value the form posts.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "current" => Some(Self::Current),
            "next" => Some(Self::Next),
            "after-next" => Some(Self::AfterNext),
            _ => None,
        }
    }
}

/// What the admin page receives once a newsletter is generated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewsletterDraft {
    /// E.g. `janvier 2027`.
    pub month_label: String,
    /// Consenting addresses, lowercase, sorted, without duplicates.
    pub recipients: Vec<String>,
    /// The newsletter, ready to paste.
    pub html: String,
    /// How many sessions it announces.
    pub session_count: usize,
}

/// The dates a newsletter covers: from `start` included to `end` excluded, and
/// the month's name.
///
/// For the current month the window opens at `now` rather than on the 1st: a
/// session already past is not worth announcing.
pub fn month_window(now: OffsetDateTime, month: NewsletterMonth) -> (OffsetDateTime, OffsetDateTime, String) {
    let this_month = first_of(now.year(), now.month());
    let next_month = following(this_month);

    let (start, first, end) = match month {
        NewsletterMonth::Current => (now, this_month, next_month),
        NewsletterMonth::Next => (next_month, next_month, following(next_month)),
        NewsletterMonth::AfterNext => {
            let after_next = following(next_month);
            (after_next, after_next, following(after_next))
        }
    };

    (start, end, month_label(first))
}

/// E.g. `janvier 2027`.
pub fn month_label(date: OffsetDateTime) -> String {
    format!("{} {}", MONTHS[u8::from(date.month()) as usize - 1], date.year())
}

/// Midnight UTC on the 1st of a month.
fn first_of(year: i32, month: Month) -> OffsetDateTime {
    Date::from_calendar_date(year, month, 1)
        .expect("the 1st exists in every month")
        .with_time(Time::MIDNIGHT)
        .assume_utc()
}

/// The 1st of the month after the one `first` opens.
fn following(first: OffsetDateTime) -> OffsetDateTime {
    let year = if first.month() == Month::December { first.year() + 1 } else { first.year() };

    first_of(year, first.month().next())
}

/// Trims, lowercases, drops blanks and duplicates, and sorts.
///
/// Lowercased because an address is the same mailbox whatever its case, and one
/// person booking twice must not get the newsletter twice.
pub fn normalize_recipients(emails: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut recipients: Vec<String> = emails
        .into_iter()
        .map(|email| email.trim().to_lowercase())
        .filter(|email| !email.is_empty())
        .collect();

    recipients.sort();
    recipients.dedup();
    recipients
}

/// Escapes text for HTML: everything coming from the database goes through this.
pub fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }

    escaped
}

// Our theme colors, as hex: an email client knows nothing of the CSS variables.
const HEADING: &str = "#2E7D8C";
const PRIMARY: &str = "#2B809A";
const SECONDARY: &str = "#348376";
const PROMO: &str = "#BF4F34";
const TEXT: &str = "#3A3A3A";
const MUTED: &str = "#6B6B6B";
const GROUND: &str = "#E8F4F8";
const BORDER: &str = "#C7E1EA";
const FONT: &str = "Comfortaa, Verdana, Arial, sans-serif";

/// Width of a theme's photo, in pixels: a thumbnail beside its name.
const PHOTO_WIDTH: u32 = 140;

/// The newsletter announcing `groups`, the sessions of `month_label`.
pub fn newsletter_html(month_label: &str, groups: &[SessionGroup]) -> String {
    let month = escape_html(month_label);

    let body = if groups.is_empty() {
        format!(
            r#"<p style="margin:0 0 16px;font-size:15px;line-height:1.7;color:{TEXT}">Pas de séance programmée en {month} pour le moment. Les prochaines dates arrivent bientôt sur <a href="{site}" style="color:{PRIMARY}">le site</a>.</p>"#,
            site = site_url("/"),
        )
    } else {
        groups.iter().map(group_html).collect()
    };

    format!(
        r#"<div style="background:{GROUND};padding:24px 12px;font-family:{FONT};color:{TEXT}">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="max-width:600px;margin:0 auto;background:#FFFFFF;border:1px solid {BORDER};border-radius:16px">
<tr><td style="padding:28px 28px 8px;text-align:center">
<p style="margin:0;font-size:13px;font-weight:bold;letter-spacing:1px;text-transform:uppercase;color:{SECONDARY}">Ateliers créatifs bien-être</p>
<p style="margin:8px 0 0;font-family:Parisienne,'Brush Script MT',cursive;font-size:40px;line-height:1.2;color:{HEADING}">Bulle Créaline</p>
<h1 style="margin:16px 0 0;font-size:22px;color:{TEXT}">Les ateliers de {month}</h1>
</td></tr>
<tr><td style="padding:16px 28px 8px">
{body}
</td></tr>
<tr><td style="padding:20px 28px 28px;border-top:1px solid {BORDER};font-size:13px;line-height:1.7;color:{MUTED};text-align:center">
<p style="margin:0">{address}</p>
<p style="margin:4px 0 0"><a href="tel:{phone_link}" style="color:{PRIMARY}">{phone}</a> · <a href="mailto:{email}" style="color:{PRIMARY}">{email}</a></p>
<p style="margin:12px 0 0">Vous recevez cette newsletter parce que vous l'avez acceptée en réservant un atelier. Pour ne plus la recevoir, répondez simplement à cet e-mail.</p>
</td></tr>
</table>
</div>"#,
        address = escape_html(OWNER.address),
        phone = escape_html(OWNER.phone),
        phone_link = OWNER.phone_link().trim_start_matches("tel:"),
        email = escape_html(OWNER.email),
    )
}

/// One workshop and theme: its photo, its name and its dates of the month.
fn group_html(group: &SessionGroup) -> String {
    // A thumbnail beside the names rather than a picture across the whole width:
    // full width, each workshop took a screen of its own before its first date.
    // Fixed by its `width` attribute, which Gmail honours where it may drop CSS.
    let photo = if group.photo_url.is_empty() {
        String::new()
    } else {
        format!(
            r#"<td width="{PHOTO_WIDTH}" style="width:{PHOTO_WIDTH}px;padding:0 16px 0 0;vertical-align:top"><img src="{}" alt="{}" width="{PHOTO_WIDTH}" style="display:block;width:{PHOTO_WIDTH}px;max-width:{PHOTO_WIDTH}px;height:auto;border-radius:10px"></td>"#,
            escape_html(&site_url(&group.photo_url)),
            escape_html(&group.theme_name),
        )
    };

    let dates: String = group.sessions.iter().map(|session| {
        let price = if session.promo_percent > 0 {
            let discounted = discounted_cents(session.price, session.promo_percent) as f64 / 100.0;
            format!(
                r#"<s style="color:{MUTED}">{}</s> <strong style="color:{PROMO}">{} (-{} %)</strong>"#,
                euros(session.price),
                euros(discounted),
                session.promo_percent,
            )
        } else {
            euros(session.price)
        };

        let action = if session.is_full() {
            format!(r#"<span style="font-weight:bold;color:{MUTED}">Complet</span>"#)
        } else {
            let link = site_url(&format!(
                "/booking/{}?session={}",
                session.service_slug, session.id
            ));
            format!(
                r#"<a href="{}" style="display:inline-block;padding:8px 18px;border-radius:999px;background:{PRIMARY};color:#FFFFFF;font-weight:bold;text-decoration:none">Réserver</a>"#,
                escape_html(&link),
            )
        };

        format!(
            r#"<tr><td style="padding:8px 0;border-top:1px solid {BORDER};font-size:14px;line-height:1.6">{date}<br><span style="color:{MUTED}">{price}</span></td><td style="padding:8px 0 8px 12px;border-top:1px solid {BORDER};text-align:right;white-space:nowrap">{action}</td></tr>"#,
            date = escape_html(&session.date_label),
        )
    }).collect();

    format!(
        r#"<div style="margin:0 0 28px">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="margin:0 0 10px"><tr>{photo}<td style="vertical-align:middle">
<p style="margin:0;font-size:12px;font-weight:bold;text-transform:uppercase;letter-spacing:1px;color:{SECONDARY}">{service}</p>
<h2 style="margin:4px 0 0;font-size:19px;color:{HEADING}">{theme}</h2>
</td></tr></table>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0">{dates}</table>
</div>"#,
        service = escape_html(&group.service_label),
        theme = escape_html(&group.theme_name),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{SessionView, group_by_service_and_theme};

    /// A UTC instant, the way the tests below name them.
    fn at(year: i32, month: u8, day: u8, hour: u8) -> OffsetDateTime {
        Date::from_calendar_date(year, Month::try_from(month).expect("a valid month"), day)
            .expect("a valid date")
            .with_hms(hour, 0, 0)
            .expect("a valid time")
            .assume_utc()
    }

    fn session(id: &str, theme: &str, booked: u32, promo: u32) -> SessionView {
        SessionView {
            id: id.to_owned(),
            service_slug: "aperos-creatifs".to_owned(),
            service_label: "Apéros créatifs".to_owned(),
            service_description: String::new(),
            service_path: "/services/aperos-creatifs".to_owned(),
            date_label: "vendredi 8 janvier 2027 à 19h00".to_owned(),
            date_input: "2027-01-08T19:00".to_owned(),
            theme_id: format!("theme-{theme}"),
            theme_name: theme.to_owned(),
            photo_url: "/media/theme/abc?v=1".to_owned(),
            price: 40.0,
            promo_percent: promo,
            max_persons: 6,
            booked_persons: booked,
            min_persons: 1,
        }
    }

    #[test]
    fn the_next_month_runs_from_its_first_to_the_following_first() {
        let (start, end, label) = month_window(at(2026, 12, 14, 10), NewsletterMonth::Next);

        assert_eq!(start, at(2027, 1, 1, 0));
        assert_eq!(end, at(2027, 2, 1, 0));
        assert_eq!(label, "janvier 2027");
    }

    #[test]
    fn december_rolls_over_into_the_next_year() {
        let (_, end, label) = month_window(at(2026, 12, 14, 10), NewsletterMonth::Current);

        assert_eq!(end, at(2027, 1, 1, 0));
        assert_eq!(label, "décembre 2026");
    }

    /// A session already past is not worth announcing.
    #[test]
    fn the_current_month_starts_now() {
        let now = at(2026, 12, 14, 10);
        let (start, _, _) = month_window(now, NewsletterMonth::Current);

        assert_eq!(start, now);
    }

    /// Two months ahead of December is February, across the year boundary.
    #[test]
    fn the_month_after_next_runs_from_its_first_to_the_following_first() {
        let (start, end, label) = month_window(at(2026, 12, 14, 10), NewsletterMonth::AfterNext);

        assert_eq!(start, at(2027, 2, 1, 0));
        assert_eq!(end, at(2027, 3, 1, 0));
        assert_eq!(label, "février 2027");
    }

    #[test]
    fn only_the_three_posted_values_name_a_month() {
        assert_eq!(NewsletterMonth::parse("current"), Some(NewsletterMonth::Current));
        assert_eq!(NewsletterMonth::parse("next"), Some(NewsletterMonth::Next));
        assert_eq!(NewsletterMonth::parse("after-next"), Some(NewsletterMonth::AfterNext));
        assert_eq!(NewsletterMonth::parse("previous"), None);
    }

    #[test]
    fn recipients_are_deduplicated_lowercased_and_blank_free() {
        let recipients = normalize_recipients(vec![
            " Anne@Example.com ".to_owned(),
            "anne@example.com".to_owned(),
            String::new(),
            "bob@example.com".to_owned(),
        ]);

        assert_eq!(recipients, ["anne@example.com", "bob@example.com"]);
    }

    /// Labels and themes are typed in the admin: they must never become markup.
    #[test]
    fn text_from_the_database_is_escaped() {
        let groups = group_by_service_and_theme(vec![session("s1", "<b>Bold</b> & co", 0, 0)]);
        let html = newsletter_html("janvier 2027", &groups);

        assert!(html.contains("&lt;b&gt;Bold&lt;/b&gt; &amp; co"), "{html}");
        assert!(!html.contains("<b>Bold</b>"), "{html}");
    }

    /// The message is read far from the site, so every link has to carry it.
    #[test]
    fn links_and_photos_are_absolute() {
        let groups = group_by_service_and_theme(vec![session("s1", "Mosaic", 0, 0)]);
        let html = newsletter_html("janvier 2027", &groups);

        assert!(html.contains(&site_url("/booking/aperos-creatifs?session=s1")), "{html}");
        assert!(html.contains(&site_url("/media/theme/abc?v=1")), "{html}");
        assert!(!html.contains(r#"href="/"#), "a relative link: {html}");
        assert!(!html.contains(r#"src="/"#), "a relative image: {html}");
    }

    /// A full date says so rather than offering a booking that would be refused.
    #[test]
    fn a_full_date_offers_no_booking() {
        let groups = group_by_service_and_theme(vec![session("s1", "Mosaic", 6, 0)]);
        let html = newsletter_html("janvier 2027", &groups);

        assert!(html.contains("Complet"), "{html}");
        assert!(!html.contains("session=s1"), "{html}");
    }

    #[test]
    fn a_discount_shows_both_prices() {
        let groups = group_by_service_and_theme(vec![session("s1", "Mosaic", 0, 25)]);
        let html = newsletter_html("janvier 2027", &groups);

        assert!(html.contains("40 €"), "no original price: {html}");
        assert!(html.contains("30 €"), "no discounted price: {html}");
    }

    #[test]
    fn an_empty_month_says_so() {
        let html = newsletter_html("janvier 2027", &[]);

        assert!(html.contains("Pas de séance programmée en janvier 2027"), "{html}");
    }

    /// The booking form promised the newsletter could be left at any time.
    #[test]
    fn the_newsletter_says_how_to_unsubscribe() {
        let html = newsletter_html("janvier 2027", &[]);

        assert!(html.contains("Pour ne plus la recevoir"), "{html}");
        assert!(html.contains(&format!("mailto:{}", OWNER.email)), "{html}");
    }

    /// The photo is a thumbnail, not a picture across the whole message.
    #[test]
    fn the_photo_is_a_thumbnail() {
        let groups = group_by_service_and_theme(vec![session("s1", "Mosaic", 0, 0)]);
        let html = newsletter_html("janvier 2027", &groups);

        assert!(html.contains(&format!(r#"width="{PHOTO_WIDTH}""#)), "{html}");
        assert!(!html.contains("width:100%;max-width:544px"), "{html}");
    }
}
