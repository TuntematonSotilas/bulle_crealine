//! The newsletter generator, at `/admin/newsletter`.
//!
//! Pick a month, generate, then copy two things into Gmail: the addresses (in Bcc)
//! and the newsletter itself. The newsletter is copied as rendered rich text, not
//! as HTML source, because that is what Gmail's composer accepts on paste.

use std::time::Duration;

use leptos::html;
use leptos::prelude::*;
use leptos_meta::Title;
use wasm_bindgen::JsCast;

use crate::api::newsletter::GenerateNewsletter;
use crate::auth::user_message;
use crate::components::ui::alert::{Alert, AlertVariant};
use crate::components::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::components::ui::card::{Card, CardContent, CardDescription, CardHeader, CardTitle};
use crate::components::ui::label::Label;
use crate::models::newsletter::month_window;
use crate::models::{NewsletterDraft, NewsletterMonth};
use crate::pages::admin::AdminShell;

/// Newsletter generation.
#[component]
pub fn AdminNewsletterPage() -> impl IntoView {
    let generate = ServerAction::<GenerateNewsletter>::new();
    let pending = generate.pending();

    // Named on the buttons so the admin knows which month "current" is.
    let now = time::OffsetDateTime::now_utc();
    // Stored rather than captured: the shell renders its children from a `Fn`.
    let current = StoredValue::new(format!(
        "Mois en cours ({})",
        month_window(now, NewsletterMonth::Current).2
    ));
    let next = StoredValue::new(format!(
        "Mois suivant ({})",
        month_window(now, NewsletterMonth::Next).2
    ));
    let after_next = StoredValue::new(format!(
        "Dans 2 mois ({})",
        month_window(now, NewsletterMonth::AfterNext).2
    ));

    view! {
        <Title text="Newsletter — Administration"/>

        <AdminShell title="Newsletter" current="/admin/newsletter">

            <Card>
                <CardHeader>
                    <CardTitle>"Générer la newsletter"</CardTitle>
                    <CardDescription>
                        "Reprend les séances du mois choisi et les adresses des personnes qui ont accepté la newsletter en réservant."
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <ActionForm action=generate attr:class="flex flex-col gap-4">
                        <fieldset class="flex flex-wrap gap-6">
                            <legend class="mb-3 text-sm font-medium">"Mois"</legend>
                            <MonthChoice
                                value=NewsletterMonth::Current
                                label=current.get_value()
                                checked=false
                            />
                            <MonthChoice
                                value=NewsletterMonth::Next
                                label=next.get_value()
                                checked=true
                            />
                            <MonthChoice
                                value=NewsletterMonth::AfterNext
                                label=after_next.get_value()
                                checked=false
                            />
                        </fieldset>
                        <div>
                            <Button attr:disabled=move || pending.get()>
                                {move || if pending.get() { "Génération…" } else { "Générer" }}
                            </Button>
                        </div>
                    </ActionForm>
                </CardContent>
            </Card>

            {move || match generate.value().get() {
                None => None,
                Some(Err(error)) => Some(
                    view! {
                        <Alert variant=AlertVariant::Destructive>{user_message(&error)}</Alert>
                    }
                    .into_any(),
                ),
                Some(Ok(draft)) => Some(view! { <Draft draft=draft/> }.into_any()),
            }}

        </AdminShell>
    }
}

/// One radio button of the month picker.
#[component]
fn MonthChoice(value: NewsletterMonth, label: String, checked: bool) -> impl IntoView {
    let id = format!("month-{}", value.as_str());

    view! {
        <div class="flex gap-2 items-center">
            <input
                type="radio"
                id=id.clone()
                name="month"
                value=value.as_str()
                checked=checked
                class="size-4 accent-primary"
            />
            <Label r#for=id class="font-normal">{label}</Label>
        </div>
    }
}

