use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::api::sessions::{
    DeleteSession, SaveSession, all_sessions, session_contacts,
};
use crate::api::services::all_services;
use crate::api::themes::all_themes;
use crate::auth::user_message;
use crate::components::ui::alert::{Alert, AlertDescription, AlertTitle, AlertVariant};
use crate::components::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::components::ui::card::{Card, CardContent, CardDescription, CardHeader, CardTitle};
use crate::components::ui::date_picker::DateTimeField;
use crate::components::ui::label::Label;
use crate::components::ui::number_field::NumberField;
use crate::components::ui::price_tag::PriceTag;
use crate::components::ui::select::{
    Select, SelectContent, SelectGroup, SelectOption, SelectTrigger, SelectValue,
};
use crate::components::ui::table::*;
use crate::models::{MAX_PROMO_PERCENT, SessionView, discounted_cents, euros};
use crate::pages::admin::AdminShell;
use crate::pages::admin::row_key;

/// How many columns the listing has, so a panel slipped between two rows can span
/// the width of it. Pinned against the header by a test.
const COLUMNS: &str = "6";

/// What the admin is doing to the session list right now.
#[derive(Clone, Debug, PartialEq)]
enum Editing {
    /// Just looking.
    None,
    /// Filling in a brand new session.
    New,
    /// Changing an existing one.
    Session(SessionView),
    /// About to drop one.
    Deleting(SessionView),
}

/// Session management, at `/admin/sessions`.
#[component]
pub fn AdminSessionsPage() -> impl IntoView {
    let save = ServerAction::<SaveSession>::new();
    let delete = ServerAction::<DeleteSession>::new();
    let editing = RwSignal::new(Editing::None);

    // Reloads whenever either action reports back, so the table follows the writes.
    let sessions = Resource::new(
        move || (save.version().get(), delete.version().get()),
        |_| async move { all_sessions().await },
    );

    // A successful write closes the form; a failed one keeps it open with its
    // message, so nothing typed is lost.
    Effect::new(move |_| {
        if matches!(save.value().get(), Some(Ok(()))) {
            editing.set(Editing::None);
        }
    });
    Effect::new(move |_| {
        if matches!(delete.value().get(), Some(Ok(()))) {
            editing.set(Editing::None);
        }
    });

    // Hoisted so both form branches below share one closure type; two inline
    // copies would be two distinct types and could not share a `match` arm.
    let cancel = move || editing.set(Editing::None);

    let save_error = move || {
        save.value()
            .get()
            .and_then(|outcome| outcome.err())
            .map(|error| user_message(&error))
    };

    view! {
        <Title text="Séances — Administration"/>

        <AdminShell title="Séances" current="/admin/sessions">

            // A deletion is not one of these branches: its confirmation opens inside
            // the table, under the row it concerns, as on the themes page.
            {move || match editing.get() {
                Editing::New | Editing::Session(_) => {
                    let session = match editing.get() {
                        Editing::Session(session) => Some(session),
                        _ => None,
                    };

                    Either::Left(
                        view! {
                            <SessionForm
                                action=save
                                session=session
                                error=Signal::derive(save_error)
                                on_cancel=cancel
                            />
                        },
                    )
                }
                Editing::None | Editing::Deleting(_) => {
                    Either::Right(
                        view! {
                            <div>
                                <Button on:click=move |_| editing.set(Editing::New)>
                                    "Nouvelle séance"
                                </Button>
                            </div>
                        },
                    )
                }
            }}

            <Transition fallback=|| {
                view! { <p class="text-sm text-muted-foreground">"Chargement…"</p> }
            }>
                {move || Suspend::new(async move {
                    match sessions.await {
                        Err(error) => {
                            Either::Left(
                                view! {
                                    <Alert variant=AlertVariant::Destructive>
                                        {user_message(&error)}
                                    </Alert>
                                },
                            )
                        }
                        Ok(rows) => {
                            Either::Right(
                                view! { <SessionTable rows=rows editing=editing delete=delete/> },
                            )
                        }
                    }
                })}
            </Transition>

        </AdminShell>
    }
}

