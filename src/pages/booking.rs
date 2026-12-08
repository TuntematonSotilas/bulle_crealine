use icons::Check;
use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;
use leptos_router::hooks::{use_params_map, use_query_map};

use crate::api::bookings::CreateBooking;
use crate::api::sessions::upcoming_offer;
use crate::auth::user_message;
use crate::components::blocks::studio_place::StudioPlace;
use crate::components::seo::PageMeta;
use crate::components::ui::alert::{Alert, AlertDescription, AlertTitle, AlertVariant};
use crate::components::ui::button::Button;
use crate::components::ui::card::{Card, CardContent, CardDescription, CardHeader, CardTitle};
use crate::components::ui::input::{Input, InputType};
use crate::components::ui::label::Label;
use crate::components::ui::number_field::NumberField;
use crate::components::ui::price_tag::PriceTag;
use crate::components::ui::textarea::Textarea;
use crate::models::{MAX_PERSONS_PER_BOOKING, ServiceView, SessionView, euros};

/// Booking page for one kind of workshop, at `/booking/<slug>`.
///
/// The workshop is fetched rather than derived from the slug: workshops are rows
/// the admin edits, so only the server can say whether one exists and whether it
/// takes online bookings at all.
#[component]
pub fn BookingPage() -> impl IntoView {
    let params = use_params_map();
    let slug = move || params.read().get("service").unwrap_or_default();

    // Re-runs when the slug changes, so moving between workshops does not leave
    // the previous list on screen.
    let offer = Resource::new(slug, |slug| async move { upcoming_offer(slug).await });

    // `?session=<id>` is what a "Réserver" carries: the date was already chosen
    // on the page it was clicked from, so the picker opens on it.
    let chosen = use_query_map().get_untracked().get("session");

    view! {
        // `noindex`: a form has nothing to rank, and the one worth finding is the
        // workshop's own page, which links here. `follow` so the links out of it
        // still count.
        <PageMeta
            title="Réserver un atelier — Bulle Créaline (E.I)"
            description="Réserver une séance d'atelier créatif chez Bulle Créaline, à Feurs."
            path="/booking"
            noindex=true
        />

        <Transition fallback=|| {
            view! {
                <p class="text-sm text-muted-foreground">"Chargement des séances…"</p>
            }
        }>
            {move || {
                // Cloned per run rather than moved: the closure re-runs, and an
                // async block that swallowed the `String` could only run once.
                let chosen = chosen.clone();

                Suspend::new(async move {
                match offer.await {
                    Err(error) => {
                        EitherOf3::A(
                            view! {
                                <div class="mx-auto max-w-2xl">
                                    <Alert variant=AlertVariant::Destructive>
                                        {user_message(&error)}
                                    </Alert>
                                </div>
                            },
                        )
                    }
                    // Either no such workshop, or one run for a structure, which
                    // agrees on its dates directly and has nothing to offer here.
                    Ok(None) => EitherOf3::B(view! { <UnknownService/> }),
                    Ok(Some(offer)) => {
                        let label = offer.service.label.clone();

                        EitherOf3::C(
                            view! {
                                <div class="flex flex-col gap-6 mx-auto max-w-2xl">
                                    <div>
                                        <h1 class="text-2xl font-semibold">"Réserver"</h1>
                                        <p class="text-muted-foreground">{label}</p>
                                    </div>

                                    <BookingForm
                                        service=offer.service
                                        sessions=offer.sessions
                                        chosen=chosen
                                    />
                                </div>
                            },
                        )
                    }
                }
                })
            }}
        </Transition>
    }
}

/// Shown when the URL carries a workshop that cannot be booked.
#[component]
fn UnknownService() -> impl IntoView {
    view! {
        <div class="mx-auto max-w-2xl">
            <Alert variant=AlertVariant::Destructive>
                <AlertTitle>"Atelier inconnu"</AlertTitle>
                <AlertDescription>
                    "Cette page de réservation n'existe pas. "
                    <a href="/" class="underline underline-offset-4">"Revenir à l'accueil"</a>
                    "."
                </AlertDescription>
            </Alert>
        </div>
    }
}

