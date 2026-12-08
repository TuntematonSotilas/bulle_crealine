# Plan — Paiement en ligne Stripe pour les réservations

## Contexte
Aujourd'hui, une réservation (`create_booking`, [src/api/bookings.rs](src/api/bookings.rs)) est enregistrée immédiatement. Aucun paiement n'est encaissé : le règlement se fait sur place. L'objectif est de permettre au client de **payer en ligne la totalité** (prix final de la séance, promo déduite, × nombre de personnes) via Stripe, **au choix** : « Payer en ligne » ou « Payer sur place ». L'admin doit voir le statut de paiement et pouvoir **rembourser depuis l'admin** quand il supprime une réservation payée.

Décisions prises avec l'utilisateur : paiement au choix du client · totalité · remboursement par un bouton dans l'admin.

## Prérequis côté Stripe (à faire par l'utilisatrice, hors code)

**1. Création du compte**
- S'inscrire sur dashboard.stripe.com avec l'e-mail de l'atelier, pays **France**, devise **EUR**, puis activer la **double authentification**.
- Le compte démarre en **mode test** (bascule « Mode test » en haut du dashboard). Tout le développement se fait dans ce mode, sans activation préalable.

**2. Activation du compte (nécessaire pour encaisser réellement)**
Dans *Paramètres → Activer les paiements*, renseigner :
- le type d'entreprise (micro-entreprise / entreprise individuelle, association…), le **SIREN/SIRET** et l'adresse ;
- l'identité de la dirigeante (pièce d'identité, date de naissance), vérification KYC demandée par Stripe ;
- l'activité (« ateliers créatifs / loisirs ») et l'URL du site ;
- l'**IBAN** de virement des fonds, avec un rythme de versement quotidien par défaut, modifiable ;
- le **libellé de relevé bancaire** (ex. `BULLE CREALINE`, 5 à 22 caractères), celui que verra le client sur son relevé.

La validation est souvent immédiate, parfois quelques jours si Stripe demande des justificatifs. Frais indicatifs : environ 1,5 % + 0,25 € par carte européenne standard, à vérifier sur la page tarifs.

**3. Réglages du dashboard**
- *Paramètres → Moyens de paiement* : cartes activées. Apple Pay et Google Pay fonctionnent avec Checkout sans configuration de domaine ; on peut désactiver les autres moyens non souhaités.
- *Paramètres → E-mails clients* : activer les **reçus de paiement** et les **e-mails de remboursement**. **Indispensable** : le site n'envoie aucun e-mail (décision : pas d'envoi par le site), le reçu Stripe sert donc de confirmation pour un paiement en ligne. En mode test, Stripe n'envoie pas ces reçus automatiquement : ils ne partent qu'en mode live.
- *Paramètres → Image de marque* : logo, couleurs et nom affichés sur la page Checkout.
- *Paramètres → Informations publiques* : nom commercial, e-mail et téléphone de support, URL des CGV et de la politique de confidentialité, qui apparaissent sur Checkout.

**4. Clés API** (*Développeurs → Clés API*), à faire **en mode test puis en mode live**
- **Clé secrète** `sk_test_…` / `sk_live_…` à placer dans `STRIPE_SECRET_KEY`. Une **clé restreinte** (`rk_…`) est recommandée, limitée à *Checkout Sessions : écriture* et *Refunds : écriture*, le reste en *aucun accès*.
- La clé publique `pk_…` n'est **pas nécessaire**, puisque Checkout est hébergé par Stripe.
- Les clés ne vont jamais dans le dépôt : uniquement en variables d'environnement de l'hébergeur ou du conteneur Docker.

**5. Webhook**
- **En local** : installer la Stripe CLI, `stripe login`, puis `stripe listen --forward-to localhost:3000/stripe/webhook`. La CLI affiche un `whsec_…` temporaire à placer dans `STRIPE_WEBHOOK_SECRET`.
- **En production** (*Développeurs → Webhooks → Ajouter un endpoint*) :
  - URL : `https://<domaine>/stripe/webhook` ;
  - événements : `checkout.session.completed`, `checkout.session.expired`, `charge.refunded` ;
  - recopier le **secret de signature** `whsec_…` dans `STRIPE_WEBHOOK_SECRET`.
- Créer un endpoint distinct en mode test (préprod) et en mode live : chacun a son propre secret.

**6. Variables d'environnement à fournir au déploiement**
`STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET`, `SITE_URL` (ex. `https://bulle-crealine.fr`, sans `/` final).