/// The listing itself.
#[component]
fn SessionTable(
    rows: Vec<SessionView>,
    editing: RwSignal<Editing>,
    /// Carried down to the confirmation, which opens between two rows.
    delete: ServerAction<DeleteSession>,
) -> impl IntoView {
    if rows.is_empty() {
        return Either::Left(view! {
            <Alert>
                <AlertTitle>"Aucune séance"</AlertTitle>
                <AlertDescription>
                    "Créez une séance pour qu'elle apparaisse sur la page de réservation."
                </AlertDescription>
            </Alert>
        });
    }

    let cancel = move || editing.set(Editing::None);

    // Keyed rather than a `Vec`: a reload after a write shifts the rows, and see
    // [`crate::pages::admin::row_key`] for what a positional diff did to their buttons.
    let rows = StoredValue::new(rows);
    let body = view! {
        <For
            each=move || rows.get_value()
            key=row_key
            children=move |session| {
                view! { <SessionRows session=session editing=editing delete=delete on_cancel=cancel/> }
            }
        />
    };

    Either::Right(view! {
        <TableContainer>
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>"Date"</TableHead>
                        <TableHead>"Service"</TableHead>
                        <TableHead>"Thème"</TableHead>
                        <TableHead>"Prix"</TableHead>
                        <TableHead>"Inscrits"</TableHead>
                        <TableHead class="text-right">"Actions"</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>{body}</TableBody>
            </Table>
        </TableContainer>
    })
}

/// One session's row, and the deletion panel beneath it when it is the one going.
#[component]
fn SessionRows(
    session: SessionView,
    editing: RwSignal<Editing>,
    delete: ServerAction<DeleteSession>,
    on_cancel: impl Fn() + 'static + Send + Sync + Copy,
) -> impl IntoView {
    let id = session.id.clone();
    // Held because the closure below re-runs on every change to `editing` and needs
    // its own copy each time.
    let dropping = StoredValue::new(session.clone());

    view! {
        <SessionRow session=session editing=editing/>

        {move || {
            let id = id.clone();

            matches!(editing.get(), Editing::Deleting(ref chosen) if chosen.id == id)
                .then(|| {
                    view! {
                        <TableRow>
                            <TableCell attr:colspan=COLUMNS>
                                <DeleteConfirmation
                                    action=delete
                                    session=dropping.get_value()
                                    on_cancel=on_cancel
                                />
                            </TableCell>
                        </TableRow>
                    }
                })
        }}
    }
}

/// One session in the listing.
#[component]
fn SessionRow(session: SessionView, editing: RwSignal<Editing>) -> impl IntoView {
    let for_edit = session.clone();
    let for_delete = session.clone();

    // Read out of `session` before the closures below capture it.
    let date_label = session.date_label.clone();
    let service_label = session.service_label.clone();
    let theme = session.theme_name.clone();
    let (price, promo_percent) = (session.price, session.promo_percent);
    let capacity = format!("{} / {}", session.booked_persons, session.max_persons);

    view! {
        <TableRow>
            <TableCell class="font-medium">{date_label}</TableCell>
            <TableCell>{service_label}</TableCell>
            <TableCell>{theme}</TableCell>
            <TableCell class="whitespace-nowrap">
                <PriceTag price=price promo_percent=promo_percent/>
            </TableCell>
            <TableCell class="whitespace-nowrap">{capacity}</TableCell>
            <TableCell>
                <div class="flex gap-2 justify-end">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        on:click=move |_| editing.set(Editing::Session(for_edit.clone()))
                    >
                        "Modifier"
                    </Button>
                    <Button
                        variant=ButtonVariant::Destructive
                        size=ButtonSize::Sm
                        on:click=move |_| editing.set(Editing::Deleting(for_delete.clone()))
                    >
                        "Supprimer"
                    </Button>
                </div>
            </TableCell>
        </TableRow>
    }
}

