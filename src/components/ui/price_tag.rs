use leptos::either::Either;
use leptos::prelude::*;

use crate::models::{discounted_cents, euros};

/// A price as shops show one: the amount charged first, and when a discount
/// applies, the former price struck through and the discount in a chip.
///
/// Takes the raw figures rather than a session so every place that lists a
/// price -- public rows, the booking form, the admin table -- shows the same
/// thing from the same two numbers.
#[component]
pub fn PriceTag(
    /// Price before any discount, in euros.
    price: f64,
    /// Discount in percent; 0 shows the price on its own.
    #[prop(optional)]
    promo_percent: u32,
) -> impl IntoView {
    let original = euros(price);

    if promo_percent == 0 {
        return Either::Left(view! { <span class="text-muted-foreground">{original}</span> });
    }

    let charged = euros(discounted_cents(price, promo_percent) as f64 / 100.0);
    // A true minus sign, and a no-break space so "%" never wraps alone.
    let chip = format!("\u{2212}{promo_percent}\u{a0}%");
    // Struck text is not announced as struck, so a screen reader would read two
    // prices with nothing to tell them apart. It gets the sentence instead.
    let spoken = format!("Prix remisé : {charged}, au lieu de {original}");

    Either::Right(view! {
        <span class="inline-flex flex-wrap gap-1.5 items-center">
            <span class="sr-only">{spoken}</span>
            <span aria-hidden="true" class="font-semibold text-foreground">{charged}</span>
            <del aria-hidden="true" class="text-xs text-muted-foreground">{original}</del>
            <span
                aria-hidden="true"
                class="px-2.5 py-0.5 text-sm font-semibold rounded-full bg-promo text-promo-foreground promo-shine"
            >
                {chip}
            </span>
        </span>
    })
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn render(price: f64, promo_percent: u32) -> String {
        Owner::new().with(|| view! { <PriceTag price=price promo_percent=promo_percent/> }.to_html())
    }

    #[test]
    fn without_a_discount_shows_the_price_alone() {
        let html = render(65.0, 0);

        assert!(html.contains("65 €"), "{html}");
        assert!(!html.contains("<del"), "nothing to strike through: {html}");
        assert!(!html.contains('%'), "no chip without a discount: {html}");
    }

    #[test]
    fn with_a_discount_shows_the_new_price_the_old_one_struck_and_the_chip() {
        let html = render(65.0, 20);

        assert!(html.contains("52 €"), "no discounted price: {html}");
        assert!(html.contains("<del"), "the former price is not struck: {html}");
        assert!(html.contains("65 €"), "no former price: {html}");
        assert!(html.contains("\u{2212}20\u{a0}%"), "no discount chip: {html}");
    }

    /// The struck price means nothing read aloud, so the sentence has to be there.
    #[test]
    fn a_screen_reader_hears_which_price_is_which() {
        let html = render(65.0, 20);

        assert!(html.contains("Prix remisé : 52 €, au lieu de 65 €"), "{html}");
    }
}
