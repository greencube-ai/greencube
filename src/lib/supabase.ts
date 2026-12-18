// Supabase client — account sign-in + paid-entitlement check.
//
// Both values below are the PUBLIC (publishable) tier: they are designed to ship
// in clients, and row-level security on the server is what actually protects the
// data. The secret service_role key is NOT here — it only lives inside the
// Supabase edge function, where Supabase injects it.
import { createClient } from "@supabase/supabase-js";
import { invoke } from "@tauri-apps/api/core";
import {
  entitlementFromResponse,
  shouldCacheEntitlement,
  type EntitlementStatus,
} from "./entitlement";
import { t } from "../i18n";

export type { EntitlementStatus } from "./entitlement";

const SUPABASE_URL = "https://qhrbywqhhqmbvqsjdbgt.supabase.co";
const SUPABASE_PUBLISHABLE_KEY = "sb_publishable_cPSvF7my2rZdTBNv9FsSqQ_m6C7Tsjv";

export const supabase = createClient(SUPABASE_URL, SUPABASE_PUBLISHABLE_KEY, {
  auth: {
    // Desktop app, not a browser tab: use PKCE and don't try to read the session
    // back out of a redirected URL. We persist the session in the webview so the
    // user stays signed in (and we cache the entitlement in the Rust backend for
    // fully-offline launches).
    flowType: "pkce",
    detectSessionInUrl: false,
    persistSession: true,
    autoRefreshToken: true,
  },
});

/** Whether the signed-in user's email has paid — or that we could not find out.
 *  Relies on RLS: the query can only ever return the caller's own row. */
export async function checkEntitlement(): Promise<EntitlementStatus> {
  try {
    const { data, error } = await supabase
      .from("entitlements")
      .select("status")
      .maybeSingle();
    return entitlementFromResponse(data, error);
  } catch {
    // A thrown network failure is the same as an error result: unanswered.
    return "unknown";
  }
}

/** Save a real answer for offline launches. "unknown" writes nothing, so a
 *  licence this computer already knew about survives an outage. */
async function cacheIfKnown(email: string, status: EntitlementStatus): Promise<void> {
  if (!shouldCacheEntitlement(status)) return;
  await invoke("cache_account_entitlement", { email, entitled: status === "active" });
}

/** `status` says what the check found; "unknown" means the licence server
 *  could not be reached, which is NOT the same as not having paid. */
export type SignInResult = { email: string; entitled: boolean; status: EntitlementStatus };

/** Ask again using the session already on this computer — no browser trip.
 *  For "Try again" after an outage, and "Check again" right after buying,
 *  when the payment may not have reached us yet. `email` is null when there
 *  is no session left, and the person has to sign in again. */
export async function recheckEntitlement(): Promise<{
  email: string | null;
  status: EntitlementStatus;
}> {
  const { data } = await supabase.auth.getSession();
  const email = data.session?.user.email ?? null;
  if (!email) return { email: null, status: "unknown" };
  const status = await checkEntitlement();
  await cacheIfKnown(email, status);
  return { email, status };
}

/** Providers we offer a button for.
 *
 *  "azure" is Supabase's name for Microsoft — it covers Hotmail, Outlook and
 *  Live, which was the largest group locked out by Google-only sign-in.
 *
 *  Apple is deliberately absent: it needs a paid Apple Developer account, a
 *  Services ID, and a signing key whose client secret expires every six months.
 *  Adding a button before that exists would only produce a button that fails. */
export type OAuthProvider = "google" | "azure";

const PROVIDER_LABEL: Record<OAuthProvider, string> = {
  google: "Google",
  azure: "Microsoft",
};

/** OAuth sign-in for the desktop app. supabase-js builds the authorize URL
 *  (PKCE); Rust opens the browser and captures the redirect on a localhost
 *  loopback; we then exchange the code for a session and check entitlement. */
