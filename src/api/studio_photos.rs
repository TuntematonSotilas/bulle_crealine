//! Server functions over the photos of the "Mon atelier" page.
//!
//! [`studio_photos`] is open to everyone: the page is public. The rest is admin
//! only. [`add_studio_photo`] reads a multipart stream, a photo being unable to
//! travel through the urlencoded body an `<ActionForm>` builds; it follows
//! [`crate::api::service_photos::add_service_photo`].

use leptos::prelude::*;
use leptos::server_fn::codec::{MultipartData, MultipartFormData};

use crate::models::StudioPhotoView;

/// Every photo of the studio, in display order.
#[server]
pub async fn studio_photos() -> Result<Vec<StudioPhotoView>, ServerFnError> {
    use crate::api::log_failure;
    use crate::db::studio_photo;
    use crate::models::MAX_STUDIO_PHOTOS;

    let photos = studio_photo::list()
        .await
        .map_err(|error| log_failure("listing the studio photos", error))?;

    Ok(photos
        .iter()
        // Capped on the way out as well as on the way in: the ceiling is a
        // read-then-write, so two uploads racing each other could overshoot it.
        .take(MAX_STUDIO_PHOTOS)
        .map(|photo| StudioPhotoView {
            id: photo.id.to_hex(),
            url: photo.photo_url(),
            caption: photo.caption.clone(),
            position: photo.position,
        })
        .collect())
}

/// Adds one photo to the studio page.
///
/// Reads three multipart fields: `caption`, `position` and `photo`.
#[server(input = MultipartFormData)]
pub async fn add_studio_photo(data: MultipartData) -> Result<(), ServerFnError> {
    use crate::api::log_failure;
    use crate::auth::require_admin;
    use crate::db::studio_photo;
    use crate::db::theme::detect_content_type;
    use crate::models::{MAX_PHOTO_BYTES, MAX_PHOTO_LABEL, MAX_STUDIO_PHOTOS, clean_caption};

    require_admin()?;

    let mut fields = data
        .into_inner()
        .ok_or_else(|| ServerFnError::new("Ce formulaire n'a pas pu être lu."))?;

    let mut caption = String::new();
    let mut position = String::new();
    let mut photo: Vec<u8> = Vec::new();

    while let Some(mut field) = fields
        .next_field()
        .await
        .map_err(|error| read_failure("reading the studio photo form", error))?
    {
        let field_name = field.name().unwrap_or_default().to_owned();

        match field_name.as_str() {
            "caption" => {
                caption = field
                    .text()
                    .await
                    .map_err(|error| read_failure("reading the caption field", error))?;
            }
            "position" => {
                position = field
                    .text()
                    .await
                    .map_err(|error| read_failure("reading the position field", error))?;
            }
            "photo" => {
                // Chunk by chunk, so an oversized upload is turned down as soon as
                // it crosses the line rather than after being buffered whole.
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|error| read_failure("reading a studio photo", error))?
                {
                    if photo.len() + chunk.len() > MAX_PHOTO_BYTES {
                        return Err(ServerFnError::new(format!(
                            "Cette photo est trop lourde : {MAX_PHOTO_LABEL} au maximum."
                        )));
                    }
                    photo.extend_from_slice(&chunk);
                }
            }
            _ => {}
        }
    }

    let caption = clean_caption(&caption).map_err(ServerFnError::new)?;
    // Blank means "at the end", which is what adding a photo usually wants.
    let position = if position.trim().is_empty() {
        None
    } else {
        Some(parse_position(&position)?)
    };

    if photo.is_empty() {
        return Err(ServerFnError::new("Choisissez une photo."));
    }

    let content_type = detect_content_type(&photo).ok_or_else(|| {
        ServerFnError::new("Ce fichier n'est pas une image (formats acceptés : PNG, JPEG, WebP).")
    })?;

    // Read-then-write: no index expresses "at most twenty", so the check lives
    // here, and the listing takes only the first twenty in case two uploads race.
    let held = studio_photo::list()
        .await
        .map_err(|error| log_failure("listing the studio photos", error))?;

    if held.len() >= MAX_STUDIO_PHOTOS {
        return Err(ServerFnError::new(format!(
            "L'atelier a déjà {MAX_STUDIO_PHOTOS} photos : supprimez-en une d'abord."
        )));
    }

    let position = position.unwrap_or_else(|| next_position(held.iter().map(|photo| photo.position)));

    studio_photo::insert(photo, content_type, &caption, position)
        .await
        .map(|_| ())
        .map_err(|error| log_failure("inserting a studio photo", error))
}

