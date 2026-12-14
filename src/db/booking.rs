//! The `bookings` collection: the reservations visitors made.

use std::collections::HashMap;

use bson::oid::ObjectId;
use bson::{DateTime, doc};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};

use crate::db::{DbError, bookings};
use crate::models::BookingContact;

/// A booking document.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BookingDoc {
    #[serde(rename = "_id", skip_serializing_if = "Option::is_none")]
    pub id: Option<ObjectId>,
    /// The session booked. Kept even if that session is later deleted.
    pub session_id: ObjectId,
    /// Slug of the kind of workshop, copied from the session so a booking stays
    /// readable on its own.
    ///
    /// A plain string, and still under this name: that is what every booking taken
    /// while workshops were an enum already holds.
    pub service_type: String,
    pub name: String,
    /// Lowercased. Required on new bookings; may be empty on those taken while
    /// it was optional.
    pub email: String,
    /// As the visitor typed it, which is what the admin reads and dials.
    pub phone: String,
    /// [`crate::models::phone_key`] of the number above: the half of the unique
    /// index that rules out booking one session twice.
    ///
    /// Defaulted because documents written while the address held that role carry
    /// no such field; startup backfills them.
    #[serde(default)]
    pub phone_key: String,
    pub persons: u32,
    /// Note left by the visitor.
    pub comment: String,
    /// Note kept by the admin; the only field the admin area edits.
    pub admin_comment: String,
    /// Whether the visitor agreed to receive the newsletter at [`Self::email`].
    ///
    /// Defaulted to `false` because documents written before the box existed
    /// carry no such field, and no consent was asked for them.
    #[serde(default)]
    pub newsletter_consent: bool,
    /// When that consent was given, kept as proof of it (GDPR article 7.1).
    /// `None` whenever [`Self::newsletter_consent`] is `false`.
    #[serde(default)]
    pub newsletter_consent_at: Option<DateTime>,
    pub created_at: DateTime,
    /// Whether the admin removed this booking. Deleting is logical: the document
    /// stays, but it drops out of the capacity count and of the contacts to warn.
    ///
    /// Defaulted because documents written before soft deletion existed carry no
    /// such field, and a missing bool would otherwise fail to deserialize.
    #[serde(default)]
    pub is_deleted: bool,
    /// Why the admin removed it. Required at deletion, empty while active.
    #[serde(default)]
    pub deletion_comment: String,
}

/// Matches the bookings that still count.
///
/// `$ne` rather than `false` so the documents predating the field are treated as
/// active, exactly as [`BookingDoc::is_deleted`]'s default does on read.
fn active() -> bson::Document {
    doc! { "is_deleted": { "$ne": true } }
}

impl BookingDoc {
    /// Reduces the booking to the contact details shown in the admin warning.
    pub fn to_contact(&self) -> BookingContact {
        BookingContact {
            name: self.name.clone(),
            email: self.email.clone(),
            phone: self.phone.clone(),
            persons: self.persons,
        }
    }
}

/// How many people are booked on one session.
pub async fn booked_persons(session_id: ObjectId) -> Result<u32, DbError> {
    Ok(booked_persons_by_session(vec![session_id])
        .await?
        .get(&session_id)
        .copied()
        .unwrap_or(0))
}

/// How many people are booked on each of the given sessions.
///
/// Summed by the server in one round trip, so listing sessions does not fire one
/// query per row.
pub async fn booked_persons_by_session(
    session_ids: Vec<ObjectId>,
) -> Result<HashMap<ObjectId, u32>, DbError> {
    if session_ids.is_empty() {
        return Ok(HashMap::new());
    }

    // Deleted bookings free their seats, so they are filtered out here rather
    // than subtracted afterwards.
    let pipeline = vec![
        doc! { "$match": {
            "session_id": { "$in": session_ids },
            "is_deleted": { "$ne": true },
        } },
        doc! { "$group": { "_id": "$session_id", "persons": { "$sum": "$persons" } } },
    ];

    let groups: Vec<bson::Document> = bookings()?
        .aggregate(pipeline)
        .await?
        .try_collect()
        .await?;

    let mut totals = HashMap::new();
    for group in groups {
        let Ok(session_id) = group.get_object_id("_id") else {
            continue;
        };

        // `$sum` hands back an Int32 or an Int64 depending on what it added up.
        let persons = group
            .get_i32("persons")
            .map(i64::from)
            .or_else(|_| group.get_i64("persons"))
            .unwrap_or(0);

        totals.insert(session_id, persons.clamp(0, i64::from(u32::MAX)) as u32);
    }

    Ok(totals)
}

/// Stores a booking.
///
/// Returns [`DbError::Duplicate`] when this address already booked this session,
/// which the unique index decides rather than a prior read.
pub async fn insert(booking: &BookingDoc) -> Result<ObjectId, DbError> {
    let inserted = bookings()?.insert_one(booking).await?;

    inserted
        .inserted_id
        .as_object_id()
        .ok_or(DbError::MalformedId)
}

/// Live bookings on one session, oldest first.
///
/// Feeds the warning shown before a session is changed or dropped, so a deleted
/// booking is left out: there is nobody left to warn.
pub async fn list_for_session(session_id: ObjectId) -> Result<Vec<BookingDoc>, DbError> {
    let mut filter = active();
    filter.insert("session_id", session_id);

    let found = bookings()?
        .find(filter)
        .sort(doc! { "created_at": 1 })
        .await?
        .try_collect()
        .await?;

    Ok(found)
}

