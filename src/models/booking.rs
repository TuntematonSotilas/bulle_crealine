use serde::{Deserialize, Serialize};

/// Largest party a single booking may declare.
///
/// Not a business rule so much as a guard: a form is free to post any number, and
/// a typo of `100` should not silently fill a workshop.
pub const MAX_PERSONS_PER_BOOKING: u32 = 20;

/// What a visitor fills in on the booking page, once trimmed and checked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookingRequest {
    pub session_id: String,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub persons: u32,
    /// Free-text note from the visitor; may be empty.
    pub comment: String,
    /// Whether the visitor ticked the box agreeing to receive the newsletter.
    /// Unticked by default: consent has to be an act, never a default.
    pub newsletter: bool,
}

/// Why a booking form was turned down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookingProblem {
    NoSession,
    MissingName,
    /// No address at all. Every booking needs one: it is where the visitor hears
    /// back, and where a payment receipt goes.
    MissingEmail,
    MalformedEmail,
    MissingPhone,
    /// Raised by [`is_french_phone`]: the number does not carry the digits of a
    /// French one. A number without any digit falls here too, and has to — it
    /// would key as the empty string and collide with every other such number.
    MalformedPhone,
    NoPersons,
    TooManyPersons,
}

impl BookingProblem {
    /// Sentence shown to the visitor.
    pub const fn message(self) -> &'static str {
        match self {
            Self::NoSession => "Choisissez une séance.",
            Self::MissingName => "Indiquez votre nom.",
            Self::MissingEmail => "Indiquez votre adresse e-mail.",
            Self::MalformedEmail => "Cette adresse e-mail semble incorrecte.",
            Self::MissingPhone => "Indiquez votre numéro de téléphone.",
            Self::MalformedPhone => {
                "Indiquez un numéro de téléphone français à 10 chiffres (ex. 06 12 34 56 78)."
            }
            Self::NoPersons => "Il faut au moins une personne.",
            Self::TooManyPersons => "Contactez-nous directement pour un groupe de cette taille.",
        }
    }
}

impl BookingRequest {
    /// Trims every field and lowercases the address, so that the same person
    /// typing `Alice@Example.com ` twice trips the duplicate check.
    pub fn normalized(&self) -> Self {
        Self {
            session_id: self.session_id.trim().to_owned(),
            name: self.name.trim().to_owned(),
            email: self.email.trim().to_lowercase(),
            phone: self.phone.trim().to_owned(),
            persons: self.persons,
            comment: self.comment.trim().to_owned(),
            newsletter: self.newsletter,
        }
    }

    /// Checks a normalized request.
    ///
    /// The email test stays deliberately loose — a shape check, not an attempt to
    /// decide whether the address exists.
    pub fn validate(&self) -> Result<(), BookingProblem> {
        if self.session_id.is_empty() {
            return Err(BookingProblem::NoSession);
        }
        if self.name.is_empty() {
            return Err(BookingProblem::MissingName);
        }
        // The address is required; the phone number still tells two bookings
        // apart, which is the unique index's business, not this check's.
        if self.email.is_empty() {
            return Err(BookingProblem::MissingEmail);
        }
        if !looks_like_an_email(&self.email) {
            return Err(BookingProblem::MalformedEmail);
        }
        if self.phone.is_empty() {
            return Err(BookingProblem::MissingPhone);
        }
        if !is_french_phone(&self.phone) {
            return Err(BookingProblem::MalformedPhone);
        }
        if self.persons == 0 {
            return Err(BookingProblem::NoPersons);
        }
        if self.persons > MAX_PERSONS_PER_BOOKING {
            return Err(BookingProblem::TooManyPersons);
        }

        Ok(())
    }
}

