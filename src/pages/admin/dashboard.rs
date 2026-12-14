use leptos::prelude::*;
use leptos_meta::Title;

use crate::components::ui::card::{Card, CardContent, CardDescription, CardHeader, CardTitle};
use crate::pages::admin::AdminShell;

/// Home page of the admin area.
#[component]
pub fn AdminPage() -> impl IntoView {
    view! {
        <Title text="Administration — Bulle Créaline (E.I)"/>

        <AdminShell title="Administration" current="/admin">
            <div class="grid gap-4 md:grid-cols-2">

                // First, because everything else hangs off it: a séance picks a
                // workshop, and the menu and the catalogue list them.
                <Card>
                    <CardHeader>
                        <CardTitle>"Services"</CardTitle>
                        <CardDescription>
                            "Créer et modifier les services : description, déroulement et picto."
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <a href="/admin/services" class="text-sm underline underline-offset-4">
                            "Gérer les services"
                        </a>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>"Séances"</CardTitle>
                        <CardDescription>
                            "Créer, modifier et supprimer les dates proposées à la réservation."
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <a href="/admin/sessions" class="text-sm underline underline-offset-4">
                            "Gérer les séances"
                        </a>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>"Thèmes"</CardTitle>
                        <CardDescription>
                            "Gérer les thèmes, leur nom et leur photo, avant de les associer aux séances."
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <a href="/admin/themes" class="text-sm underline underline-offset-4">
                            "Gérer les thèmes"
                        </a>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>"Réservations"</CardTitle>
                        <CardDescription>
                            "Consulter les inscriptions et y attacher une note interne."
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <a href="/admin/bookings" class="text-sm underline underline-offset-4">
                            "Voir les réservations"
                        </a>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>"Newsletter"</CardTitle>
                        <CardDescription>
                            "Préparer la newsletter du mois : les séances et les adresses de ceux qui l'ont acceptée."
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <a href="/admin/newsletter" class="text-sm underline underline-offset-4">
                            "Générer la newsletter"
                        </a>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>"Mon atelier"</CardTitle>
                        <CardDescription>
                            "Ajouter les photos de l'atelier, avec leur légende et leur ordre d'affichage."
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <a href="/admin/mon-atelier" class="text-sm underline underline-offset-4">
                            "Gérer les photos de l'atelier"
                        </a>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>"QR code"</CardTitle>
                        <CardDescription>
                            "Générer un QR code à partir d'une adresse ou d'un texte, pour un flyer ou une affiche."
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <a href="/admin/qrcode" class="text-sm underline underline-offset-4">
                            "Générer un QR code"
                        </a>
                    </CardContent>
                </Card>

            </div>
        </AdminShell>
    }
}
