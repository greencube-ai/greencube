import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t, tr, currentLanguage } from "../../i18n";
import {
  supabase,
  signInWithProvider,
  sendEmailCode,
  verifyEmailCode,
  signOut,
  EMAIL_CODE_SIGN_IN_ENABLED,
  type OAuthProvider,
} from "../../lib/supabase";
import { entitlementFromResponse, shouldCacheEntitlement, type EntitlementStatus } from "../../lib/entitlement";
import { checkoutUrlFor } from "../../lib/checkout";
import { Btn, Card, Chip, Fine, Lead, LinkBtn, PageTitle, Problem, Row, emailUs, rawError } from "./ui";

// "Account": your copy of GreenCube. The licence is read when the page opens:
// first what this PC already knows (works offline), then the licence server
// when there is a session. The email shown is the session's only: the cached
// one could name an account whose session is gone. Before 2026-11-09 the panel never asked on open, so
// people who had paid saw "Signed in" instead of their licence.

/** What get_account_gate returns (commands.rs AccountGate). */
interface AccountGate {
  enforcement_enabled: boolean;
  entitled: boolean;
  email: string | null;
}

const REFUND_DAYS = 15;
const DAY_MS = 24 * 60 * 60 * 1000;

interface Trouble {
  text: string;
  detail?: string;
}

function longDate(date: Date): string {
  try {
    return date.toLocaleDateString(currentLanguage(), { day: "numeric", month: "short", year: "numeric" });
  } catch {
    return date.toLocaleDateString();
  }
}

/** The licence row for this account, with the day it was bought when the
 *  server has it (entitlements.created_at, set once on the first purchase). */
async function readLicence(): Promise<{ status: EntitlementStatus; boughtAt: Date | null }> {
  try {
    const { data, error } = await supabase.from("entitlements").select("status, created_at").maybeSingle();
    const row = (data ?? null) as unknown as { status?: string | null; created_at?: string | null } | null;
    const status = entitlementFromResponse(row, error);
    const stamp = row?.created_at ? new Date(row.created_at) : null;
    return { status, boughtAt: stamp && !Number.isNaN(stamp.getTime()) ? stamp : null };
  } catch {
    return { status: "unknown", boughtAt: null };
  }
}