**7. Passage en production (checklist)**
Compte activé · clés live en place · endpoint webhook live créé · paiement réel de 1 € puis remboursement depuis l'admin · CGV et politique de confidentialité publiées.

## Approche retenue
**Stripe Checkout (page hébergée par Stripe)** + **webhook**, via la crate **`async-stripe`**. Checkout évite toute saisie de carte sur le site (pas de PCI, 3-D Secure géré par Stripe) et le JS Stripe côté WASM. `async-stripe` fournit des requêtes et des réponses typées (`CreateCheckoutSession`, `CreateRefund`), les clés d'idempotence et la vérification de signature du webhook (`Webhook::construct_event`), qu'on n'a donc pas à écrire à la main.

### Parcours « payer en ligne »
1. Le formulaire envoie `payment: "online" | "on_site"` à `create_booking`.
2. Le serveur fait les mêmes contrôles qu'aujourd'hui (capacité, minimum, doublon). L'e-mail est désormais **obligatoire pour toute réservation**, quel que soit le mode de paiement (voir « Modèle et base »). Pour `online`, c'est aussi l'adresse qui recevra le reçu Stripe. Ensuite, pour `online`, il insère la réservation avec `payment_status = PendingPayment` et `hold_until = now + 35 min`. Les places sont **bloquées** pendant ce délai.
3. Le serveur crée une Checkout Session Stripe (`POST /v1/checkout/sessions`) avec :
   - `line_items[0][price_data]` : `currency=eur`, `unit_amount = session.final_price_cents()` (promo déduite, recalculé côté serveur depuis la séance, jamais pris dans le formulaire), `product_data[name]` = atelier + date, `quantity = persons` ;
   - `client_reference_id` et `metadata[booking_id]` = id de la réservation ;
   - `customer_email` = l'e-mail de la réservation (toujours présent en ligne), rempli d'avance sur Checkout ; `expires_at = now + 30 min` (minimum Stripe), toujours avant `hold_until` ;
   - `success_url = {SITE_URL}/booking/paiement?session_id={CHECKOUT_SESSION_ID}` et `cancel_url = {SITE_URL}/booking/<slug>?session=<id>&paiement=annule`.
4. Le serveur enregistre `stripe_checkout_id` sur la réservation, puis renvoie au client `BookingOutcome::RedirectToPayment(url)`. Le client fait alors `window.location.assign(url)`.
5. Le webhook `checkout.session.completed` fait passer la réservation à `Paid` et enregistre `stripe_payment_intent` et `amount_cents`. Si le client a modifié son e-mail sur Checkout, celui de Stripe (`customer_details.email`) remplace celui de la réservation, puisque c'est là que le reçu a été envoyé.
6. La page de retour `/booking/paiement` appelle un server fn qui **relit la Checkout Session chez Stripe**. Elle peut donc confirmer sans attendre le webhook. Le traitement est idempotent et partagé avec le webhook.

### Parcours « payer sur place »
Il reste identique à aujourd'hui, avec `payment_status = OnSite`.

### Abandons et cas limites
- **Libération des places** : `booked_persons_by_session` ne compte que les réservations non supprimées qui sont `OnSite`/`Paid`, ou `PendingPayment` avec `hold_until > now`.
- **Index unique (session, téléphone)** : une réservation en attente abandonnée bloquerait une nouvelle tentative avec le même téléphone. Pour l'éviter, avant l'insertion, `create_booking` fait un *soft delete* des réservations en attente dont `hold_until` est dépassé sur la séance (`deletion_comment = "Paiement non abouti"`). Le webhook `checkout.session.expired` fait de même. L'index partiel existant (`is_deleted: false`) libère alors la clé.
- **Paiement reçu après l'expiration du blocage** (webhook en retard) : si des places restent, la réservation est réactivée en `Paid`. Sinon, elle est **remboursée automatiquement** et marquée `Refunded` avec un commentaire.
- **Idempotence** : chaque transition est un `update_one` filtré sur le statut attendu. Un même événement rejoué n'a donc aucun effet.

### Mode bêta (admin uniquement)
Le paiement en ligne a **trois états**, choisis par l'admin dans l'administration. Il n'est donc pas nécessaire de redéployer pour l'ouvrir ou le couper :

| Mode | Qui voit « Payer en ligne » | Usage |
| --- | --- | --- |
| **Désactivé** (par défaut) | personne | état initial, ou coupure d'urgence |
| **Bêta** | **seulement l'admin connecté** | essais de bout en bout sur le vrai site, invisibles pour les visiteurs |
| **Ouvert** | tout le monde | mise en production |

