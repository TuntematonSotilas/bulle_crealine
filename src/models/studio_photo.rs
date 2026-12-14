use serde::{Deserialize, Serialize};

/// How many photos the "Mon atelier" page may hold.
///
/// Lives here rather than beside the collection it bounds so that the admin page and
/// the server quote the same figure, as [`super::MAX_SERVICE_PHOTOS`] does.
pub const MAX_STUDIO_PHOTOS: usize = 20;

/// Longest caption accepted, in characters.
pub const MAX_CAPTION_CHARS: usize = 200;

/// One photo of the studio, as the browser sees it.
///
/// Carries a URL, never bytes: the image itself is served by
/// `GET /media/studio-photo/{id}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioPhotoView {
    /// Hex form of the Mongo `ObjectId`, which the edit and delete forms post back.
    pub id: String,
    /// Where to fetch it. No cache-busting stamp: editing a photo changes its
    /// caption and its position, never its bytes.
    pub url: String,
    /// Shown under the photo, and used as its alternative text.
    pub caption: String,
    /// Display order, smallest first.
    pub position: i32,
}

/// Trims a caption and checks it fits, or says what is wrong with it.
///
/// Shared by the upload and the edit, so both turn the same captions down.
pub fn clean_caption(caption: &str) -> Result<String, String> {
    let caption = caption.trim();

    if caption.is_empty() {
        return Err("Indiquez une légende.".to_owned());
    }
    if caption.chars().count() > MAX_CAPTION_CHARS {
        return Err(format!(
            "La légende ne peut pas dépasser {MAX_CAPTION_CHARS} caractères."
        ));
    }

    Ok(caption.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caption_is_trimmed() {
        assert_eq!(clean_caption("  The big table  ").as_deref(), Ok("The big table"));
    }

    #[test]
    fn a_blank_caption_is_refused() {
        assert!(clean_caption("   ").is_err());
    }

    /// Counted in characters, not bytes: an accented caption at the limit is fine.
    #[test]
    fn the_limit_counts_characters_not_bytes() {
        let at_limit = "é".repeat(MAX_CAPTION_CHARS);
        let over = "é".repeat(MAX_CAPTION_CHARS + 1);

        assert!(clean_caption(&at_limit).is_ok(), "a caption at the limit was refused");
        assert!(clean_caption(&over).is_err(), "a caption over the limit was accepted");
    }
}