/// Changes a photo's caption and display order.
///
/// Plain form fields, so it posts through an `<ActionForm>`. The position arrives
/// as text, like every field of such a form, and is parsed here so that a blank
/// one is answered in words rather than by a deserialization error.
#[server]
pub async fn update_studio_photo(
    id: String,
    caption: String,
    position: String,
) -> Result<(), ServerFnError> {
    use crate::api::log_failure;
    use crate::auth::require_admin;
    use crate::db::{session, studio_photo};
    use crate::models::clean_caption;

    require_admin()?;

    let photo_id = session::parse_id(&id).map_err(|_| ServerFnError::new("Photo inconnue."))?;
    let caption = clean_caption(&caption).map_err(ServerFnError::new)?;
    let position = parse_position(&position)?;

    let found = studio_photo::update(photo_id, &caption, position)
        .await
        .map_err(|error| log_failure("updating a studio photo", error))?;

    if found {
        Ok(())
    } else {
        Err(ServerFnError::new("Cette photo n'existe plus."))
    }
}

/// Drops one photo.
#[server]
pub async fn delete_studio_photo(id: String) -> Result<(), ServerFnError> {
    use crate::api::log_failure;
    use crate::auth::require_admin;
    use crate::db::{session, studio_photo};

    require_admin()?;

    let photo_id = session::parse_id(&id).map_err(|_| ServerFnError::new("Photo inconnue."))?;

    studio_photo::delete(photo_id)
        .await
        .map_err(|error| log_failure("deleting a studio photo", error))
}

/// Reads the display order typed in the form: a whole number, zero or more.
#[cfg(feature = "ssr")]
fn parse_position(position: &str) -> Result<i32, ServerFnError> {
    position
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|position| *position >= 0)
        .ok_or_else(|| ServerFnError::new("L'ordre d'affichage doit être un nombre entier positif."))
}

/// The position that puts a new photo after every one already stored.
#[cfg(feature = "ssr")]
fn next_position(held: impl Iterator<Item = i32>) -> i32 {
    held.max().map_or(1, |last| last.saturating_add(1))
}

/// Reports a malformed multipart body without describing it to the visitor.
#[cfg(feature = "ssr")]
fn read_failure(context: &str, error: impl std::fmt::Display) -> ServerFnError {
    eprintln!("{context} failed: {error}");

    ServerFnError::new("Ce formulaire n'a pas pu être lu. Réessayez.")
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::{next_position, parse_position};

    #[test]
    fn a_photo_added_without_a_position_goes_last() {
        assert_eq!(next_position([3, 1, 7].into_iter()), 8);
    }

    #[test]
    fn the_first_photo_starts_at_one() {
        assert_eq!(next_position(std::iter::empty()), 1);
    }

    #[test]
    fn a_position_is_a_whole_number_of_zero_or_more() {
        assert_eq!(parse_position(" 3 ").ok(), Some(3));
        assert_eq!(parse_position("0").ok(), Some(0));
    }

    #[test]
    fn a_blank_negative_or_fractional_position_is_refused() {
        for typed in ["", "-1", "2.5", "abc"] {
            assert!(parse_position(typed).is_err(), "{typed:?} was accepted");
        }
    }
}
