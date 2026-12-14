//! Administration of the "Mon atelier" photos, at `/admin/mon-atelier`.
//!
//! Each photo carries a caption and a display order. Adding one sends a file, so
//! that form needs the WASM bundle, as on [`crate::pages::admin::services`];
//! editing a caption or an order is plain fields, and posts through an
//! `<ActionForm>`.

use leptos::either::Either;
use leptos::prelude::*;
use leptos_meta::Title;
use wasm_bindgen::JsCast;
use web_sys::{FormData, HtmlFormElement};

use crate::api::studio_photos::{
    DeleteStudioPhoto, UpdateStudioPhoto, add_studio_photo, studio_photos,
};
use crate::auth::user_message;
use crate::components::ui::alert::{Alert, AlertVariant};
use crate::components::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::components::ui::card::{Card, CardContent, CardDescription, CardHeader, CardTitle};
use crate::components::ui::input::{Input, InputType};
use crate::components::ui::label::Label;
use crate::components::ui::number_field::NumberField;
use crate::models::{MAX_CAPTION_CHARS, MAX_PHOTO_LABEL, MAX_STUDIO_PHOTOS, StudioPhotoView};
use crate::pages::admin::{AdminShell, row_key};

/// The action posting one photo, which an `<ActionForm>` could not carry.
///
/// Local because a `FormData` is neither `Send` nor `Sync`.
type AddPhotoAction = Action<FormData, Result<(), ServerFnError>>;

