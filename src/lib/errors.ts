// Turning a caught `unknown` into something worth showing a person.
//
// This exists because of a real, wasted debugging session. Microsoft sign-in
// failed with "Sign-in didn't complete." — which was not the reason, it was the
// FALLBACK string, meaning "something threw and we discarded what it said". The
// Rust side had produced a precise message ("Sign-in was cancelled or failed
// (access_denied)"), and the UI dropped it on the floor.
//
// The cause is a Tauri detail that is easy to get wrong everywhere at once:
// `invoke()` rejects with a plain STRING, not an Error. So the usual
//
//     e instanceof Error ? e.message : "something went wrong"
//
// takes the fallback branch for every backend failure there is — exactly the
// cases where the message mattered most. Seventeen call sites had it.
export function errorMessage(error: unknown, fallback: string): string {
  if (typeof error === "string") {
    return error.trim() || fallback;
  }
  if (error instanceof Error) {
    return error.message.trim() || fallback;
  }
  // Supabase and some plugins reject with a bare object carrying a message.
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.trim()) return message.trim();
  }
  return fallback;
}