/// The session picker and the visitor's details.
///
/// `chosen` is the id carried by `?session=`, which is how "Réserver" hands over
/// the date that was clicked -- on the home page and on a workshop's own page
/// alike. A date already picked is shown on its own rather than as one option
/// among a list the visitor would have to read through again.
#[component]
fn BookingForm(
    service: ServiceView,
    sessions: Vec<SessionView>,
    chosen: Option<String>,
) -> impl IntoView {
    let booking = ServerAction::<CreateBooking>::new();
    let pending = booking.pending();
    let result = booking.value();

    let error = move || {
        result
            .get()
            .and_then(|outcome| outcome.err())
            .map(|error| user_message(&error))
    };
    let confirmed = move || result.get().and_then(|outcome| outcome.ok());

    // Drives the notice under the button: what it promises depends on the box.
    let newsletter = RwSignal::new(false);

    let bookable = sessions.iter().filter(|session| !session.is_full()).count();
    // Read here because `service` is moved into the confirmation closure below.
    let minimum = service.min_persons;

    if sessions.is_empty() {
        return Either::Left(view! {
            <Alert>
                <AlertTitle>"Aucune séance programmée"</AlertTitle>
                <AlertDescription>
                    "Il n'y a pas de date à venir pour cet atelier. "
                    <a href=service.page_path() class="underline underline-offset-4">
                        "Voir la présentation de l'atelier"
                    </a>
                    "."
                </AlertDescription>
            </Alert>
        });
    }

    // Only an id that names one of the dates on offer. A link outlives the date
    // it carries -- deleted, or simply past -- and a stale one falls back to the
    // list rather than to a form pointing at nothing.
    let picked = RwSignal::new(
        chosen.filter(|id| sessions.iter().any(|session| &session.id == id)),
    );

    // Held rather than moved: the two arrangements are built on demand, and the
    // visitor can go from one back to the other.
    let sessions = StoredValue::new(sessions);

    // What the total is worked out from. The date is the one shown on its own,
    // or else the radio ticked in the list; the party size follows the field.
    let ticked = RwSignal::new(None::<String>);
    let persons = RwSignal::new(minimum);
    let total = move || {
        let id = picked.get().or_else(|| ticked.get())?;
        let unit_cents = sessions.with_value(|list| {
            list.iter()
                .find(|session| session.id == id)
                .map(SessionView::final_price_cents)
        })?;

        Some(total_label(unit_cents, persons.get()))
    };
    // The stepper's buttons write the field without firing `input`, so clicks are
    // listened to as well; by the time one bubbles up here the value has moved.
    let sync_persons = move || {
        use wasm_bindgen::JsCast;

        let typed = document()
            .get_element_by_id("persons")
            .and_then(|element| element.dyn_into::<web_sys::HtmlInputElement>().ok())
            .map(|input| input.value_as_number())
            .filter(|value| value.is_finite());
        if let Some(typed) = typed {
            persons.set((typed.max(0.0) as u32).min(MAX_PERSONS_PER_BOOKING));
        }
    };

    let choices = move || match picked.get() {
        Some(id) => {
            let session = sessions
                .get_value()
                .into_iter()
                .find(|session| session.id == id)
                .expect("filtered against the list above");

            Either::Left(view! { <ChosenSession session=session picked=picked/> })
        }
        None => Either::Right(view! { <SessionChoices sessions=sessions.get_value()/> }),
    };

    Either::Right(view! {
        {move || {
            // Cloned per run rather than moved: the closure re-runs on every change
            // to the action's value, and a `ServiceView` carries strings.
            let service = service.clone();

            confirmed()
                .map(|session_label| {
                    view! { <BookingConfirmed service=service session_label=session_label/> }
                })
        }}

        // Hidden rather than unmounted, so that what the visitor typed survives a
        // refusal from the server and comes back filled in.
        <div class=move || if confirmed().is_some() { "hidden" } else { "" }>
            <Card>
                <CardHeader>
                    <CardTitle>
                        {move || {
                            if picked.get().is_some() {
                                "Votre séance"
                            } else {
                                "Choisissez votre séance"
                            }
                        }}
                    </CardTitle>
                    <CardDescription>
                        {move || {
                            // Counting what is open is an answer to "which one?",
                            // a question already settled when a date was clicked.
                            if picked.get().is_some() {
                                return "Vérifiez la date, puis laissez-nous vos coordonnées."
                                    .to_owned();
                            }

                            match bookable {
                                0 => "Toutes les séances à venir sont complètes.".to_owned(),
                                1 => "Une séance est encore ouverte.".to_owned(),
                                open => format!("{open} séances sont encore ouvertes."),
                            }
                        }}
                    </CardDescription>
                </CardHeader>

                <CardContent>
                    <ActionForm action=booking>
                        <div
                            class="flex flex-col gap-6"
                            on:input=move |_| sync_persons()
                            on:click=move |_| sync_persons()
                            on:change=move |event| {
                                use wasm_bindgen::JsCast;

                                // A radio of the date list: remember which one.
                                if let Some(radio) = event
                                    .target()
                                    .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
                                    .filter(|input| input.name() == "session_id")
                                {
                                    ticked.set(Some(radio.value()));
                                }
                            }
                        >

                            // Above the dates rather than below: the address holds
                            // for every one of them, so it is read before picking.
                            <StudioPlace/>

                            {choices}

                            <div class="grid gap-4 md:grid-cols-2">
                                <div class="grid gap-3">
                                    <Label r#for="name">"Nom"</Label>
                                    <Input id="name" name="name" autocomplete="name" required=true/>
                                </div>

                                <div class="grid gap-3">
                                    <Label r#for="phone">"Téléphone"</Label>
                                    <Input
                                        r#type=InputType::Tel
                                        id="phone"
                                        name="phone"
                                        placeholder="06 12 34 56 78"
                                        autocomplete="tel"
                                        required=true
                                    />
                                </div>

                                <div class="grid gap-3">
                                    <Label r#for="email">"Adresse e-mail"</Label>
                                    <Input
                                        r#type=InputType::Email
                                        id="email"
                                        name="email"
                                        placeholder="vous@exemple.fr"
                                        autocomplete="email"
                                        required=true
                                    />
                                </div>

                                <div class="grid gap-3">
                                    <Label r#for="persons">"Nombre de personnes"</Label>
                                    <NumberField
                                        id="persons"
                                        name="persons"
                                        min=f64::from(minimum)
                                        max=f64::from(MAX_PERSONS_PER_BOOKING)
                                        value=f64::from(minimum)
                                        required=true
                                    />
                                    // Only where it says something: a minimum of
                                    // one is the shape of the field anyway.
                                    {(minimum > 1)
                                        .then(|| {
                                            view! {
                                                <p class="text-sm text-muted-foreground">
                                                    {format!(
                                                        "Cet atelier se réserve à partir de {minimum} personnes.",
                                                    )}
                                                </p>
                                            }
                                        })}
                                </div>
                            </div>

                            <div class="grid gap-3">
                                <Label r#for="comment">"Commentaire (facultatif)"</Label>
                                <Textarea
                                    id="comment"
                                    name="comment"
                                    rows=3
                                    maxlength=1000
                                    placeholder="Une question, un besoin particulier…"
                                />
                            </div>

                            // Unticked by default and apart from the booking itself:
                            // the newsletter rests on consent (article 6.1.a), which
                            // has to be given by an act, and declining it must not
                            // stand in the way of booking.
                            <div class="flex gap-3 items-start">
                                <input
                                    type="checkbox"
                                    id="newsletter"
                                    name="newsletter"
                                    // Posted as `true` because the server function
                                    // reads a bool, and a box's default value "on"
                                    // would not parse as one.
                                    value="true"
                                    class="mt-0.5 size-4 shrink-0 accent-primary"
                                    prop:checked=move || newsletter.get()
                                    on:change=move |event| newsletter.set(event_target_checked(&event))
                                />
                                <Label r#for="newsletter" class="font-normal leading-snug">
                                    "J'autorise l'envoi d'une newsletter sur mon adresse mail"
                                </Label>
                            </div>

                            // Polite live region: the amount is announced as the
                            // party size changes, without interrupting the visitor.
                            <p
                                class="p-4 text-sm rounded-lg border bg-surface text-surface-foreground border-border"
                                aria-live="polite"
                            >
                                {move || match total() {
                                    Some((amount, detail)) => {
                                        Either::Left(view! {
                                            "Montant total : "
                                            <span class="text-base font-semibold">{amount}</span>
                                            <span class="text-muted-foreground">" ("{detail}")"</span>
                                        })
                                    }
                                    None => {
                                        Either::Right(view! {
                                            <span class="text-muted-foreground">
                                                "Choisissez une date pour connaître le montant total."
                                            </span>
                                        })
                                    }
                                }}
                            </p>

                            {move || {
                                error()
                                    .map(|message| {
                                        view! {
                                            <Alert variant=AlertVariant::Destructive>{message}</Alert>
                                        }
                                    })
                            }}

                            <Button class="w-full md:w-auto">
                                {move || {
                                    if pending.get() { "Envoi…" } else { "Réserver" }
                                }}
                            </Button>

                            // Article 13 asks that this be said where the details are
                            // handed over, not only in a footer. "Uniquement" stops
                            // being true once the box is ticked, so the sentence
                            // follows it.
                            <p class="text-xs leading-relaxed text-muted-foreground">
                                // One line each, deliberately: a Rust literal broken
                                // across two carries the newline and the indentation
                                // into the markup. The browser folds them away, so
                                // only a test searching for the sentence would notice.
                                {move || {
                                    if newsletter.get() {
                                        "Vos coordonnées servent à gérer cette réservation et, avec votre accord, à vous envoyer la newsletter, dont vous pourrez vous désinscrire à tout moment. Elles ne sont transmises à personne. "
                                    } else {
                                        "Vos coordonnées servent uniquement à gérer cette réservation et ne sont transmises à personne. "
                                    }
                                }}
                                // The policy, not the legal notice: what is being
                                // asked about here is the data, and that is where it
                                // is answered since the two pages were split.
                                <a
                                    href="/politique-de-confidentialite"
                                    class="underline underline-offset-4 hover:text-heading"
                                >
                                    "En savoir plus"
                                </a>
                                "."
                            </p>

                        </div>
                    </ActionForm>
                </CardContent>
            </Card>
        </div>
    })
}