- **Stockage** : nouvelle collection `settings` avec un document unique (`_id: "site"`) et un champ `online_payment: "off" | "beta" | "on"`. Un document absent se lit comme `off`. Le réglage est mis en cache en mémoire et invalidé à chaque enregistrement, pour ne pas lire Mongo à chaque page. On n'utilise pas de variable d'environnement : changer de mode ne doit pas imposer un redémarrage.
- **Qui est « admin »** : un visiteur porteur du cookie de session admin, vérifié par `auth::current_admin()` ([src/auth/mod.rs](src/auth/mod.rs)). Le cookie est posé sur `Path=/`, il accompagne donc aussi les pages publiques et les appels de server fn.
- **Règle unique** : une fonction `online_payment_enabled_for_request() -> bool` renvoie `on` ou (`beta` et `current_admin().is_some()`), et faux si Stripe n'est pas configuré. Elle est utilisée à deux endroits :
  1. pour **l'affichage** : `upcoming_offer` (ou `online_payment_available()`) renvoie ce booléen, et le formulaire n'affiche le choix « Payer en ligne » que s'il est vrai ;
  2. pour **l'autorisation** : `create_booking` refuse `payment = online` si elle est fausse, avec le message « Le paiement en ligne n'est pas disponible. ». Masquer le bouton ne suffit pas, car un formulaire peut être posté à la main.
- **Signalement en bêta** : en mode bêta, l'admin voit au-dessus du choix de paiement un bandeau « Bêta : paiement en ligne visible uniquement par vous », suivi de « Mode test Stripe » si la clé commence par `sk_test_`. Cela évite de payer réellement par erreur.
- **Cache** : une page de réservation rendue pour l'admin en bêta diffère de celle des visiteurs. Dans [src/cache.rs](src/cache.rs), une page publique demandée avec le cookie admin reçoit donc `Cache-Control: private, no-store` au lieu de `no-cache`, pour qu'aucun cache partagé ne serve la version admin à un visiteur.
- **Webhook et remboursements** : ils ne dépendent pas du mode. Une réservation payée pendant la bêta, ou juste avant une coupure, est confirmée ou remboursée normalement.
- **Admin** : une nouvelle carte « Paiement en ligne » sur le tableau de bord ([src/pages/admin/dashboard.rs](src/pages/admin/dashboard.rs)) contient :
  - trois boutons radio Désactivé / Bêta / Ouvert, avec une description de chaque mode ;
  - l'état de la configuration Stripe (« clés test », « clés live » ou « non configuré », sans jamais afficher la clé) ;
  - une confirmation au passage à **Ouvert** : « Les visiteurs pourront payer en ligne. Continuer ? » ;
  - un server fn `save_online_payment_mode(mode)` protégé par `require_admin()`.
  
  Si Stripe n'est pas configuré, Bêta et Ouvert sont grisés et une aide renvoie aux prérequis.

### Remboursement (admin)
La suppression d'une réservation `Paid` dans [src/pages/admin/bookings.rs](src/pages/admin/bookings.rs) affiche une case « Rembourser X € au client » (cochée par défaut). Le server fn appelle `POST /v1/refunds` (`payment_intent`) avec une clé d'idempotence `refund-<booking_id>`, puis enregistre `Refunded` + `stripe_refund_id`. Le webhook `charge.refunded` couvre aussi les remboursements faits depuis le dashboard Stripe.

## Fichiers à créer ou modifier

**Configuration**
- `Cargo.toml` : `async-stripe` en dépendance `optional = true`, activée par la feature `ssr` (jamais compilée en WASM). On prend la dernière version publiée, avec le runtime tokio et TLS **rustls** (déjà utilisé par mongodb, pas d'OpenSSL dans l'image Alpine), et uniquement les ressources nécessaires : checkout, refunds et événements webhook. Les noms exacts des features ou des sous-crates (`async-stripe-checkout`, `async-stripe-webhook`… selon la version 0.x ou 1.x) sont à vérifier sur docs.rs au moment de l'ajout. Contrôler ensuite le temps de compilation et un `cargo audit`, dans l'esprit du commit « fix CVE ».
- `src/payment/config.rs` (nouveau) : `StripeConfig::init()/get()` sur le modèle de [src/auth/config.rs](src/auth/config.rs) (`OnceLock`, `required()`), avec `STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET` et `SITE_URL`. Sans configuration, le paiement en ligne est **désactivé** quel que soit le mode choisi dans l'admin, et seul « sur place » est proposé, comme pour l'admin optionnel dans [src/main.rs](src/main.rs).

