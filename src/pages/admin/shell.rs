use icons::LogOut;
use icons::common::IconType;
use icons::leptos::icon_component::LeptosIcon;
use leptos::either::Either;
use leptos::prelude::*;
use leptos_router::components::Redirect;

use crate::auth::{LOGIN_PATH, Logout, admin_email};
use crate::components::ui::button::{Button, ButtonSize, ButtonVariant};

/// The admin pages, with the label and the icon shown in the shell's side menu.
/// Ordered as the work runs: a theme is created, attached to a service, put on a
/// session, and only then booked. The site's own content and the QR code generator
/// stand apart, at the end.
const PAGES: [(&str, &str, IconType); 8] = [
    ("/admin", "Accueil", IconType::House),
    ("/admin/themes", "Thèmes", IconType::Palette),
    ("/admin/services", "Services", IconType::Shapes),
    ("/admin/sessions", "Séances", IconType::CalendarDays),
    ("/admin/bookings", "Réservations", IconType::ClipboardList),
    ("/admin/newsletter", "Newsletter", IconType::Mail),
    ("/admin/mon-atelier", "Mon atelier", IconType::Camera),
    ("/admin/qrcode", "QR code", IconType::QrCode),
];

/// Frame shared by every admin page: a side menu holding the navigation, the
/// logged-in address and the logout button.
///
/// It also re-checks the session. On a page load `admin_guard` has already done
/// that, but Leptos's in-app navigation never reaches the server, so without this
/// a token expiring mid-visit would leave the frame on screen. It is a convenience
/// rather than a barrier: the data itself is guarded by `require_admin` inside each
/// server function.
#[component]
pub fn AdminShell(
    /// Heading of the page being framed.
    #[prop(into)]
    title: String,
    /// Path of that page, to mark the matching navigation link.
    #[prop(into)]
    current: String,
    children: ChildrenFn,
) -> impl IntoView {
    let session = Resource::new(|| (), |_| async move { admin_email().await });

    view! {
        <Transition fallback=|| {
            view! { <p class="text-sm text-muted-foreground">"Chargement…"</p> }
        }>
            {move || {
                let title = title.clone();
                let current = current.clone();
                let children = children.clone();

                Suspend::new(async move {
                    match session.await {
                        Ok(Some(email)) => {
                            Either::Left(
                                view! {
                                    <Frame title=title current=current email=email>
                                        {children()}
                                    </Frame>
                                },
                            )
                        }
                        _ => Either::Right(view! { <Redirect path=LOGIN_PATH/> }),
                    }
                })
            }}
        </Transition>
    }
}

#[component]
fn Frame(
    title: String,
    current: String,
    email: String,
    children: ChildrenFn,
) -> impl IntoView {
    let logout = ServerAction::<Logout>::new();

    let links = PAGES
        .into_iter()
        .map(|(path, label, icon)| {
            let active = path == current;

            view! {
                <a
                    href=path
                    aria-current=if active { "page" } else { "false" }
                    class=if active {
                        "flex gap-2 items-center px-3 py-2 text-sm font-medium rounded-md bg-accent text-accent-foreground"
                    } else {
                        "flex gap-2 items-center px-3 py-2 text-sm font-medium rounded-md text-muted-foreground hover:bg-accent hover:text-accent-foreground"
                    }
                >
                    // Decorative: the label beside it already names the page.
                    <LeptosIcon icon=icon class="size-4 shrink-0" attr:aria-hidden="true"/>
                    {label}
                </a>
            }
        })
        .collect::<Vec<_>>();

    view! {
        // A side menu from `md` up, stacked above the page below it: on a phone a
        // column beside the content would leave the content no room.
        <div class="flex flex-col gap-6 mx-auto max-w-7xl md:flex-row md:items-start">

            <aside class="flex flex-col gap-4 md:sticky md:top-4 md:w-56 md:shrink-0">
                <nav
                    aria-label="Administration"
                    class="flex flex-wrap gap-1 pb-2 border-b md:flex-col md:flex-nowrap md:pb-0 md:border-b-0"
                >
                    {links}
                </nav>

                <div class="flex flex-wrap gap-3 items-center md:flex-col md:items-start md:pt-4 md:border-t">
                    <p class="text-sm break-all text-muted-foreground">{email}</p>
                    <ActionForm action=logout>
                        <Button variant=ButtonVariant::Outline size=ButtonSize::Sm>
                            <LogOut class="size-4" attr:aria-hidden="true"/>
                            "Se déconnecter"
                        </Button>
                    </ActionForm>
                </div>
            </aside>

            <div class="flex flex-col flex-1 gap-6 min-w-0">
                <h1 class="text-2xl font-semibold">{title}</h1>

                {children()}
            </div>

        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::ADMIN_PATH;

    /// Every navigation entry has to be a page that exists, or the shell would link
    /// into the router's fallback.
    #[test]
    fn every_navigation_entry_is_under_the_admin_area() {
        for (path, label, _) in PAGES {
            assert!(path.starts_with(ADMIN_PATH), "{path} is not an admin path");
            assert!(!label.is_empty(), "{path} has no label");
        }
    }

    /// Every menu entry carries an icon, hidden from screen readers since the
    /// label beside it already names the page.
    #[cfg(feature = "ssr")]
    #[test]
    fn every_menu_entry_has_a_decorative_icon() {
        let html = Owner::new().with(|| {
            view! {
                <Frame
                    title="Mon atelier".to_owned()
                    current="/admin/mon-atelier".to_owned()
                    email="admin@example.com".to_owned()
                >
                    "content"
                </Frame>
            }
            .to_html()
        });

        let nav = &html[html.find("<nav").expect("no menu")..html.find("</nav>").expect("menu not closed")];

        assert_eq!(nav.matches("<svg").count(), PAGES.len(), "an entry has no icon: {nav}");
        assert_eq!(nav.matches(r#"aria-hidden="true""#).count(), PAGES.len(), "an icon is not hidden from screen readers: {nav}");
    }
}