/// The amount due for a party, and how it is reached: `("104 €", "2 personnes × 52 €")`.
///
/// Counted in cents, so a discounted price such as 55.25 € multiplies exactly.
fn total_label(unit_cents: i64, persons: u32) -> (String, String) {
    let total = unit_cents * i64::from(persons);
    let people = match persons {
        1 => "1 personne".to_owned(),
        count => format!("{count} personnes"),
    };

    (
        euros(total as f64 / 100.0),
        format!("{people} × {}", euros(unit_cents as f64 / 100.0)),
    )
}

/// The one date the visitor already picked, and the way back to the others.
///
/// Its id travels in a hidden field: the form posts `session_id` either way, so
/// the server sees the same thing whichever arrangement was shown.
#[component]
fn ChosenSession(session: SessionView, picked: RwSignal<Option<String>>) -> impl IntoView {
    // All read before the view takes the fields apart.
    let full = session.is_full();
    let availability = session.availability_label();

    let SessionView { id, date_label, theme_name, price, promo_percent, .. } = session;

    view! {
        <div class="flex flex-col gap-3">
            <input type="hidden" name="session_id" value=id/>

            <div class="flex flex-wrap gap-3 justify-between items-start p-4 rounded-lg border border-primary bg-primary/5">
                <span class="flex flex-col gap-1">
                    <span class="font-medium">{date_label}</span>
                    <span class="flex flex-wrap gap-1 items-center text-sm text-muted-foreground">
                        "Thème : "{theme_name}" · "
                        <PriceTag price=price promo_percent=promo_percent/>
                    </span>
                    <span class=if full {
                        "text-sm font-medium text-destructive"
                    } else {
                        "text-sm text-muted-foreground"
                    }>{availability}</span>
                </span>

                // `type="button"`, or it would submit the form it sits in.
                <button
                    type="button"
                    class="text-sm font-medium underline-offset-4 text-primary hover:underline"
                    on:click=move |_| picked.set(None)
                >
                    "Choisir une autre date"
                </button>
            </div>
        </div>
    }
}