/// Studio photo management.
#[component]
pub fn AdminStudioPage() -> impl IntoView {
    let add: AddPhotoAction = Action::new_local(|data: &FormData| {
        let data = data.clone();
        add_studio_photo(data.into())
    });
    let update = ServerAction::<UpdateStudioPhoto>::new();
    let delete = ServerAction::<DeleteStudioPhoto>::new();

    let photos = Resource::new(
        move || (add.version().get(), update.version().get(), delete.version().get()),
        |_| async move { studio_photos().await },
    );

    // Whether the upload form is open. It opens on a button, as a new workshop does
    // on the services page, and closes once the photo is stored; a refused upload
    // leaves it open, with what was typed.
    let adding = RwSignal::new(false);

    Effect::new(move |_| {
        if matches!(add.value().get(), Some(Ok(()))) {
            adding.set(false);
        }
    });

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();

        let Some(form) = ev
            .target()
            .and_then(|target| target.dyn_into::<HtmlFormElement>().ok())
        else {
            return;
        };
        if let Ok(data) = FormData::new_with_form(&form) {
            add.dispatch_local(data);
        }
    };

    let pending = add.pending();
    let add_failure = move || {
        add.value()
            .get()
            .and_then(|outcome| outcome.err())
            .map(|error| user_message(&error))
    };
    let list_failure = move || {
        update
            .value()
            .get()
            .and_then(|outcome| outcome.err())
            .or_else(|| delete.value().get().and_then(|outcome| outcome.err()))
            .map(|error| user_message(&error))
    };

    view! {
        <Title text="Mon atelier — Administration"/>

        <AdminShell title="Mon atelier" current="/admin/mon-atelier">

            {move || {
                if adding.get() {
                    Either::Left(view! {
                        <Card>
                            <CardHeader>
                                <CardTitle>"Ajouter une photo"</CardTitle>
                                <CardDescription>
                                    {format!(
                                        "Les photos s'affichent sur la page « Mon atelier », {MAX_STUDIO_PHOTOS} au maximum.",
                                    )}
                                </CardDescription>
                            </CardHeader>
                            <CardContent>
                                <form on:submit=submit class="flex flex-col gap-4">
                                    <div class="grid gap-3">
                                        <Label r#for="studio-photo">"Photo"</Label>
                                        <Input
                                            r#type=InputType::File
                                            id="studio-photo"
                                            name="photo"
                                            required=true
                                            attr:accept="image/png,image/jpeg,image/webp"
                                        />
                                        <p class="text-sm text-muted-foreground">
                                            {format!("PNG, JPEG ou WebP, {MAX_PHOTO_LABEL} au maximum.")}
                                        </p>
                                    </div>

                                    <div class="grid gap-4 md:grid-cols-[1fr_12rem]">
                                        <div class="grid gap-3">
                                            <Label r#for="studio-caption">"Légende"</Label>
                                            <Input
                                                id="studio-caption"
                                                name="caption"
                                                required=true
                                                attr:maxlength=MAX_CAPTION_CHARS.to_string()
                                            />
                                        </div>

                                        <div class="grid gap-3">
                                            <Label r#for="studio-position">"Ordre d'affichage"</Label>
                                            <NumberField id="studio-position" name="position" min=0.0/>
                                        </div>
                                    </div>
                                    <p class="-mt-2 text-sm text-muted-foreground">
                                        "Du plus petit au plus grand. Laissé vide, la photo se place à la fin."
                                    </p>

                                    <div class="flex flex-wrap gap-2">
                                        <Button attr:disabled=move || pending.get()>
                                            {move || if pending.get() { "Envoi…" } else { "Ajouter" }}
                                        </Button>
                                        <Button
                                            variant=ButtonVariant::Outline
                                            attr:r#type="button"
                                            on:click=move |_| adding.set(false)
                                        >
                                            "Annuler"
                                        </Button>
                                    </div>

                                    {move || {
                                        add_failure()
                                            .map(|message| {
                                                view! {
                                                    <Alert variant=AlertVariant::Destructive>{message}</Alert>
                                                }
                                            })
                                    }}
                                </form>
                            </CardContent>
                        </Card>
                    })
                } else {
                    Either::Right(view! {
                        <div>
                            <Button on:click=move |_| adding.set(true)>"Ajouter une photo"</Button>
                        </div>
                    })
                }
            }}

            <section class="flex flex-col gap-4">
                <h2 class="text-lg font-semibold">"Photos de l'atelier"</h2>

                {move || {
                    list_failure()
                        .map(|message| {
                            view! { <Alert variant=AlertVariant::Destructive>{message}</Alert> }
                        })
                }}

                <Transition fallback=|| {
                    view! { <p class="text-sm text-muted-foreground">"Chargement…"</p> }
                }>
                    {move || Suspend::new(async move {
                        match photos.await {
                            Ok(list) => Either::Left(view! {
                                <PhotoList photos=list update=update delete=delete/>
                            }),
                            Err(error) => Either::Right(view! {
                                <Alert variant=AlertVariant::Destructive>
                                    {user_message(&error)}
                                </Alert>
                            }),
                        }
                    })}
                </Transition>
            </section>

        </AdminShell>
    }
}

/// The photos stored, in display order, each with its caption and order to edit.
#[component]
fn PhotoList(
    photos: Vec<StudioPhotoView>,
    update: ServerAction<UpdateStudioPhoto>,
    delete: ServerAction<DeleteStudioPhoto>,
) -> impl IntoView {
    if photos.is_empty() {
        return Either::Left(view! {
            <p class="text-sm text-muted-foreground">"Aucune photo pour le moment."</p>
        });
    }

    // Keyed on the row's whole content, never diffed by position: see
    // [`crate::pages::admin::row_key`]. An edited photo is rebuilt, so its fields
    // show what was saved.
    let photos = StoredValue::new(photos);
    let tile = move |photo: StudioPhotoView| {
        view! { <PhotoTile photo=photo update=update delete=delete/> }
    };

    Either::Right(view! {
        <ul class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            <For each=move || photos.get_value() key=row_key children=tile/>
        </ul>
    })
}