**Module Stripe** (`src/payment/`, `ssr` uniquement)
- `stripe.rs` : fines enveloppes autour d'`async-stripe` : `create_checkout_session` (`CreateCheckoutSession`, `price_data`, `metadata`, `expires_at`), `retrieve_checkout_session` (`CheckoutSession::retrieve`) et `create_refund` (`CreateRefund` + `RequestStrategy::Idempotent("refund-<id>")`). Un `stripe::Client` unique est gardé dans un `OnceLock` à côté de `StripeConfig`. Les erreurs sont converties via `api::log_failure`, et seul un message générique en français est montré au visiteur.
- `webhook.rs` : handler actix `POST /stripe/webhook`. Il lit le corps brut (`String`/`web::Bytes`, **pas** de désérialisation préalable, sinon la signature ne correspond plus), appelle `Webhook::construct_event(body, stripe_signature, webhook_secret)` (vérification HMAC et tolérance horaire incluses), puis fait un `match` sur `event.type_` / `EventObject` pour `CheckoutSessionCompleted`, `CheckoutSessionExpired` et `ChargeRefunded`. Il répond 400 si la signature est invalide, 200 sinon, y compris pour les événements ignorés. Tests : corps signé avec un secret de test → accepté ; corps altéré ou en-tête absent → 400.
- `fulfil.rs` : `mark_paid(checkout_session)` est la logique partagée entre le webhook et la page de retour (gestion du paiement tardif + auto-remboursement).

**Modèle et base**
- `src/db/settings.rs` (nouveau) et `src/models/settings.rs` : `OnlinePaymentMode { Off, Beta, On }` (serde en minuscules, `Off` par défaut), `get()` mis en cache et `set(mode)`. Un accesseur `settings()` dans [src/db/mod.rs](src/db/mod.rs), sur le modèle de `sessions()`.
- [src/db/booking.rs](src/db/booking.rs) : nouveaux champs `payment_status` (enum sérialisée, `#[serde(default)]` = `OnSite` pour les anciens documents), `hold_until: Option<DateTime>`, `amount_cents: Option<i64>`, `stripe_checkout_id`, `stripe_payment_intent`, `stripe_refund_id`. Nouvelles fonctions : `set_checkout`, `mark_paid`, `release_expired_holds(session_id)`, `mark_refunded`, `find_by_checkout_id`. Le `$match` de `booked_persons_by_session` est adapté.
- [src/db/mod.rs](src/db/mod.rs) `ensure_indexes` : index sur `stripe_checkout_id` et `stripe_payment_intent` (sparse).
- [src/models/booking.rs](src/models/booking.rs) : `BookingRequest` reçoit un champ `payment: PaymentChoice`. **E-mail obligatoire pour toutes les réservations** : nouvelle variante `BookingProblem::MissingEmail` (« Indiquez votre adresse e-mail. »), levée par `validate()` quand l'e-mail est vide. `MalformedEmail` perd sa mention « only ever raised for a non-empty address ». Les commentaires de `BookingDoc.email` (« Optional: a visitor may leave it blank ») sont mis à jour. Les anciennes réservations sans e-mail restent lisibles : seul le formulaire change, pas le format en base. Tests : le test `accepts_a_booking_without_an_email` devient `rejects_a_booking_without_an_email`, et `a_blank_email_normalizes_to_no_email` est revu ou supprimé. Enum `PaymentChoice` (`Online`/`OnSite`) et `PaymentStatus` avec `label()` FR (« Sur place », « Payé en ligne », « Paiement en attente », « Remboursé »), plus `BookingView.payment_status` et `amount_label`.
- [src/models/session.rs](src/models/session.rs) : rien à ajouter, `final_price_cents()` existe déjà (promo incluse, arrondie au centime). Pour un éventuel remboursement, conserver dans la réservation le montant réellement payé (`amount_cents`), car la promo de la séance peut changer ensuite.

**API**
- [src/api/bookings.rs](src/api/bookings.rs) : `create_booking` reçoit un paramètre `payment` et renvoie un enum `BookingOutcome { Confirmed(label), RedirectToPayment(url) }`. Nouveaux server fns : `confirm_payment(checkout_session_id)` (page de retour) et `online_payment_available()`, ou bien un champ ajouté à la réponse de `upcoming_offer`. La suppression admin existante reçoit `refund: bool`.

