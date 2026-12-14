//! The `studio_photos` collection: the pictures shown on the "Mon atelier" page.
//!
//! One document per photo, for the reason given in [`crate::db::service_photo`]:
//! a handful of images would not fit under Mongo's document ceiling together.
//!
//! # Bytes written once
//!
//! The caption and the position are edited in place; the bytes never are -- there
//! is no "replace this photo", only delete and add. That is what lets
//! [`StudioPhotoSummaryDoc::photo_url`] carry no cache-busting stamp.

use bson::oid::ObjectId;
use bson::spec::BinarySubtype;
use bson::{Binary, DateTime, doc};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};

use crate::db::{DbError, studio_photos};

/// One photo of the studio, bytes included.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioPhotoDoc {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<ObjectId>,
    pub photo: Binary,
    /// Sniffed from the bytes by [`crate::db::theme::detect_content_type`].
    pub content_type: String,
    pub caption: String,
    /// Display order, smallest first.
    pub position: i32,
    /// Breaks ties between photos sharing a position.
    pub uploaded_at: DateTime,
}

/// A photo document without its bytes, which is what every listing reads.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioPhotoSummaryDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub caption: String,
    pub position: i32,
    pub uploaded_at: DateTime,
}

impl StudioPhotoSummaryDoc {
    /// Where [`crate::media::studio_photo`] serves this image.
    ///
    /// No stamp: editing a photo never touches its bytes, and an `ObjectId` is
    /// never reused, so the route's year-long `immutable` header stays truthful.
    pub fn photo_url(&self) -> String {
        format!("/media/studio-photo/{}", self.id.to_hex())
    }
}

/// Every photo, in display order, without the bytes.
///
/// `uploaded_at` then `_id` break ties, so two photos sharing a position do not
/// swap places between two loads of the page.
pub async fn list() -> Result<Vec<StudioPhotoSummaryDoc>, DbError> {
    let found = studio_photos()?
        .clone_with_type::<StudioPhotoSummaryDoc>()
        .find(doc! {})
        .projection(doc! { "photo": 0 })
        .sort(doc! { "position": 1, "uploaded_at": 1, "_id": 1 })
        .await?
        .try_collect()
        .await?;

    Ok(found)
}

/// The bytes of one photo, and how to serve them.
pub async fn photo(id: ObjectId) -> Result<Option<(Vec<u8>, String)>, DbError> {
    let found = studio_photos()?.find_one(doc! { "_id": id }).await?;

    Ok(found.map(|found| (found.photo.bytes, found.content_type)))
}

pub async fn insert(
    photo: Vec<u8>,
    content_type: &str,
    caption: &str,
    position: i32,
) -> Result<ObjectId, DbError> {
    let document = StudioPhotoDoc {
        id: None,
        photo: Binary { subtype: BinarySubtype::Generic, bytes: photo },
        content_type: content_type.to_owned(),
        caption: caption.to_owned(),
        position,
        uploaded_at: DateTime::now(),
    };

    let inserted = studio_photos()?.insert_one(&document).await?;
    inserted.inserted_id.as_object_id().ok_or(DbError::MalformedId)
}

/// Changes what is said about a photo and where it stands, never the photo itself.
///
/// Returns whether a photo carried that id.
pub async fn update(id: ObjectId, caption: &str, position: i32) -> Result<bool, DbError> {
    let result = studio_photos()?
        .update_one(
            doc! { "_id": id },
            doc! { "$set": { "caption": caption, "position": position } },
        )
        .await?;

    Ok(result.matched_count > 0)
}

pub async fn delete(id: ObjectId) -> Result<(), DbError> {
    studio_photos()?.delete_one(doc! { "_id": id }).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The route serves these with a year-long `immutable` header, which is only
    /// truthful while the bytes behind an id cannot change.
    #[test]
    fn the_url_carries_no_cache_busting_stamp() {
        let summary = StudioPhotoSummaryDoc {
            id: ObjectId::parse_str("651d1f0a0000000000000003").expect("a valid id"),
            caption: "The big table".to_owned(),
            position: 1,
            uploaded_at: DateTime::now(),
        };

        assert_eq!(summary.photo_url(), "/media/studio-photo/651d1f0a0000000000000003");
    }

    /// A listing projects the bytes away, so the summary must read a full document
    /// without them.
    #[test]
    fn a_summary_reads_a_document_without_its_bytes() {
        let stored = doc! {
            "_id": ObjectId::parse_str("651d1f0a0000000000000003").expect("a valid id"),
            "content_type": "image/png",
            "caption": "The big table",
            "position": 2,
            "uploaded_at": DateTime::now(),
        };

        let read: StudioPhotoSummaryDoc =
            bson::from_document(stored).expect("a summary should read without bytes");

        assert_eq!(read.caption, "The big table");
        assert_eq!(read.position, 2);
    }
}
