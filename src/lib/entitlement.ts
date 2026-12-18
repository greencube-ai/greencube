// What one entitlement lookup actually told us.
//
// There are THREE answers, not two. Until 2026-09-22 there were two, and any
// failure — Supabase paused, wifi dropped, a server hiccup — came back as "not
// paid". That answer was then cached, and the launch screen told someone who
// had paid that their account "doesn't have an active license yet", with a
// sign-out button as the only way forward. Found by audit.
//
//   active  — we asked and they have paid.
//   none    — we asked and they have not (no row, or refunded).
//   unknown — we could not ask. Says nothing about whether they paid.
//
// Kept free of the Supabase client so it can be tested on its own.
export type EntitlementStatus = "active" | "none" | "unknown";

/** Read a `select("status").maybeSingle()` result from the entitlements table. */
export function entitlementFromResponse(
  data: { status?: string | null } | null | undefined,
  error: unknown,
): EntitlementStatus {
  // Any error means the question was never answered. RLS filtering someone
  // out is NOT an error — it returns no row — so this cannot hide a real "no".
  if (error) return "unknown";
  return data?.status === "active" ? "active" : "none";
}

/** Only a real answer may be written to the offline cache. "unknown" must never
 *  overwrite a saved "paid" — that is exactly how the lockout happened. */
export function shouldCacheEntitlement(status: EntitlementStatus): boolean {
  return status !== "unknown";
}