**Pages**
- [src/pages/booking.rs](src/pages/booking.rs) : un choix radio « Payer en ligne maintenant (X € pour N pers.) » / « Payer sur place », avec un total recalculé en direct sur le nombre de personnes. Le champ e-mail devient toujours `required` et son libellé perd « (facultatif) » (adapter le test de rendu qui vérifie aujourd'hui « Adresse e-mail (facultatif) »). Quand « en ligne » est choisi, une aide s'affiche : « Le reçu de paiement vous sera envoyé à cette adresse. » L'attribut `required` n'est qu'un confort : le contrôle qui fait foi reste côté serveur. Redirection quand le serveur renvoie `RedirectToPayment`. Bandeau « Paiement annulé, votre place n'est pas réservée » si `?paiement=annule`.
- Nouvelle page `src/pages/payment_return.rs`, route `/booking/paiement` dans [src/app.rs](src/app.rs) : états « Paiement confirmé » (réutilise `BookingConfirmed`), « Confirmation en cours » (réessai) et « Échec ». Elle reste `noindex`.
- [src/pages/admin/bookings.rs](src/pages/admin/bookings.rs) : colonne « Paiement » (statut + montant) et case « Rembourser » dans la confirmation de suppression.
- [src/main.rs](src/main.rs) : `StripeConfig::init()` au démarrage et `.route("/stripe/webhook", web::post().to(payment::webhook::handle))` avant `leptos_routes`.

**Légal**
- [src/pages/privacy_policy.rs](src/pages/privacy_policy.rs) : mentionner Stripe comme sous-traitant des données de paiement.
- [src/pages/mentions_legales.rs](src/pages/mentions_legales.rs) : ajouter les conditions de vente et d'annulation. Le droit de rétractation est exclu pour les loisirs à date fixe (art. L221-28 12° du Code de la consommation). Le texte sera **à valider par l'utilisatrice**.

## Ordre de mise en œuvre
0. Copier ce plan à la racine du projet : `d:\projets\bulle_crealine\PLAN_PAIEMENT_STRIPE.md` (contenu identique), puis attendre le feu vert avant de coder.
1. Modèle et base (`payment_status` rétrocompatible + comptage des places), réglage `OnlinePaymentMode` et sa carte admin (mode bêta), avec leurs tests.
2. Ajout d'`async-stripe`, configuration, client et webhook (`construct_event`), avec leurs tests.
3. `create_booking` à deux parcours, page de retour, webhook, logique de règlement partagée.
4. UI du formulaire de réservation.
5. Admin : colonne de paiement et remboursement.
6. Textes légaux et README (variables d'environnement, configuration du webhook dans le dashboard Stripe).

## Conventions
Code, commentaires et tests en anglais. Seules les chaînes affichées restent en français.

## Vérification
- `cargo test --features ssr` : e-mail obligatoire quel que soit le mode de paiement, rétrocompatibilité d'un document sans `payment_status`, filtre de capacité (blocage expiré / actif), montant Stripe = `final_price_cents() × persons`, webhook (signature valide, corps altéré, en-tête absent), rendu du choix de paiement et de la colonne admin.
- Mode bêta :
  - en `off`, personne ne voit l'option ;
  - en `beta`, l'admin connecté la voit avec le bandeau, et une fenêtre de navigation privée (visiteur) ne la voit pas ;
  - un POST manuel de `payment=online` par un visiteur en `beta` est refusé ;
  - en `on`, tout le monde la voit ;
  - l'en-tête `Cache-Control` de la page de réservation est `private, no-store` pour l'admin.
- Tests unitaires : `OnlinePaymentMode` lu comme `off` en l'absence de document, règle `enabled_for(mode, is_admin, stripe_configured)` sur toutes les combinaisons, politique de cache avec ou sans cookie admin.
- Bout en bout en **mode test Stripe** : `cargo leptos watch` avec les clés `sk_test_…`, et `stripe listen --forward-to localhost:3000/stripe/webhook` (Stripe CLI) pour obtenir le `whsec_…`.
  - Réservation sans e-mail : refusée, en ligne comme sur place.
  - Carte `4242 4242 4242 4242` : réservation `Paid`, page de retour confirmée, places décomptées.
  - Carte `4000 0027 6000 3184` (3-D Secure) : authentification, puis `Paid`.
  - Abandon sur Checkout : retour avec bandeau ; après 35 min (ou `stripe trigger checkout.session.expired`), places libérées et nouvelle réservation possible avec le même téléphone.
  - Admin : suppression avec remboursement. Le remboursement apparaît dans le dashboard Stripe et le statut passe à `Refunded`.
  - Parcours « sur place » inchangé. Sans les variables Stripe, l'option en ligne est masquée.