export async function signInWithProvider(
  provider: OAuthProvider,
  // Hands the sign-in page's address to the screen before the browser opens, so
  // "The browser didn't open" can offer it to copy into any browser: the
  // listener below is waiting either way.
  onAuthUrl?: (url: string) => void,
): Promise<SignInResult> {
  // 1) Rust binds the loopback and gives us the port to redirect back to.
  const port = await invoke<number>("oauth_loopback_start");
  // 2) supabase-js builds the authorize URL (and stores the PKCE verifier).
  const { data, error } = await supabase.auth.signInWithOAuth({
    provider,
    options: {
      skipBrowserRedirect: true,
      redirectTo: `http://127.0.0.1:${port}`,
      // Microsoft hands back an email only when it is asked for it; without
      // this the session arrives with no address and the entitlement lookup —
      // which is keyed on email — silently matches nothing.
      ...(provider === "azure" ? { scopes: "email openid profile" } : {}),
    },
  });
  if (error || !data?.url) {
    throw new Error(
      error?.message ?? t("Couldn't start {provider} sign-in.", { provider: PROVIDER_LABEL[provider] })
    );
  }
  onAuthUrl?.(data.url);
  // 3) Rust opens the browser and blocks until the redirect carries the code.
  const code = await invoke<string>("oauth_loopback_wait", { authUrl: data.url });
  // 4) Exchange the code for a session (the verifier is in local storage).
  const { data: exchanged, error: exErr } =
    await supabase.auth.exchangeCodeForSession(code);
  if (exErr || !exchanged?.session) {
    // Name the step. "Sign-in couldn't be completed" was true of four different
    // failures, so it told nobody which one they had.
    throw new Error(
      exErr?.message ??
        t("{provider} signed you in, but GreenCube couldn't finish setting up the session.", { provider: PROVIDER_LABEL[provider] })
    );
  }
  const email = exchanged.session.user.email ?? "";
  // 5) Check paid entitlement (RLS scopes the row to this user).
  const status = await checkEntitlement();
  // 6) Cache a real answer so the app works fully offline after this check.
  await cacheIfKnown(email, status);
  return { email, entitled: status === "active", status };
}

/** Email sign-in works for every address there is: Proton, Fastmail, GMX, work
 *  email. It is the only complete answer to "I can't sign in". It depends on
 *  the Supabase project (set up 17 Dec 2026): custom SMTP through Resend (the
 *  built-in mailer sends only to the team, two an hour), BOTH the Magic Link
 *  and the Confirm signup templates sending `{{ .Token }}` (a new address gets
 *  Confirm signup), and a 6-digit code length to match the text below.
 *  Tested that day on a new and an existing account. Turn this off again if any
 *  of those settings is undone: the button would open onto a wall. */
export const EMAIL_CODE_SIGN_IN_ENABLED = true;

/** Send a 6-digit sign-in code to any email address.
 *
 *  Google was the ONLY way in, which meant anyone on Hotmail, Outlook, Proton,
 *  iCloud or a work address could not open an app they had paid for. A code
 *  works for every address and, unlike a magic link, needs no deep link back
 *  into a desktop app — the user reads six digits and types them here.
 *
 *  `shouldCreateUser` is deliberately true: buying and signing in are the same
 *  moment for most people, and entitlement is checked separately below, so an
 *  account with no purchase simply sees the paywall rather than an error that
 *  makes them think their payment failed. */
export async function sendEmailCode(email: string): Promise<void> {
  const { error } = await supabase.auth.signInWithOtp({
    email: email.trim(),
    options: { shouldCreateUser: true },
  });
  if (error) throw new Error(error.message);
}

/** Verify the 6-digit code and finish sign-in.
 *
 *  Mirrors the tail of signInWithGoogle exactly — same entitlement check, same
 *  offline cache — so however someone signs in, what happens next is identical. */
export async function verifyEmailCode(
  email: string,
  code: string
): Promise<SignInResult> {
  const { data, error } = await supabase.auth.verifyOtp({
    email: email.trim(),
    token: code.trim(),
    type: "email",
  });
  if (error || !data?.session) {
    throw new Error(error?.message ?? t("That code didn't work. Check it and try again."));
  }
  const signedInEmail = data.session.user.email ?? email.trim();
  const status = await checkEntitlement();
  await cacheIfKnown(signedInEmail, status);
  return { email: signedInEmail, entitled: status === "active", status };
}

/** Sign the user out (clears the local session + the cached entitlement). */
export async function signOut(): Promise<void> {
  await supabase.auth.signOut();
  await invoke("clear_account_entitlement");
}