/// Create or edit form. `session` being `None` means a creation.
#[component]
fn SessionForm(
    action: ServerAction<SaveSession>,
    session: Option<SessionView>,
    #[prop(into)] error: Signal<Option<String>>,
    on_cancel: impl Fn() + 'static + Send + Sync + Copy,
) -> impl IntoView {
    let existing = session.clone();
    let id = session.as_ref().map(|s| s.id.clone()).unwrap_or_default();
    let editing_existing = !id.is_empty();

    // Workshops are rows now, so this dropdown is fetched like the theme one below.
    // Loaded once per form rather than per render.
    let services = Resource::new(|| (), |_| async move { all_services().await });
    let selected_service = existing
        .as_ref()
        .map(|session| (session.service_slug.clone(), session.service_label.clone()));

    let themes = Resource::new(|| (), |_| async move { all_themes().await });
    let selected_theme = existing
        .as_ref()
        .map(|session| (session.theme_id.clone(), session.theme_name.clone()));

    let initial_price = session.as_ref().map(|s| s.price).unwrap_or(0.0);
    let initial_promo = session.as_ref().map(|s| s.promo_percent).unwrap_or(0);

    // What visitors will pay, recomputed from the two fields as the admin edits
    // them. Read off the inputs rather than mirrored in signals: the browser owns
    // their values, which is what plain form submission expects.
    let preview = RwSignal::new(euros(
        discounted_cents(initial_price, initial_promo) as f64 / 100.0,
    ));
    let refresh_preview = move || {
        use wasm_bindgen::JsCast;

        let read = |id: &str| {
            document()
                .get_element_by_id(id)
                .and_then(|element| element.dyn_into::<web_sys::HtmlInputElement>().ok())
                .map(|input| input.value_as_number())
                .filter(|value| value.is_finite())
                .unwrap_or(0.0)
        };
        let price = read("price").max(0.0);
        let promo = (read("promo_percent").max(0.0) as u32).min(MAX_PROMO_PERCENT);

        preview.set(euros(discounted_cents(price, promo) as f64 / 100.0));
    };

    // Built inside the view below, not hoisted into a `let`: a `SelectOption` reads
    // the context its `Select` provides, so it has to be created while that provider
    // is on the stack.

    view! {
        <Card>
            <CardHeader>
                <CardTitle>
                    {if editing_existing { "Modifier la séance" } else { "Nouvelle séance" }}
                </CardTitle>
                <CardDescription>
                    "L'heure saisie est l'heure locale, telle qu'elle sera affichée aux visiteurs."
                </CardDescription>
            </CardHeader>

            <CardContent>
                {editing_existing
                    .then(|| view! { <AffectedBookings session_id=id.clone()/> })}

                <ActionForm action=action>
                    <input type="hidden" name="id" value=id/>

                    <div class="flex flex-col gap-6">
                        <div class="grid gap-4 md:grid-cols-2">

                            <div class="grid gap-3">
                                <Label r#for="service">"Service"</Label>
                                <Transition fallback=|| {
                                    view! {
                                        <p class="text-sm text-muted-foreground">"Chargement…"</p>
                                    }
                                }>
                                    {move || {
                                        let selected = selected_service.clone();
                                        Suspend::new(async move {
                                            // Only the bookable ones: a workshop run
                                            // for a structure agrees on its dates
                                            // directly, and the server refuses one
                                            // here anyway.
                                            let list = services
                                                .await
                                                .map(|list| {
                                                    list.into_iter()
                                                        .filter(|service| !service.pro)
                                                        .collect::<Vec<_>>()
                                                });

                                            match list {
                                                Err(error) => {
                                                    EitherOf3::A(
                                                        view! {
                                                            <Alert variant=AlertVariant::Destructive>
                                                                {user_message(&error)}
                                                            </Alert>
                                                        },
                                                    )
                                                }
                                                // Nothing to pick from: point at the
                                                // page that fixes it rather than show
                                                // a dropdown that could post nothing.
                                                Ok(list) if list.is_empty() => {
                                                    EitherOf3::B(
                                                        view! {
                                                            <Alert>
                                                                <AlertTitle>"Aucun service réservable"</AlertTitle>
                                                                <AlertDescription>
                                                                    "Créez d'abord un service pour pouvoir lui associer une séance. "
                                                                    <a
                                                                        href="/admin/services"
                                                                        class="underline underline-offset-4"
                                                                    >
                                                                        "Gérer les services"
                                                                    </a>
                                                                </AlertDescription>
                                                            </Alert>
                                                        },
                                                    )
                                                }
                                                Ok(list) => {
                                                    // Falls back to the first one, both
                                                    // for a creation and for a session
                                                    // whose workshop has since been
                                                    // turned into one for structures.
                                                    let (value, label) = selected
                                                        .filter(|(slug, _)| {
                                                            list.iter().any(|service| &service.slug == slug)
                                                        })
                                                        .unwrap_or_else(|| {
                                                            (list[0].slug.clone(), list[0].label.clone())
                                                        });

                                                    EitherOf3::C(
                                                        view! {
                                                            <Select
                                                                class="w-full max-w-sm"
                                                                name="service".to_string()
                                                                default_value=value
                                                                default_label=label
                                                            >
                                                                <SelectTrigger id="service">
                                                                    <SelectValue placeholder="Service"/>
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    <SelectGroup>
                                                                        {list
                                                                            .into_iter()
                                                                            .map(|service| {
                                                                                view! {
                                                                                    <SelectOption
                                                                                        value=service.slug
                                                                                        label=service.label.clone()
                                                                                    >
                                                                                        {service.label}
                                                                                    </SelectOption>
                                                                                }
                                                                            })
                                                                            .collect::<Vec<_>>()}
                                                                    </SelectGroup>
                                                                </SelectContent>
                                                            </Select>
                                                        },
                                                    )
                                                }
                                            }
                                        })
                                    }}
                                </Transition>
                            </div>

                            <div class="grid gap-3">
                                <Label r#for="date">"Date et heure"</Label>
                                <DateTimeField
                                    id="date"
                                    name="date"
                                    value=session
                                        .as_ref()
                                        .map(|s| s.date_input.clone())
                                        .unwrap_or_default()
                                />
                            </div>

                            <div class="grid gap-3">
                                <Label r#for="theme">"Thème"</Label>
                                <Transition fallback=|| {
                                    view! {
                                        <p class="text-sm text-muted-foreground">"Chargement…"</p>
                                    }
                                }>
                                    {move || {
                                        let selected = selected_theme.clone();
                                        Suspend::new(async move {
                                            match themes.await {
                                                Err(error) => {
                                                    EitherOf3::A(
                                                        view! {
                                                            <Alert variant=AlertVariant::Destructive>
                                                                {user_message(&error)}
                                                            </Alert>
                                                        },
                                                    )
                                                }
                                                // Nothing to pick from: point at the page that
                                                // fixes it rather than show a dropdown that
                                                // could not post anything.
                                                Ok(list) if list.is_empty() => {
                                                    EitherOf3::B(
                                                        view! {
                                                            <Alert>
                                                                <AlertTitle>"Aucun thème"</AlertTitle>
                                                                <AlertDescription>
                                                                    "Créez d'abord un thème pour pouvoir l'associer à une séance. "
                                                                    <a
                                                                        href="/admin/themes"
                                                                        class="underline underline-offset-4"
                                                                    >
                                                                        "Gérer les thèmes"
                                                                    </a>
                                                                </AlertDescription>
                                                            </Alert>
                                                        },
                                                    )
                                                }
                                                Ok(list) => {
                                                    // Falls back to the first theme, both for a
                                                    // creation and for a session whose theme has
                                                    // since been renamed away.
                                                    let (value, label) = selected
                                                        .filter(|(id, _)| {
                                                            list.iter().any(|theme| &theme.id == id)
                                                        })
                                                        .unwrap_or_else(|| {
                                                            (list[0].id.clone(), list[0].name.clone())
                                                        });

                                                    EitherOf3::C(
                                                        view! {
                                                            <Select
                                                                class="w-full max-w-sm"
                                                                name="theme_id".to_string()
                                                                default_value=value
                                                                default_label=label
                                                            >
                                                                <SelectTrigger id="theme">
                                                                    <SelectValue placeholder="Thème"/>
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    <SelectGroup>
                                                                        {list
                                                                            .into_iter()
                                                                            .map(|theme| {
                                                                                view! {
                                                                                    <SelectOption
                                                                                        value=theme.id
                                                                                        label=theme.name.clone()
                                                                                    >
                                                                                        {theme.name}
                                                                                    </SelectOption>
                                                                                }
                                                                            })
                                                                            .collect::<Vec<_>>()}
                                                                    </SelectGroup>
                                                                </SelectContent>
                                                            </Select>
                                                        },
                                                    )
                                                }
                                            }
                                        })
                                    }}
                                </Transition>
                            </div>

                            // One block, so a change to either field -- typed, or
                            // stepped with the buttons, whose clicks bubble up here --
                            // refreshes the preview of what visitors will pay.
                            <div
                                class="grid gap-6"
                                on:input=move |_| refresh_preview()
                                on:click=move |_| refresh_preview()
                            >
                                <div class="grid gap-3">
                                    <Label r#for="price">"Prix (€)"</Label>
                                    <NumberField
                                        id="price"
                                        name="price"
                                        min=0.0
                                        step=0.5
                                        required=true
                                        value=initial_price
                                    />
                                </div>

                                <div class="grid gap-3">
                                    <Label r#for="promo_percent">"Promo (%)"</Label>
                                    <NumberField
                                        id="promo_percent"
                                        name="promo_percent"
                                        min=0.0
                                        max=f64::from(MAX_PROMO_PERCENT)
                                        step=1.0
                                        value=f64::from(initial_promo)
                                    />
                                    <p class="text-xs text-muted-foreground">
                                        "0 = pas de promo. Prix affiché aux visiteurs : "
                                        <span class="font-medium text-foreground">{move || preview.get()}</span>
                                        ". Le prix barré doit être un prix réellement pratiqué."
                                    </p>
                                </div>
                            </div>

                            <div class="grid gap-3">
                                <Label r#for="max_persons">"Nombre de places (personnes)"</Label>
                                <NumberField
                                    id="max_persons"
                                    name="max_persons"
                                    min=1.0
                                    required=true
                                    value=session
                                        .as_ref()
                                        .map(|s| f64::from(s.max_persons))
                                        .unwrap_or(8.0)
                                />
                            </div>

                        </div>

                        {move || {
                            error
                                .get()
                                .map(|message| {
                                    view! {
                                        <Alert variant=AlertVariant::Destructive>{message}</Alert>
                                    }
                                })
                        }}

                        <div class="flex gap-2">
                            <Button>"Enregistrer"</Button>
                            <Button
                                variant=ButtonVariant::Ghost
                                attr:r#type="button"
                                on:click=move |_| on_cancel()
                            >
                                "Annuler"
                            </Button>
                        </div>
                    </div>
                </ActionForm>
            </CardContent>
        </Card>
    }
}