/// The address of every booking whose author agreed to the newsletter, as stored:
/// [`crate::models::newsletter::normalize_recipients`] tidies them.
///
/// Deleted bookings included: the consent was given to the newsletter, not to the
/// session, so cancelling a booking does not withdraw it. A visitor who asks to be
/// forgotten has their booking purged, which removes the address altogether.
pub async fn newsletter_emails() -> Result<Vec<String>, DbError> {
    /// Just the address, so the read carries nothing else.
    #[derive(Deserialize)]
    struct EmailOnly {
        #[serde(default)]
        email: String,
    }

    let found: Vec<EmailOnly> = bookings()?
        .clone_with_type::<EmailOnly>()
        .find(doc! {
            "newsletter_consent": true,
            "email": { "$nin": [null, ""] },
        })
        .projection(doc! { "_id": 0, "email": 1 })
        .await?
        .try_collect()
        .await?;

    Ok(found.into_iter().map(|row| row.email).collect())
}

/// Every booking, deleted ones included, newest first.
///
/// The admin listing shows both, split into two tables, so the split happens
/// once the documents are read rather than over two queries.
pub async fn list_all() -> Result<Vec<BookingDoc>, DbError> {
    let found = bookings()?
        .find(doc! {})
        .sort(doc! { "created_at": -1 })
        .await?
        .try_collect()
        .await?;

    Ok(found)
}

/// Replaces the admin's note on a booking.
pub async fn set_admin_comment(id: ObjectId, comment: &str) -> Result<(), DbError> {
    bookings()?
        .update_one(
            doc! { "_id": id },
            doc! { "$set": { "admin_comment": comment } },
        )
        .await?;

    Ok(())
}

/// Marks a booking as deleted, recording why.
///
/// Returns `false` when no booking carries that id, so the caller can tell a
/// stale form apart from a deletion that landed.
pub async fn soft_delete(id: ObjectId, reason: &str) -> Result<bool, DbError> {
    let outcome = bookings()?
        .update_one(
            doc! { "_id": id },
            doc! { "$set": { "is_deleted": true, "deletion_comment": reason } },
        )
        .await?;

    Ok(outcome.matched_count > 0)
}

/// Erases an archived booking for good.
///
/// The filter carries `is_deleted` as well as the id, which is the whole safeguard:
/// the only route to erasure runs through the archive, where the admin has already
/// said why the booking was removed. A live booking cannot be erased by a stale form,
/// by a mistyped id, or by a request that never went through the page -- and the
/// check sits here rather than in a prior read, so there is no window between the two
/// in which the booking could be restored.
///
/// Returns `false` when no archived booking carries that id, whether it is live,
/// unknown, or already erased: all three mean the same thing to the caller, which is
/// that nothing was erased.
pub async fn hard_delete(id: ObjectId) -> Result<bool, DbError> {
    let outcome = bookings()?.delete_one(archived(id)).await?;

    Ok(outcome.deleted_count > 0)
}

/// Matches one booking, and only while it sits in the archive.
///
/// A function of its own so the safeguard can be asserted: it is one word away from
/// matching every booking, and the test that would catch that cannot run the query.
fn archived(id: ObjectId) -> bson::Document {
    doc! { "_id": id, "is_deleted": true }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bookings stored before soft deletion existed carry neither new field.
    /// Without the `serde` defaults every one of them would fail to read, taking
    /// the whole admin listing down with it.
    #[test]
    fn a_document_predating_soft_deletion_reads_as_active() {
        let legacy = doc! {
            "_id": ObjectId::new(),
            "session_id": ObjectId::new(),
            "service_type": "aperos-creatifs",
            "name": "Alice Martin",
            "email": "alice@example.com",
            "phone": "06 12 34 56 78",
            "persons": 2i64,
            "comment": "",
            "admin_comment": "",
            "created_at": DateTime::now(),
        };

        let booking: BookingDoc =
            bson::from_document(legacy).expect("a legacy booking should still deserialize");

        assert!(!booking.is_deleted, "a legacy booking must count as active");
        assert_eq!(booking.deletion_comment, "");
        assert!(
            !booking.newsletter_consent,
            "a legacy booking never consented to the newsletter"
        );
        assert_eq!(booking.newsletter_consent_at, None);
        assert_eq!(
            booking.phone_key, "",
            "and carry no phone key until startup backfills one"
        );
    }

    /// Erasure is the one operation nothing undoes, and the id alone would be
    /// enough to reach a live booking. The archive is the only way in, and the
    /// filter is what makes that true on the server rather than only in the page.
    #[test]
    fn nothing_but_an_archived_booking_can_be_erased() {
        let id = ObjectId::new();
        let filter = archived(id);

        assert_eq!(filter.get_object_id("_id"), Ok(id), "the filter should name one booking");
        assert_eq!(
            filter.get_bool("is_deleted"),
            Ok(true),
            "and reach it only once archived: {filter:?}"
        );
    }

    /// The filter has to treat "no field" as active too, or the documents above
    /// would drop out of the capacity count the moment the field was introduced.
    #[test]
    fn the_active_filter_admits_a_missing_flag() {
        let filter = active();
        let condition = filter
            .get_document("is_deleted")
            .expect("the filter should constrain is_deleted");

        assert_eq!(condition.get_bool("$ne"), Ok(true));
    }
}