/// One stored photo: the picture, a form for its caption and order, and a way to
/// drop it.
#[component]
fn PhotoTile(
    photo: StudioPhotoView,
    update: ServerAction<UpdateStudioPhoto>,
    delete: ServerAction<DeleteStudioPhoto>,
) -> impl IntoView {
    // Ids carry the photo's own, so each `<label for>` finds its field among the
    // dozen tiles sharing this document.
    let caption_id = format!("caption-{}", photo.id);
    let position_id = format!("position-{}", photo.id);
    let for_delete = photo.id.clone();

    view! {
        <li class="flex flex-col gap-3 p-3 rounded-lg border border-border">
            <img
                src=photo.url
                alt=photo.caption.clone()
                loading="lazy"
                class="object-cover w-full rounded-md border aspect-4/3"
            />

            <ActionForm action=update attr:class="flex flex-col gap-3">
                <input type="hidden" name="id" value=photo.id/>

                <div class="grid gap-2">
                    <Label r#for=caption_id.clone()>"Légende"</Label>
                    <Input
                        id=caption_id
                        name="caption"
                        required=true
                        attr:maxlength=MAX_CAPTION_CHARS.to_string()
                        attr:value=photo.caption
                    />
                </div>

                <div class="grid gap-2">
                    <Label r#for=position_id.clone()>"Ordre d'affichage"</Label>
                    <NumberField
                        id=position_id
                        name="position"
                        min=0.0
                        required=true
                        value=f64::from(photo.position)
                    />
                </div>

                <div class="flex flex-wrap gap-2">
                    <Button size=ButtonSize::Sm>"Enregistrer"</Button>
                    // Dispatched rather than a form of its own: it would be nested
                    // in the one above, which HTML does not allow.
                    <Button
                        variant=ButtonVariant::Destructive
                        size=ButtonSize::Sm
                        attr:r#type="button"
                        on:click=move |_| {
                            delete.dispatch(DeleteStudioPhoto { id: for_delete.clone() });
                        }
                    >
                        "Supprimer"
                    </Button>
                </div>
            </ActionForm>
        </li>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn photo(id: &str, caption: &str, position: i32) -> StudioPhotoView {
        StudioPhotoView {
            id: id.to_owned(),
            url: format!("/media/studio-photo/{id}"),
            caption: caption.to_owned(),
            position,
        }
    }

    fn list_html(photos: Vec<StudioPhotoView>) -> String {
        crate::pages::admin::init_test_executor();

        Owner::new().with(move || {
            let update = ServerAction::<UpdateStudioPhoto>::new();
            let delete = ServerAction::<DeleteStudioPhoto>::new();

            view! { <PhotoList photos=photos update=update delete=delete/> }.to_html()
        })
    }

    #[test]
    fn an_empty_list_says_so() {
        let html = list_html(Vec::new());

        assert!(html.contains("Aucune photo"), "{html}");
    }

    /// Each tile offers its caption and order for editing, filled in with what is
    /// stored.
    #[test]
    fn each_photo_offers_its_caption_and_order_for_editing() {
        let html = list_html(vec![photo("a1", "The big table", 3)]);

        assert!(html.contains(r#"src="/media/studio-photo/a1""#), "no picture: {html}");
        assert!(html.contains(r#"value="The big table""#), "caption not filled in: {html}");
        assert!(html.contains(r#"name="position""#), "no order field: {html}");
        assert!(html.contains(r#"value="3""#), "order not filled in: {html}");
        assert!(html.contains(r#"name="id" value="a1""#), "the form does not say which photo: {html}");
    }

    /// Two tiles must not share a field id, or a `<label for>` would point at the
    /// first one whichever tile it sits in.
    #[test]
    fn field_ids_are_unique_per_photo() {
        let html = list_html(vec![photo("a1", "One", 1), photo("b2", "Two", 2)]);

        assert!(html.contains(r#"id="caption-a1""#), "{html}");
        assert!(html.contains(r#"id="caption-b2""#), "{html}");
        assert!(html.contains(r#"id="position-a1""#), "{html}");
        assert!(html.contains(r#"id="position-b2""#), "{html}");
    }
}