/// Confirmation asked before a session is dropped.
#[component]
fn DeleteConfirmation(
    action: ServerAction<DeleteSession>,
    session: SessionView,
    on_cancel: impl Fn() + 'static + Send + Sync + Copy,
) -> impl IntoView {
    let id = session.id.clone();

    // Reported here rather than at the top of the page, where the admin is no
    // longer looking: a refusal belongs beside the button that drew it.
    let failure = move || {
        action
            .value()
            .get()
            .and_then(|outcome| outcome.err())
            .map(|error| user_message(&error))
    };

    // Neither scrolled to nor focused: this panel opens in the row right under the
    // button that asked for it, already in view.
    view! {
        <div class="p-4 rounded-md border border-border bg-surface">
            <p class="font-medium">
                {format!(
                    "Supprimer la séance du {} ({}, {}) ?",
                    session.date_label,
                    session.service_label,
                    session.theme_name,
                )}
            </p>

            <div class="mt-3">
                <AffectedBookings session_id=id.clone()/>

                <ActionForm action=action>
                    <input type="hidden" name="id" value=id/>
                    <div class="flex gap-2">
                        <Button variant=ButtonVariant::Destructive>
                            "Oui, supprimer la séance"
                        </Button>
                        <Button
                            variant=ButtonVariant::Ghost
                            attr:r#type="button"
                            on:click=move |_| on_cancel()
                        >
                            "Annuler"
                        </Button>
                    </div>
                </ActionForm>
            </div>

            {move || {
                failure()
                    .map(|message| {
                        view! {
                            <Alert variant=AlertVariant::Destructive class="mt-3">
                                {message}
                            </Alert>
                        }
                    })
            }}
        </div>
    }
}