/// Every date on offer, to pick from.
#[component]
fn SessionChoices(sessions: Vec<SessionView>) -> impl IntoView {
    let choices = sessions
        .into_iter()
        .enumerate()
        .map(|(index, session)| {
            let full = session.is_full();
            let input_id = format!("session-{index}");
            let label_for = input_id.clone();

            view! {
                <label
                    r#for=label_for
                    class="flex gap-3 items-start p-4 rounded-lg border transition-colors cursor-pointer has-[:checked]:border-primary has-[:checked]:bg-primary/5 has-[:disabled]:opacity-60 has-[:disabled]:cursor-not-allowed"
                >
                    <input
                        type="radio"
                        id=input_id
                        name="session_id"
                        value=session.id.clone()
                        required=true
                        disabled=full
                        class="mt-1 accent-primary"
                    />
                    <span class="flex flex-col gap-1">
                        <span class="font-medium">{session.date_label.clone()}</span>
                        <span class="flex flex-wrap gap-1 items-center text-sm text-muted-foreground">
                            "Thème : "{session.theme_name.clone()}" · "
                            <PriceTag price=session.price promo_percent=session.promo_percent/>
                        </span>
                        <span class=if full {
                            "text-sm font-medium text-destructive"
                        } else {
                            "text-sm text-muted-foreground"
                        }>{session.availability_label()}</span>
                    </span>
                </label>
            }
        })
        .collect::<Vec<_>>();

    view! { <div class="flex flex-col gap-3">{choices}</div> }
}