/// Canonical form of a phone number, and a booking's identity on a session.
///
/// Digits only, so `"06 12 34 56 78"`, `"06.12.34.56.78"` and `"0612345678"` all
/// land on one key. Without this the unique index would compare what was typed,
/// and the same number spelled two ways would slip past it.
///
/// Deliberately short of full E.164 normalization: `"+33 6 12 34 56 78"` keys as
/// `"33612345678"` and so does not meet its national spelling. Reconciling the
/// two needs a country to assume, which this form never asks for.
pub fn phone_key(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

/// Whether a number carries the digits of a French one.
///
/// A length check on [`phone_key`], not a directory lookup: what it catches is
/// the number typed one digit short, the one pasted with its last pair missing,
/// and the free text left in the field. Spelling is none of its business —
/// spaces, dots and dashes are stripped before counting.
///
/// Which length applies depends on how the country is written, so the prefix is
/// read alongside it. Accepted: `06 12 34 56 78` nationally, `+33 6 12 34 56 78`
/// and `0033 6 12 34 56 78` from abroad — ten digits, or nine behind a country
/// code. The trunk zero is required in the first and absent from the others,
/// which is how a French number is written.
pub fn is_french_phone(phone: &str) -> bool {
    let digits = phone_key(phone);

    // Each arm leaves the same nine digits, whatever spelled the country.
    let subscriber = match digits.len() {
        NATIONAL_DIGITS => digits.strip_prefix('0'),
        11 => digits.strip_prefix("33"),
        13 => digits.strip_prefix("0033"),
        _ => None,
    };

    // Those nine open on the digit numbering the plan's areas: 1 to 5 by region,
    // 6 and 7 for mobiles, 8 for special rates, 9 for internet lines. Zero is not
    // one of them, so this also catches the trunk zero typed twice.
    subscriber.is_some_and(|rest| matches!(rest.chars().next(), Some('1'..='9')))
}

/// Digits in a French number written nationally, `0612345678`.
const NATIONAL_DIGITS: usize = 10;

/// Exactly one `@`, something on each side, and a dot in the domain.
fn looks_like_an_email(candidate: &str) -> bool {
    let Some((local, domain)) = candidate.split_once('@') else {
        return false;
    };

    !local.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && domain.contains('.')
        && !candidate.contains(char::is_whitespace)
}

/// A booking as listed in the admin area.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookingView {
    /// Hex form of the Mongo `ObjectId`.
    pub id: String,
    pub session_id: String,
    /// Name of the kind of workshop, resolved when the listing is built.
    ///
    /// The booking stores the slug; this falls back to it when the workshop has
    /// since been deleted, so an old booking still reads as something.
    pub service_label: String,
    /// Label of the booked session, or a stand-in when that session was deleted.
    pub session_date_label: String,
    pub session_theme: String,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub persons: u32,
    /// Note left by the visitor; read-only for the admin.
    pub comment: String,
    /// Note the admin keeps on this booking; the only editable field.
    pub admin_comment: String,
    /// When the booking came in, already formatted.
    pub created_label: String,
    /// Whether the visitor agreed to receive the newsletter at this address.
    pub newsletter: bool,
    /// Whether the admin removed this booking; decides which of the two admin
    /// tables it lands in.
    pub is_deleted: bool,
    /// Why the admin removed it. Empty unless [`Self::is_deleted`].
    pub deletion_comment: String,
}