/// What was generated: the addresses, then the newsletter, each with its copy
/// button.
#[component]
fn Draft(draft: NewsletterDraft) -> impl IntoView {
    let recipients = draft.recipients.join(", ");
    let count = draft.recipients.len();
    let preview = NodeRef::<html::Div>::new();

    // Which copy just went through, shown for a moment beside its button.
    let copied = RwSignal::new(None::<&'static str>);
    let confirm = move |what: &'static str| {
        copied.set(Some(what));
        set_timeout(move || copied.set(None), Duration::from_secs(2));
    };

    let for_copy = recipients.clone();
    let copy_recipients = move |_| {
        if copy_text(&for_copy) {
            confirm("recipients");
        }
    };
    let copy_newsletter = move |_| {
        if preview.get_untracked().is_some_and(|element| copy_rendered(&element)) {
            confirm("newsletter");
        }
    };

    let summary = match draft.session_count {
        0 => format!("Aucune séance en {}.", draft.month_label),
        1 => format!("1 séance en {}.", draft.month_label),
        n => format!("{n} séances en {}.", draft.month_label),
    };

    view! {
        <Card>
            <CardHeader>
                <CardTitle>"Destinataires"</CardTitle>
                <CardDescription>
                    {match count {
                        0 => "Aucune adresse : personne n'a encore accepté la newsletter.".to_owned(),
                        1 => "1 adresse.".to_owned(),
                        n => format!("{n} adresses."),
                    }}
                    " À coller dans le champ "
                    <strong>"Cci"</strong>
                    ", pour que personne ne voie les adresses des autres."
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <textarea
                    readonly=true
                    rows=4
                    aria-label="Destinataires"
                    class="p-3 w-full text-sm rounded-md border border-input bg-muted"
                    prop:value=recipients
                ></textarea>
                <div class="flex gap-3 items-center">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        attr:r#type="button"
                        attr:disabled=count == 0
                        on:click=copy_recipients
                    >
                        "Copier les adresses"
                    </Button>
                    <Copied shown=Signal::derive(move || copied.get() == Some("recipients"))/>
                </div>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <CardTitle>"Newsletter"</CardTitle>
                <CardDescription>
                    {summary}
                    " Copiez-la puis collez-la dans un nouveau message Gmail : la mise en forme et les liens suivent."
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <div class="flex gap-3 items-center">
                    <Button attr:r#type="button" on:click=copy_newsletter>
                        "Copier la newsletter"
                    </Button>
                    <Copied shown=Signal::derive(move || copied.get() == Some("newsletter"))/>
                </div>
                // Built by our own server, with every database string escaped:
                // see `crate::models::newsletter::newsletter_html`.
                <div node_ref=preview class="overflow-hidden rounded-lg border" inner_html=draft.html></div>
            </CardContent>
        </Card>
    }
}

/// The short confirmation beside a copy button.
#[component]
fn Copied(#[prop(into)] shown: Signal<bool>) -> impl IntoView {
    view! {
        <span role="status" class="text-sm font-medium text-secondary">
            {move || shown.get().then_some("Copié !")}
        </span>
    }
}

/// Puts plain text on the clipboard.
fn copy_text(text: &str) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };

    // The promise is dropped: the clipboard write only fails without a user
    // gesture, and this runs from a click.
    let _ = window.navigator().clipboard().write_text(text);
    true
}

/// Copies an element as rendered rich text, the way selecting it and pressing
/// Ctrl+C would.
///
/// `execCommand("copy")` rather than the async clipboard API: it carries the
/// styles with the selection, which is what keeps the layout when pasting into
/// Gmail, and it works in every browser.
fn copy_rendered(element: &web_sys::HtmlDivElement) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Some(document) = window.document() else {
        return false;
    };
    let Ok(Some(selection)) = window.get_selection() else {
        return false;
    };
    let Ok(range) = document.create_range() else {
        return false;
    };
    if range.select_node_contents(element).is_err() {
        return false;
    }

    let _ = selection.remove_all_ranges();
    let _ = selection.add_range(&range);

    let copied = document
        .dyn_into::<web_sys::HtmlDocument>()
        .ok()
        .and_then(|document| document.exec_command("copy").ok())
        .unwrap_or(false);

    let _ = selection.remove_all_ranges();
    copied
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn the_form_offers_both_months_and_preselects_the_next() {
        crate::pages::admin::init_test_executor();

        let html = Owner::new().with(|| {
            view! {
                <MonthChoice value=NewsletterMonth::Current label="Current".to_owned() checked=false/>
                <MonthChoice value=NewsletterMonth::Next label="Next".to_owned() checked=true/>
            }
            .to_html()
        });

        assert!(html.contains(r#"value="current""#), "{html}");
        assert!(html.contains(r#"value="next""#), "{html}");
        assert_eq!(html.matches("checked").count(), 1, "exactly one month preselected: {html}");
    }

    #[test]
    fn the_draft_lists_the_recipients_and_shows_the_newsletter() {
        let html = Owner::new().with(|| {
            view! {
                <Draft draft=NewsletterDraft {
                    month_label: "janvier 2027".to_owned(),
                    recipients: vec!["a@example.com".to_owned(), "b@example.com".to_owned()],
                    html: "<p>The newsletter</p>".to_owned(),
                    session_count: 3,
                }/>
            }
            .to_html()
        });

        assert!(html.contains("2 adresses"), "{html}");
        assert!(html.contains("Cci"), "no Bcc advice: {html}");
        assert!(html.contains("3 séances en janvier 2027"), "{html}");
        assert!(html.contains("<p>The newsletter</p>"), "the preview is missing: {html}");
    }
}
