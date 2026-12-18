// Where the app sends someone who is signed in but has not bought GreenCube.
//
// The licence is matched on EMAIL: the address Stripe records at checkout must
// be the one the person signs in with. Paying with one address and signing in
// with another is the commonest way a paying customer ends up locked out.
//
// So a purchase made from inside the app LOCKS the checkout email to the
// signed-in address (`locked_prefilled_email`, which Stripe documents for
// Payment Links as "an uneditable email address"). Bought this way, a mismatch
// is impossible.
//
// The same Payment Link as site/buy.html. If the link ever changes, change it
// in both places.
import { version } from "../../src-tauri/tauri.conf.json";

export const STRIPE_CHECKOUT_URL = "https://buy.stripe.com/4gMdRb3wh9BV2HUe4m3Nm02";

// Where the sale came from, in the field the site fills with the page
// (`client_reference_id`, letters, digits, - and _ only): "app-0_1_53". Without
// it a purchase made from inside the app looked like a site visit with no
// referrer (Site tab, 30 Nov).
export const CHECKOUT_SOURCE = `app-${version.replace(/[^A-Za-z0-9_-]/g, "_")}`;

export function checkoutUrlFor(email: string | null | undefined): string {
  const params = new URLSearchParams({ client_reference_id: CHECKOUT_SOURCE });
  const address = email?.trim();
  // Stripe ignores an invalid address, but there is no reason to send one.
  if (address && address.includes("@")) params.set("locked_prefilled_email", address);
  return `${STRIPE_CHECKOUT_URL}?${params.toString()}`;
}