/// Replaces the form once the booking is recorded.
#[component]
fn BookingConfirmed(service: ServiceView, session_label: String) -> impl IntoView {
    let heading_label = session_label.clone();

    view! {
        <Card>
            <CardHeader>
                <div class="flex gap-3 items-start">
                    <span class="flex justify-center items-center mt-0.5 w-8 h-8 rounded-full shrink-0 bg-primary/15 text-primary">
                        <Check class="w-5 h-5"/>
                    </span>
                    <div class="grid gap-1.5">
                        <CardTitle>"Votre réservation est enregistrée"</CardTitle>
                        <CardDescription>
                            "Nous vous attendons le "{heading_label}"."
                        </CardDescription>
                    </div>
                </div>
            </CardHeader>

            <CardContent>
                <div class="flex flex-col gap-6">
                    <dl class="grid gap-3 p-4 text-sm rounded-lg border sm:grid-cols-2">
                        <div class="grid gap-1">
                            <dt class="text-muted-foreground">"Atelier"</dt>
                            <dd class="font-medium">{service.label.clone()}</dd>
                        </div>
                        <div class="grid gap-1">
                            <dt class="text-muted-foreground">"Séance"</dt>
                            <dd class="font-medium">{session_label}</dd>
                        </div>
                    </dl>

                    // Repeated here because this screen replaces the form: without
                    // it the address would vanish at the very moment it is needed.
                    <StudioPlace/>

                    <p class="text-sm text-muted-foreground">
                        "Vous recevrez une confirmation par e-mail. En cas d'empêchement, "
                        "prévenez-nous afin que la place profite à quelqu'un d'autre."
                    </p>

                    <div class="flex flex-col gap-3 sm:flex-row">
                        <Button class="w-full sm:w-auto" href=service.page_path()>
                            "Revenir à l'atelier"
                        </Button>
                        <a
                            href="/"
                            class="inline-flex justify-center items-center px-4 h-9 text-sm rounded-md border transition-colors hover:bg-accent"
                        >
                            "Retour à l'accueil"
                        </a>
                    </div>
                </div>
            </CardContent>
        </Card>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn service() -> ServiceView {
        ServiceView {
            id: "651d1f0a0000000000000003".to_owned(),
            slug: "aperos-creatifs".to_owned(),
            label: "Apéros créatifs (adultes)".to_owned(),
            description: "Une soirée entre adultes.".to_owned(),
            age: "À partir de 18 ans".to_owned(),
            steps: Vec::new(),
            icon: "Wine".to_owned(),
            pro: false,
            position: 0,
            min_persons: 1,
        }
    }

    fn session() -> SessionView {
        SessionView {
            id: "651d1f0a0000000000000001".to_owned(),
            service_slug: "aperos-creatifs".to_owned(),
            service_label: "Apéros créatifs (adultes)".to_owned(),
            service_description: "Une soirée entre adultes.".to_owned(),
            service_path: "/services/aperos-creatifs".to_owned(),
            date_label: "dimanche 5 juillet 2026 à 14h00".to_owned(),
            date_input: "2026-07-05T14:00".to_owned(),
            theme_id: "651d1f0a0000000000000002".to_owned(),
            theme_name: "Aquarelle".to_owned(),
            photo_url: "/media/theme/651d1f0a0000000000000002?v=1".to_owned(),
            price: 65.0,
            promo_percent: 0,
            max_persons: 8,
            booked_persons: 2,
            min_persons: 1,
        }
    }

    /// The same workshop, attended in pairs: the parents-and-children case.
    fn in_pairs() -> ServiceView {
        ServiceView { min_persons: 2, ..service() }
    }

    fn form_html_for(service: ServiceView) -> String {
        Owner::new().with(|| {
            view! { <BookingForm service=service sessions=vec![session()] chosen=None/> }
                .to_html()
        })
    }

    fn form_html() -> String {
        form_html_for(service())
    }

    /// The rendered `<input>` carrying this id, so an assertion about one field
    /// cannot pass on an attribute belonging to another.
    fn input_with_id(html: &str, id: &str) -> String {
        let needle = format!(r#"id="{id}""#);

        html.split('<')
            .find(|element| element.starts_with("input") && element.contains(&needle))
            .unwrap_or_else(|| panic!("no input carries id {id:?}: {html}"))
            .to_owned()
    }

    /// Both ways of reaching the visitor are mandatory: the phone tells two
    /// bookings apart, the address is where the visitor hears back.
    #[test]
    fn the_phone_and_the_email_are_required() {
        let html = form_html();

        let phone = input_with_id(&html, "phone");
        assert!(phone.contains("required"), "the phone should be required: {phone}");

        let email = input_with_id(&html, "email");
        assert!(email.contains("required"), "the email should be required: {email}");
    }

    /// The field has to open on the minimum, not merely refuse less than it: a
    /// visitor who never touches the stepper would otherwise post a one and be
    /// turned down by the server for a rule nothing on the page had stated.
    #[test]
    fn a_workshop_attended_in_pairs_opens_the_count_on_two() {
        let html = form_html_for(in_pairs());
        let persons = input_with_id(&html, "persons");

        assert!(persons.contains(r#"min="2""#), "one should be out of reach: {persons}");
        assert!(persons.contains(r#"value="2""#), "and two should be the start: {persons}");
        assert!(
            html.contains("à partir de 2 personnes"),
            "the reason should be written out: {html}"
        );
    }

    /// Everywhere else the floor is one, which is no rule at all and needs no
    /// sentence explaining itself.
    #[test]
    fn an_ordinary_workshop_still_opens_the_count_on_one() {
        let html = form_html();
        let persons = input_with_id(&html, "persons");

        assert!(persons.contains(r#"min="1""#), "the floor should stay one: {persons}");
        assert!(persons.contains(r#"value="1""#), "and be where it starts: {persons}");
        assert!(!html.contains("à partir de"), "nothing to explain here: {html}");
    }

    fn form_with(chosen: Option<&str>) -> String {
        let chosen = chosen.map(str::to_owned);
        let dates = vec![session(), SessionView {
            id: "651d1f0a0000000000000009".to_owned(),
            date_label: "dimanche 12 juillet 2026 à 14h00".to_owned(),
            ..session()
        }];

        Owner::new().with(|| {
            view! { <BookingForm service=service() sessions=dates chosen=chosen/> }.to_html()
        })
    }

    /// The amount is the unit price times the party, multiplied in cents.
    #[test]
    fn the_total_multiplies_the_price_by_the_party() {
        assert_eq!(
            total_label(5200, 2),
            ("104 €".to_owned(), "2 personnes × 52 €".to_owned())
        );
        assert_eq!(
            total_label(5525, 3),
            ("165.75 €".to_owned(), "3 personnes × 55.25 €".to_owned())
        );
        assert_eq!(total_label(6500, 1).1, "1 personne × 65 €");
    }

    /// A date already chosen gives a total straight away, for the smallest party.
    #[test]
    fn a_chosen_date_shows_its_total() {
        let html = form_with(Some("651d1f0a0000000000000001"));

        assert!(html.contains("Montant total"), "no total: {html}");
        assert!(html.contains("1 personne × 65 €"), "no breakdown: {html}");
    }

    /// With no date picked yet there is no price to multiply, so the form says
    /// what is missing rather than showing a figure.
    #[test]
    fn without_a_date_the_total_waits_for_one() {
        let html = form_with(None);

        assert!(html.contains("Choisissez une date pour connaître le montant total."), "{html}");
        assert!(!html.contains("Montant total :"), "{html}");
    }

    /// A date clicked on the home page, or on the workshop's own page, is not a
    /// question to be asked again: the picker opens on it and leaves the others
    /// out.
    #[test]
    fn a_chosen_date_is_shown_alone_and_posted_as_it_stands() {
        let html = form_with(Some("651d1f0a0000000000000001"));

        assert!(html.contains("dimanche 5 juillet 2026 à 14h00"), "no date: {html}");
        assert!(
            !html.contains("dimanche 12 juillet 2026 à 14h00"),
            "the other dates should be out of the way: {html}"
        );
        // The server reads one field either way, so the id still has to be posted.
        assert!(
            html.contains(r#"type="hidden" name="session_id" value="651d1f0a0000000000000001""#),
            "the chosen date is not posted: {html}"
        );
        assert!(!html.contains(r#"type="radio""#), "the list is still there: {html}");
        assert!(html.contains("Choisir une autre date"), "no way back: {html}");
    }

    /// Article 13 asks that the visitor be told where the details are handed over,
    /// not only in a footer three clicks away.
    #[test]
    fn the_form_says_what_becomes_of_what_it_asks_for() {
        let html = form_with(None);

        assert!(
            html.contains("gérer cette réservation"),
            "the form explains nothing: {html}"
        );
        assert!(
            html.contains(r#"href="/politique-de-confidentialite""#),
            "and leads nowhere for the rest: {html}"
        );
    }

    /// The newsletter rests on consent, so its box has to be there and start
    /// unticked: a pre-ticked box is no consent at all (CJEU, Planet49).
    #[test]
    fn the_newsletter_box_starts_unticked() {
        let html = form_with(None);

        let field = input_with_id(&html, "newsletter");
        assert!(field.contains(r#"type="checkbox""#), "not a tick box: {field}");
        assert!(!field.contains("checked"), "the box must start unticked: {field}");
        assert!(
            html.contains("J'autorise l'envoi d'une newsletter sur mon adresse mail"),
            "the box is unlabelled: {html}"
        );
    }

    /// Declining the newsletter is the default, so the notice it starts with must
    /// still say the details serve the booking alone.
    #[test]
    fn the_notice_starts_on_the_booking_alone() {
        let html = form_with(None);

        assert!(html.contains("servent uniquement à gérer cette réservation"), "{html}");
        assert!(!html.contains("vous envoyer la newsletter"), "{html}");
    }

    /// Consent cannot be a condition of booking, so the box must not be required.
    #[test]
    fn the_newsletter_box_is_not_required() {
        let html = form_with(None);

        let field = input_with_id(&html, "newsletter");
        assert!(!field.contains("required"), "booking must not hinge on it: {field}");
    }

    /// A link outlives the date it carries. An id nobody recognises has to leave
    /// the visitor picking from the list rather than facing an empty form.
    #[test]
    fn an_unknown_date_leaves_the_whole_list_to_pick_from() {
        let html = form_with(Some("651d1f0a0000000000000404"));

        assert!(html.contains(r#"type="radio""#), "no list: {html}");
        assert!(html.contains("dimanche 5 juillet 2026 à 14h00"), "no date: {html}");
        assert!(html.contains("dimanche 12 juillet 2026 à 14h00"), "no date: {html}");
        assert!(!html.contains("Choisir une autre date"), "{html}");
    }

    #[test]
    fn without_a_chosen_date_every_date_is_offered() {
        let html = form_with(None);

        assert!(html.contains("Choisissez votre séance"), "{html}");
        assert!(html.contains(r#"type="radio""#), "no list: {html}");
        assert!(!html.contains(r#"name="session_id" type="hidden""#), "{html}");
    }

    /// Where to turn up is part of choosing a date, not an afterthought.
    #[test]
    fn the_form_says_where_the_session_is_held() {
        use crate::models::OWNER;

        let html = form_html();

        assert!(html.contains(OWNER.address), "no address: {html}");
        assert!(html.contains(OWNER.map_url), "no map link: {html}");
    }

    /// This screen replaces the form outright, so an address shown only on the
    /// form disappears exactly when the visitor starts needing it.
    #[test]
    fn the_confirmation_repeats_where_to_go() {
        use crate::models::OWNER;
        use leptos_router::components::Router;
        use leptos_router::location::RequestUrl;

        let html = Owner::new().with(|| {
            // It carries a link back to the workshop, and a link resolves
            // `aria-current` against the location being rendered.
            provide_context(RequestUrl::new("/booking/aperos-creatifs"));

            view! {
                <Router>
                    <BookingConfirmed
                        service=service()
                        session_label="dimanche 5 juillet 2026 à 14h00".to_owned()
                    />
                </Router>
            }
            .to_html()
        });

        assert!(html.contains("Votre réservation est enregistrée"), "{html}");
        assert!(html.contains(OWNER.address), "no address: {html}");
    }

    /// A mandatory field must not be labelled optional.
    #[test]
    fn the_email_label_no_longer_says_it_is_optional() {
        let html = form_html();

        assert!(!html.contains("Adresse e-mail (facultatif)"), "{html}");
        assert!(html.contains("Adresse e-mail"), "{html}");
    }

    /// With no date to pick, the page's one job is to point back at the workshop,
    /// whose path is now built from the row rather than from an enum.
    #[test]
    fn a_workshop_with_no_date_points_back_at_its_page() {
        let html = Owner::new()
            .with(|| {
                view! { <BookingForm service=service() sessions=vec![] chosen=None/> }.to_html()
            });

        assert!(html.contains("Aucune séance programmée"), "{html}");
        assert!(html.contains(r#"href="/services/aperos-creatifs""#), "{html}");
    }
}
