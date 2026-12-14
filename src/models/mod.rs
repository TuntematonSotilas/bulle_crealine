//! Types shared by the server and the browser.
//!
//! Nothing here depends on Mongo: dates and prices arrive already formatted, so
//! the WASM bundle carries no date, timezone or BSON code. The documents actually
//! stored live in [`crate::db`].

pub mod booking;
pub mod catalogue;
pub mod newsletter;
pub mod service;
pub mod service_pdf;
pub mod service_photo;
pub mod session;
pub mod studio;
pub mod studio_photo;
pub mod theme;

pub use booking::{
    BookingContact, BookingProblem, BookingRequest, BookingView, MAX_PERSONS_PER_BOOKING,
    is_french_phone, phone_key,
};
pub use catalogue::{PhotoView, ServicePictures};
pub use newsletter::{NewsletterDraft, NewsletterMonth};
pub use service::{
    SERVICE_ICONS, ServiceView, icon_label, is_valid_slug,
    section_prefix, section_title, slugify,
};
pub use service_pdf::{MAX_PDF_BYTES, MAX_PDF_LABEL, ServicePdfLink, is_pdf};
pub use service_photo::{MAX_SERVICE_PHOTOS, ServicePhotoView};
pub use session::{
    BookingOffer, HOME_CARD_DATES, HOME_CARDS, HOME_CARDS_MAX, SESSIONS_PER_CARD, SessionGroup,
    SessionView, ThemeSessions, UpcomingPage, MAX_PROMO_PERCENT, discounted_cents, euros, group_by_service_and_theme,
    group_by_theme,
};
pub use studio::{ALIAS_HOSTS, APP_HOST, DATA_HOST, Host, OWNER, SITE_ORIGIN, Studio, site_url};
pub use studio_photo::{MAX_CAPTION_CHARS, MAX_STUDIO_PHOTOS, StudioPhotoView, clean_caption};
pub use theme::{AffectedSession, MAX_PHOTO_BYTES, MAX_PHOTO_LABEL, ThemeView};