export default function AccountPage() {
  const [email, setEmail] = useState<string | null>(null);
  const [provider, setProvider] = useState<string | null>(null);
  // What this PC knew before asking anyone (the offline licence).
  const [cachedEntitled, setCachedEntitled] = useState(false);
  const [status, setStatus] = useState<EntitlementStatus | null>(null);
  const [boughtAt, setBoughtAt] = useState<Date | null>(null);
  const [checking, setChecking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Trouble | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [stage, setStage] = useState<"idle" | "email" | "code">("idle");
  const [emailDraft, setEmailDraft] = useState("");
  const [codeDraft, setCodeDraft] = useState("");

  async function check(forEmail: string) {
    setChecking(true);
    const found = await readLicence();
    setStatus(found.status);
    setBoughtAt(found.boughtAt);
    if (shouldCacheEntitlement(found.status)) {
      await invoke("cache_account_entitlement", { email: forEmail, entitled: found.status === "active" }).catch(() => {});
      setCachedEntitled(found.status === "active");
    }
    setChecking(false);
  }

  useEffect(() => {
    let alive = true;
    invoke<AccountGate>("get_account_gate")
      .then((gate) => {
        if (!alive) return;
        setCachedEntitled(gate.entitled);
      })
      .catch(() => {});
    supabase.auth
      .getSession()
      .then(({ data }) => {
        if (!alive) return;
        const user = data.session?.user;
        if (user?.email) {
          setEmail(user.email);
          setProvider(user.app_metadata?.provider ?? null);
          void check(user.email);
        }
      })
      .catch(() => {});
    const { data: sub } = supabase.auth.onAuthStateChange((_event, session) => {
      if (!alive) return;
      setEmail(session?.user.email ?? null);
      setProvider(session?.user.app_metadata?.provider ?? null);
    });
    return () => {
      alive = false;
      sub.subscription.unsubscribe();
    };
    // check only sets state.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function handleSignIn(which: OAuthProvider) {
    setBusy(true);
    setProblem(null);
    try {
      const result = await signInWithProvider(which);
      setEmail(result.email);
      setProvider(which);
      setStatus(result.status);
      if (result.status !== "unknown") setCachedEntitled(result.entitled);
      if (result.email) void check(result.email);
    } catch (error) {
      setProblem({ text: t("Sign-in didn't finish. Nothing changed. Try again."), detail: rawError(error) });
    } finally {
      setBusy(false);
    }
  }

  async function handleSendCode() {
    if (busy) return;
    if (!emailDraft.includes("@")) {
      setProblem({ text: t("Enter your email address.") });
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      await sendEmailCode(emailDraft);
      setStage("code");
    } catch (error) {
      setProblem({ text: t("Couldn't send the code. Nothing changed. Try again."), detail: rawError(error) });
    } finally {
      setBusy(false);
    }
  }

  async function handleVerifyCode() {
    if (busy) return;
    setBusy(true);
    setProblem(null);
    try {
      const result = await verifyEmailCode(emailDraft, codeDraft);
      setEmail(result.email);
      setProvider("email");
      setStatus(result.status);
      if (result.status !== "unknown") setCachedEntitled(result.entitled);
      setStage("idle");
      setCodeDraft("");
      if (result.email) void check(result.email);
    } catch (error) {
      const detail = rawError(error);
      setProblem({
        text: /fetch|network/i.test(detail ?? "")
          ? t("Still can't reach us. Check your internet and try again in a moment.")
          : t("That code didn't work. Check it and try again."),
        detail,
      });
    } finally {
      setBusy(false);
    }
  }

  async function handleSignOut() {
    setBusy(true);
    setProblem(null);
    try {
      await signOut();
      setEmail(null);
      setProvider(null);
      setStatus(null);
      setBoughtAt(null);
      setCachedEntitled(false);
    } catch (error) {
      setProblem({ text: t("Couldn't sign out. You're still signed in. Try again."), detail: rawError(error) });
    } finally {
      setBusy(false);
    }
  }

  async function mailUs() {
    setNote(await emailUs("GreenCube refund"));
  }

  // The server's answer when it gave one; otherwise what this PC knew.
  const active = status === "active" || (status !== "none" && cachedEntitled);
  const refundUntil = boughtAt ? new Date(boughtAt.getTime() + REFUND_DAYS * DAY_MS) : null;
  const refundOpen = !refundUntil || refundUntil.getTime() > Date.now();
  const providerName =
    provider === "google" ? "Google" : provider === "azure" ? "Microsoft" : provider === "email" ? t("your email") : null;

  return (
    <>
      <PageTitle>{t("Account")}</PageTitle>
      <Lead>{t("Your copy of GreenCube.")}</Lead>

      {email ? (
        <Card>
          <Row
            label={<span className="break-all">{email}</span>}
            sub={providerName ? t("Signed in with {provider}", { provider: providerName }) : t("Signed in")}
          >
            <Btn onClick={() => void handleSignOut()} disabled={busy}>
              {t("Sign out")}
            </Btn>
          </Row>
          <Row
            label={t("License")}
            sub={
              checking && status === null
                ? t("Checking…")
                : active
                  ? boughtAt
                    ? t("Active · bought {date} · one-time, yours to keep", { date: longDate(boughtAt) })
                    : t("Active · one-time, yours to keep")
                  : status === "none"
                    ? t("No license on this account yet. If you just bought it, it can take a minute to arrive.")
                    : t("Couldn't reach the license server to check your purchase. Nothing about your license has changed — try again later.")
            }
          >
            {active ? (
              <Chip ok>{t("Active")}</Chip>
            ) : (
              <>
                <Btn onClick={() => void check(email)} disabled={checking}>
                  {checking ? t("Checking…") : t("Check again")}
                </Btn>
                {status === "none" && (
                  <Btn
                    kind="main"
                    onClick={() =>
                      void invoke("open_external_url", { url: checkoutUrlFor(email) }).catch((error) =>
                        setProblem({ text: t("We couldn't open the checkout page."), detail: rawError(error) }),
                      )
                    }
                  >
                    {t("Get GreenCube")}
                  </Btn>
                )}
              </>
            )}
          </Row>
          {active && refundOpen && (
            <Row
              label={t("Changed your mind?")}
              sub={
                refundUntil
                  ? t("Full refund until {date} ({days} days). Just email us.", { date: longDate(refundUntil), days: REFUND_DAYS })
                  : t("Full refund within 15 days of buying. Just email us.")
              }
            >
              <Btn onClick={() => void mailUs()}>{t("Email us")}</Btn>
            </Row>
          )}
          {note && <Fine className="mt-2">{note}</Fine>}
          {problem && <Problem detail={problem.detail}>{problem.text}</Problem>}
        </Card>
      ) : (
        <Card>
          <Row
            label={t("Not signed in")}
            sub={
              cachedEntitled
                ? t("This PC already has your license, so GreenCube keeps working. Sign in to see it here.")
                : t("Sign in to unlock your copy and get product updates. GreenCube runs fully offline after sign-in.")
            }
          />
          <div className="mt-3">
            {stage === "code" ? (
              <>
                <div className="text-[12.5px] leading-snug text-ink-soft">
                  {tr("We sent a 6-digit code to {email}. It can take a minute, and it may land in spam.", {
                    email: <span className="text-ink">{emailDraft}</span>,
                  })}
                </div>
                <div className="mt-2 flex gap-2">
                  <input
                    type="text"
                    inputMode="numeric"
                    autoComplete="one-time-code"
                    value={codeDraft}
                    disabled={busy}
                    onChange={(event) => setCodeDraft(event.target.value.replace(/\s/g, ""))}
                    onKeyDown={(event) => event.key === "Enter" && void handleVerifyCode()}
                    placeholder="123456"
                    aria-label={t("Code")}
                    className="w-[120px] rounded-[10px] border border-[var(--border)] bg-white px-3 py-2 text-[13px] tracking-[0.2em] text-ink outline-none focus:border-[var(--border-selected)]"
                  />
                  <Btn kind="main" onClick={() => void handleVerifyCode()} disabled={busy || codeDraft.length < 6}>
                    {busy ? t("Checking…") : t("Sign in")}
                  </Btn>
                </div>
                <div className="mt-2">
                  <LinkBtn disabled={busy} onClick={() => { setStage("email"); setCodeDraft(""); setProblem(null); }}>
                    {t("Use a different email")}
                  </LinkBtn>
                </div>
              </>
            ) : stage === "email" ? (
              <>
                {/* The purchase is kept under the email given at checkout: another address opens the paywall. */}
                <Fine className="mb-2">{t("Use the email you paid with.")}</Fine>
                <div className="flex gap-2">
                  <input
                    type="email"
                    autoComplete="email"
                    value={emailDraft}
                    disabled={busy}
                    onChange={(event) => setEmailDraft(event.target.value)}
                    onKeyDown={(event) => event.key === "Enter" && void handleSendCode()}
                    placeholder={t("you@example.com")}
                    aria-label={t("Email")}
                    className="min-w-0 flex-1 rounded-[10px] border border-[var(--border)] bg-white px-3 py-2 text-[13px] text-ink outline-none focus:border-[var(--border-selected)]"
                  />
                  <Btn kind="main" onClick={() => void handleSendCode()} disabled={busy}>
                    {busy ? t("Sending…") : t("Send code")}
                  </Btn>
                </div>
                <div className="mt-2">
                  <LinkBtn disabled={busy} onClick={() => { setStage("idle"); setProblem(null); }}>{t("Back")}</LinkBtn>
                </div>
              </>
            ) : (
              <>
                {/* Two equal doors: someone on Hotmail is not a lesser customer. */}
                <div className="flex flex-wrap gap-2">
                  <Btn kind="main" onClick={() => void handleSignIn("google")} disabled={busy}>
                    {busy ? t("Opening browser…") : t("Continue with Google")}
                  </Btn>
                  <Btn onClick={() => void handleSignIn("azure")} disabled={busy}>
                    {t("Continue with Microsoft")}
                  </Btn>
                </div>
                <Fine className="mt-2">{t("Microsoft covers Hotmail, Outlook and Live.")} {t("Use the email you paid with.")}</Fine>
                {EMAIL_CODE_SIGN_IN_ENABLED && (
                  <div className="mt-2">
                    <LinkBtn onClick={() => { setStage("email"); setProblem(null); }}>{t("Use my email address instead")}</LinkBtn>
                  </div>
                )}
              </>
            )}
          </div>
          {problem && <Problem detail={problem.detail}>{problem.text}</Problem>}
        </Card>
      )}
    </>
  );
}