/// The loud warning shown when a session already carries bookings.
///
/// Renders nothing at all when nobody has signed up, so a routine change is not
/// dressed up as a dangerous one.
#[component]
fn AffectedBookings(session_id: String) -> impl IntoView {
    let contacts = Resource::new(
        move || session_id.clone(),
        |id| async move { session_contacts(id).await },
    );

    view! {
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                match contacts.await {
                    Err(_) => EitherOf3::A(()),
                    Ok(people) if people.is_empty() => EitherOf3::B(()),
                    Ok(people) => {
                        let total: u32 = people.iter().map(|person| person.persons).sum();
                        let rows = people
                            .iter()
                            .map(|person| {
                                view! {
                                    <li>
                                        <span class="font-medium">{person.name.clone()}</span>
                                        // Skipped when absent: the address is
                                        // optional, the phone number is not.
                                        {(!person.email.is_empty())
                                            .then(|| {
                                                let email = person.email.clone();
                                                view! {
                                                    " · "
                                                    <a
                                                        href=format!("mailto:{email}")
                                                        class="underline underline-offset-4"
                                                    >
                                                        {email.clone()}
                                                    </a>
                                                }
                                            })}
                                        " · "
                                        <a
                                            href=format!("tel:{}", person.phone.replace(' ', ""))
                                            class="underline underline-offset-4"
                                        >
                                            {person.phone.clone()}
                                        </a>
                                        {format!(" · {} pers.", person.persons)}
                                    </li>
                                }
                            })
                            .collect::<Vec<_>>();

                        EitherOf3::C(
                            view! {
                                <Alert variant=AlertVariant::Destructive class="mb-6">
                                    <AlertTitle class="text-base">
                                        "⚠ Opération dangereuse"
                                    </AlertTitle>
                                    <AlertDescription>
                                        <p class="mb-2">
                                            {format!(
                                                "{} réservation(s), soit {total} personne(s), portent déjà sur cette séance. Pensez à contacter les personnes concernées.",
                                                people.len(),
                                            )}
                                        </p>
                                        <ul class="space-y-1 list-disc list-inside">{rows}</ul>
                                    </AlertDescription>
                                </Alert>
                            },
                        )
                    }
                }
            })}
        </Transition>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn session() -> SessionView {
        SessionView {
            id: "651d1f0a0000000000000001".to_owned(),
            service_slug: "aperos-creatifs".to_owned(),
            service_label: "Apéros créatifs".to_owned(),
            service_description: String::new(),
            service_path: "/services/aperos-creatifs".to_owned(),
            date_label: "dimanche 5 juillet 2026 à 14h00".to_owned(),
            date_input: "2026-07-05T14:00".to_owned(),
            theme_id: "651d1f0a00000000000000aa".to_owned(),
            theme_name: "Aquarelle".to_owned(),
            photo_url: String::new(),
            price: 35.0,
            promo_percent: 0,
            max_persons: 8,
            booked_persons: 2,
            min_persons: 1,
        }
    }

    /// A second session, to tell which row a panel opened under.
    fn other() -> SessionView {
        SessionView {
            id: "651d1f0a0000000000000002".to_owned(),
            date_label: "lundi 6 juillet 2026 à 10h00".to_owned(),
            date_input: "2026-07-06T10:00".to_owned(),
            ..session()
        }
    }

    /// What only the deletion panel says.
    const CONFIRMATION: &str = "Supprimer la séance du";

    fn table_html(rows: Vec<SessionView>) -> String {
        table_html_while(rows, Editing::None)
    }

    /// The table as it renders while the admin is in the middle of something, which
    /// is what puts a deletion panel between two rows.
    fn table_html_while(rows: Vec<SessionView>, editing: Editing) -> String {
        // A deletion panel owns a `Resource`, and nothing else in this table does.
        crate::pages::admin::init_test_executor();

        Owner::new().with(|| {
            let editing = RwSignal::new(editing);
            let delete = ServerAction::<DeleteSession>::new();
            view! { <SessionTable rows=rows editing=editing delete=delete/> }.to_html()
        })
    }

    /// Where in the string `needle` sits, so the order of two things in the rendered
    /// markup can be asserted.
    fn at(html: &str, needle: &str) -> usize {
        html.find(needle)
            .unwrap_or_else(|| panic!("{needle} is missing: {html}"))
    }

    #[test]
    fn the_confirmation_opens_under_the_row_it_concerns() {
        let html = table_html_while(vec![session(), other()], Editing::Deleting(session()));

        assert_eq!(html.matches(CONFIRMATION).count(), 1, "not exactly one: {html}");
        assert!(
            at(&html, "dimanche 5 juillet") < at(&html, CONFIRMATION),
            "the panel should follow its row: {html}"
        );
        assert!(
            at(&html, CONFIRMATION) < at(&html, "lundi 6 juillet"),
            "and come before the next one: {html}"
        );
    }

    #[test]
    fn a_table_nobody_is_deleting_from_carries_none() {
        let html = table_html(vec![session(), other()]);

        assert!(!html.contains(CONFIRMATION), "nothing should be asked: {html}");
    }

    /// A column added to the header without touching `COLUMNS` would box the panel
    /// into part of the width, which nothing else would catch.
    #[test]
    fn the_confirmation_spans_every_column() {
        let html = table_html_while(vec![session()], Editing::Deleting(session()));

        let columns = html.matches(r#"data-name="TableHead""#).count();
        assert_eq!(COLUMNS, columns.to_string(), "the panel spans {COLUMNS} of {columns}: {html}");
        assert!(html.contains(&format!(r#"colspan="{COLUMNS}""#)), "{html}");
    }

    /// The workshop and theme dropdowns are both fetched now, so what a test can
    /// see of this form is the fields around them -- and that they are there at all
    /// is what the server function's parameter list depends on.
    #[test]
    fn the_creation_form_carries_the_fields_the_server_expects() {
        // Two dropdowns are fetched, so the form owns two `Resource`s.
        crate::pages::admin::init_test_executor();

        let html = Owner::new().with(|| {
            // Bound out here: `view!` would read the turbofish as a tag.
            let action = ServerAction::<SaveSession>::new();
            let error: Signal<Option<String>> = Signal::derive(|| None);

            view! {
                <SessionForm action=action session=None error=error on_cancel=|| {}/>
            }
            .to_html()
        });

        assert!(html.contains("Nouvelle séance"), "the title should say so: {html}");
        assert!(html.contains("Promo (%)"), "the discount field is unlabelled: {html}");
        assert!(html.contains("pas de promo"), "nor is 0 explained: {html}");

        for field in ["date", "price", "promo_percent", "max_persons"] {
            assert!(
                html.contains(&format!(r#"name="{field}""#)),
                "{field} is not posted: {html}"
            );
        }
        // The labels stand where the two fetched dropdowns will land. Matched on
        // what they point at rather than on their wording, which is one rename away
        // from making this pass on unrelated markup.
        for field in ["service", "theme"] {
            assert!(
                html.contains(&format!(r#"for="{field}""#)),
                "no label for {field}: {html}"
            );
        }
    }
}