/// Who to warn before a session is changed or dropped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookingContact {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub persons: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> BookingRequest {
        BookingRequest {
            session_id: "651d1f0a0000000000000000".to_owned(),
            name: "Alice Martin".to_owned(),
            email: "alice@example.com".to_owned(),
            phone: "06 12 34 56 78".to_owned(),
            persons: 2,
            comment: String::new(),
            newsletter: false,
        }
    }

    #[test]
    fn accepts_a_complete_request() {
        assert_eq!(request().validate(), Ok(()));
    }

    #[test]
    fn accepts_an_empty_comment_but_not_an_empty_phone() {
        let mut form = request();
        form.comment = String::new();
        assert_eq!(form.validate(), Ok(()));

        form.phone = String::new();
        assert_eq!(form.validate(), Err(BookingProblem::MissingPhone));
    }

    #[test]
    fn rejects_missing_fields() {
        let cases = [
            ("session", BookingRequest { session_id: String::new(), ..request() }, BookingProblem::NoSession),
            ("name", BookingRequest { name: String::new(), ..request() }, BookingProblem::MissingName),
            ("email", BookingRequest { email: String::new(), ..request() }, BookingProblem::MissingEmail),
            ("phone", BookingRequest { phone: String::new(), ..request() }, BookingProblem::MissingPhone),
        ];

        for (field, form, expected) in cases {
            assert_eq!(form.validate(), Err(expected), "missing {field} slipped through");
        }
    }

    /// Whitespace is not an address: normalization has to turn it into the empty
    /// case, so the visitor is told it is missing rather than malformed.
    #[test]
    fn a_blank_email_is_reported_as_missing() {
        let form = BookingRequest { email: "   ".to_owned(), ..request() };
        let clean = form.normalized();

        assert_eq!(clean.email, "");
        assert_eq!(clean.validate(), Err(BookingProblem::MissingEmail));
    }

    /// One number spelled several ways has to reach one key, or the unique index
    /// would let the same person book a session twice.
    #[test]
    fn one_number_spelled_differently_gives_one_key() {
        let canonical = phone_key("0612345678");

        for spelling in ["06 12 34 56 78", "06.12.34.56.78", "06-12-34-56-78", " 0612345678 "] {
            assert_eq!(phone_key(spelling), canonical, "{spelling:?} should match");
        }
    }

    /// A number without a digit would key as the empty string, and every such
    /// booking would then look like a repeat of the first.
    #[test]
    fn rejects_a_phone_number_carrying_no_digit() {
        let form = BookingRequest { phone: "à rappeler".to_owned(), ..request() };

        assert_eq!(form.validate(), Err(BookingProblem::MalformedPhone));
        assert!(phone_key("à rappeler").is_empty());
    }

    /// How people actually write the number, on a form that takes free text.
    #[test]
    fn accepts_the_usual_spellings_of_a_french_number() {
        for spelling in [
            "0612345678",
            "06 12 34 56 78",
            "06.12.34.56.78",
            "06-12-34-56-78",
            " 06 12 34 56 78 ",
            "+33 6 12 34 56 78",
            "+33612345678",
            "0033 6 12 34 56 78",
            "0123456789",
            "09 87 65 43 21",
        ] {
            assert!(is_french_phone(spelling), "{spelling:?} should be accepted");

            let form = BookingRequest { phone: spelling.to_owned(), ..request() };
            assert_eq!(form.normalized().validate(), Ok(()), "{spelling:?}");
        }
    }

    /// The point of the check: a number one digit off reaches nobody, and nothing
    /// downstream would ever notice.
    #[test]
    fn rejects_a_number_of_the_wrong_length() {
        for wrong in [
            "06 12 34 56",       // abandoned halfway
            "061234567",         // one digit short
            "06123456789",       // one digit too many
            "12345678901",       // eleven digits, but no country code
            "0033 6 12 34 56",   // short behind a country code
            "06",
        ] {
            assert!(!is_french_phone(wrong), "{wrong:?} should be refused");

            let form = BookingRequest { phone: wrong.to_owned(), ..request() };
            assert_eq!(
                form.normalized().validate(),
                Err(BookingProblem::MalformedPhone),
                "{wrong:?}"
            );
        }
    }

    /// Right length, impossible number: the trunk zero typed twice, and the
    /// country code followed by the zero it replaces.
    #[test]
    fn rejects_a_number_of_the_right_length_opening_on_a_zero() {
        for wrong in ["0012345678", "+33 0 12 34 56 78", "0033 0 12 34 56 78"] {
            assert!(!is_french_phone(wrong), "{wrong:?} should be refused");
        }
    }

    #[test]
    fn rejects_a_party_size_out_of_range() {
        let none = BookingRequest { persons: 0, ..request() };
        assert_eq!(none.validate(), Err(BookingProblem::NoPersons));

        let crowd = BookingRequest { persons: MAX_PERSONS_PER_BOOKING + 1, ..request() };
        assert_eq!(crowd.validate(), Err(BookingProblem::TooManyPersons));

        let limit = BookingRequest { persons: MAX_PERSONS_PER_BOOKING, ..request() };
        assert_eq!(limit.validate(), Ok(()));
    }

    #[test]
    fn rejects_a_malformed_email() {
        for email in [
            "no-at-sign",
            "@example.com",
            "alice@",
            "alice@example",
            "alice@.com",
            "alice@example.",
            "alice@@example.com",
            "ali ce@example.com",
        ] {
            let form = BookingRequest { email: email.to_owned(), ..request() };
            assert_eq!(
                form.validate(),
                Err(BookingProblem::MalformedEmail),
                "{email:?} should have been rejected"
            );
        }
    }

    #[test]
    fn normalization_trims_and_lowercases_the_email() {
        let messy = BookingRequest {
            session_id: "  651d1f0a0000000000000000 ".to_owned(),
            name: "  Alice Martin  ".to_owned(),
            email: "  Alice@Example.COM ".to_owned(),
            phone: " 06 12 34 56 78 ".to_owned(),
            persons: 2,
            comment: "  myComment  ".to_owned(),
            newsletter: true,
        };

        let clean = messy.normalized();

        assert_eq!(clean.session_id, "651d1f0a0000000000000000");
        assert_eq!(clean.name, "Alice Martin");
        assert_eq!(clean.email, "alice@example.com");
        assert_eq!(clean.phone, "06 12 34 56 78");
        assert_eq!(clean.comment, "myComment");
        assert!(clean.newsletter, "normalization must keep the consent as given");
    }

    /// A blank field is only whitespace away from an empty one, and the browser
    /// happily posts spaces past a `required` attribute.
    #[test]
    fn normalization_turns_blank_fields_into_rejected_ones() {
        let blank = BookingRequest { name: "   ".to_owned(), ..request() };

        assert_eq!(blank.normalized().validate(), Err(BookingProblem::MissingName));
    }
}
