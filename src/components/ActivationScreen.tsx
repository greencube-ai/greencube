import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  EMAIL_CODE_SIGN_IN_ENABLED,
  recheckEntitlement,
  sendEmailCode,
  signInWithProvider,
  signOut,
  verifyEmailCode,
  type EntitlementStatus,
  type OAuthProvider,
} from "../lib/supabase";
import { invoke } from "@tauri-apps/api/core";
import { checkoutUrlFor } from "../lib/checkout";
import { errorMessage } from "../lib/errors";
import { LANGUAGES, currentLanguage, loadLanguage, t, tr } from "../i18n";
import TurtleMood, { type Mood } from "./brand/TurtleMood";

// The first screen a new person sees (design 06, approved 2026-11-08): a welcome
// on the left, the unlock on the right. It used to be two screens, a grid of 19
// languages and then a bare wall; the language now starts as the Windows one
// (what the grid pre-selected anyway) with a switch in the corner.
//
// Every state says what happened and what to do next, in plain words, and the
// turtle's mood matches it. Sign in with Google, Microsoft or a code sent to any
// email address, checked once, then GreenCube runs offline.

type View =
  | { kind: "welcome" }
  | { kind: "browser"; provider: OAuthProvider }
  | { kind: "email" }
  | { kind: "code" }
  | { kind: "unlocked"; email: string }
  | { kind: "none"; email: string }
  | { kind: "unreachable"; email: string };

const SUPPORT = "support@greencube.app";

export default function ActivationScreen({
  email,
  onUnlocked,
}: {
  email: string | null;
  onUnlocked: () => void;
}) {
  // Signed in already but not unlocked: say so straight away. "Unknown" is never
  // shown as "you have not paid" (a Supabase hiccup told paying customers that
  // until 2026-09-22): Check again tells the two apart.
  const [view, setView] = useState<View>(email ? { kind: "none", email } : { kind: "welcome" });
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<{ text: string; detail?: string } | null>(null);
  const [authUrl, setAuthUrl] = useState<string | null>(null);
  const [showLink, setShowLink] = useState(false);
  const [copied, setCopied] = useState(false);
  const [name, setName] = useState("");
  const [emailDraft, setEmailDraft] = useState("");
  const [codeDraft, setCodeDraft] = useState("");
  // A sign-in abandoned with "Go back" keeps waiting in the background for up to
  // three minutes; its answer must not land on whatever screen is showing then.
  const attempt = useRef(0);
  // Changing language redraws every word on this screen.
  const [, setLanguageVersion] = useState(0);

  useEffect(() => {
    invoke<string>("get_user_display_name")
      .then((value) => setName(value?.trim() ?? ""))
      .catch(() => {});
  }, []);

  function showResult(signedInAs: string, status: EntitlementStatus) {
    if (status === "active") setView({ kind: "unlocked", email: signedInAs });
    else if (status === "unknown") setView({ kind: "unreachable", email: signedInAs });
    else setView({ kind: "none", email: signedInAs });
  }

  async function handleSignIn(provider: OAuthProvider) {
    const mine = ++attempt.current;
    setProblem(null);
    setAuthUrl(null);
    setShowLink(false);
    setView({ kind: "browser", provider });
    try {
      const result = await signInWithProvider(provider, (url) => {
        if (attempt.current === mine) setAuthUrl(url);
      });
      if (attempt.current !== mine) return;
      showResult(result.email, result.status);
    } catch (e) {
      if (attempt.current !== mine) return;
      const detail = errorMessage(e, "");
      // The browser never opened at all (the listener is still waiting): the
      // link is the way through, so stay on this screen and show it.
      if (/browser|open/i.test(detail) && !/timed out/i.test(detail)) {
        setShowLink(true);
        setProblem({ text: t("Your browser didn't open. Copy the link above into any browser to sign in."), detail });
        return;
      }
      setView({ kind: "welcome" });
      setProblem({
        text: /timed out/i.test(detail)
          ? t("Signing in took too long, so we stopped waiting. Try again when you're ready.")
          : t("Signing in didn't finish. Nothing was changed. Try again, or use the other button."),
        detail: detail || undefined,
      });
    }
  }

  function handleGoBack() {
    attempt.current++;
    setView({ kind: "welcome" });
    setProblem(null);
    setShowLink(false);
  }

  // While a code is being sent or checked, the address and the ways out are
  // locked: the code belongs to the address it was sent to, and a late answer
  // must not land on another screen or break a Google sign-in started since.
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
      setCodeDraft("");
      setView({ kind: "code" });
    } catch (e) {
      setProblem({ text: t("Couldn't send the code. Nothing changed. Try again."), detail: errorMessage(e, "") || undefined });
    } finally {
      setBusy(false);
    }
  }

  async function handleVerifyCode() {
    if (busy || codeDraft.length < 6) return;
    setBusy(true);
    setProblem(null);
    try {
      const result = await verifyEmailCode(emailDraft, codeDraft);
      showResult(result.email, result.status);
    } catch (e) {
      const detail = errorMessage(e, "");
      setProblem({
        text: /fetch|network/i.test(detail)
          ? t("Still can't reach us. Check your internet and try again in a moment.")
          : t("That code didn't work. Check it and try again."),
        detail: detail || undefined,
      });
    } finally {
      setBusy(false);
    }
  }

  function showStep(kind: "welcome" | "email") {
    setProblem(null);
    setView({ kind });
  }

  // Ask again with the session already on this computer: no browser. Covers the
  // outage, and the person who signs in seconds after paying.
  async function handleCheckAgain() {
    setBusy(true);
    setProblem(null);
    try {
      const result = await recheckEntitlement();
      if (!result.email) {
        setView({ kind: "welcome" });
        setProblem({ text: t("Your sign-in has expired. Please sign in again.") });
        return;
      }
      showResult(result.email, result.status);
      if (result.status === "none") {
        setProblem({ text: t("Still nothing on this email. If you've only just paid, give it a minute.") });
      } else if (result.status === "unknown") {
        setProblem({ text: t("Still can't reach us. Check your internet and try again in a moment.") });
      }
    } catch (e) {
      setProblem({ text: t("We couldn't check just now. Try again in a moment."), detail: errorMessage(e, "") || undefined });
    } finally {
      setBusy(false);
    }
  }

  // Checkout with the email LOCKED to the address they are signed in with, so
  // the purchase lands where GreenCube looks for it.
  function handleBuy(forEmail: string) {
    setProblem(null);
    invoke("open_external_url", { url: checkoutUrlFor(forEmail) }).catch((e) =>
      setProblem({ text: t("We couldn't open the checkout page."), detail: errorMessage(e, "") || undefined }),
    );
  }

  async function handleUseAnother() {
    setBusy(true);
    setProblem(null);
    try {
      await signOut();
      setView({ kind: "welcome" });
    } finally {
      setBusy(false);
    }
  }

  function copyLink() {
    if (!authUrl) return;
    void navigator.clipboard?.writeText(authUrl).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    });
  }

  async function changeLanguage(code: string) {
    await loadLanguage(code);
    invoke("set_tray_words", { open: t("Open GreenCube"), quit: t("Quit") }).catch(() => {});
    setLanguageVersion((n) => n + 1);
  }

  const mood: Mood =
    view.kind === "welcome" ? "wave"
    : view.kind === "browser" || view.kind === "email" || view.kind === "code" ? "wait"
    : view.kind === "unlocked" ? "cheer"
    : "sad";

  return (
    <div className="relative grid h-screen grid-cols-[1.1fr_1fr] overflow-hidden bg-cream text-ink">
      <div className="gc-grain" aria-hidden="true" />

      {/* The welcome: what they just bought, before anything is asked of them. */}
      <section
        className="relative z-[1] flex flex-col overflow-hidden border-r border-[var(--divider)] px-11 py-8"
        style={{ background: "linear-gradient(180deg, #EEF2E4 0%, var(--cream) 70%)" }}
      >
        <div className="text-[20px] text-[var(--logo)]" style={{ fontFamily: "var(--serif)" }}>
          GreenCube
        </div>
        <h1 className="mt-12 text-[44px] leading-[1.12]" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
          {tr("Welcome to {br}your {own} AI.", {
            br: <br />,
            own: <em className="text-[var(--m-sage-deep)]">{t("own")}</em>,
          })}
        </h1>
        <p className="mt-3.5 max-w-[380px] text-[15px] leading-relaxed text-ink-soft">
          {t("It lives on this computer. No limits, no subscription, and what you say stays here.")}
        </p>
        <Hills />
        <div className="absolute bottom-11 left-[56%] z-[2] w-[150px]">
          <TurtleMood mood={mood} />
        </div>
      </section>

      {/* The unlock. */}
      <section className="relative z-[1] flex flex-col overflow-y-auto px-12 py-6">
        <LanguageSwitch onChange={changeLanguage} />
        <div className="my-auto animate-fade-up" key={view.kind}>
          {view.kind === "welcome" && (
            <>
              <Heading>{t("One step to unlock your copy")}</Heading>
              <Sub>{t("Sign in with the email you bought GreenCube with. We check it once.")}</Sub>
              <ProviderButton provider="google" dark onClick={() => handleSignIn("google")} />
              <ProviderButton provider="azure" onClick={() => handleSignIn("azure")} />
              {EMAIL_CODE_SIGN_IN_ENABLED && (
                <SecondaryButton onClick={() => showStep("email")}>{t("Use my email address instead")}</SecondaryButton>
              )}
              <div className="mt-6 flex flex-col gap-2.5">
                <PromiseLine title={t("Checked once.")} text={t("After this, GreenCube works fully offline.")} />
                <PromiseLine title={t("Your chats never leave this PC.")} text={t("Signing in only checks your purchase.")} />
                <PromiseLine title={t("15 days to change your mind.")} text={t("Full refund, no questions.")} />
              </div>
              <Fine>
                {t("Microsoft covers Hotmail, Outlook and Live.")} <SupportLink />
              </Fine>
            </>
          )}

          {view.kind === "browser" && (
            <>
              <Heading>{t("Finish signing in in your browser")}</Heading>
              <Sub>{t("We opened a page in your browser. Sign in there, then come back here. This window will notice by itself.")}</Sub>
              <Card className="flex items-center gap-3">
                <span className="gc-wait-dots" aria-hidden="true"><span /><span /><span /></span>
                <span className="text-[13.5px] text-ink-soft">{t("Waiting for your browser…")}</span>
              </Card>
              {showLink && authUrl ? (
                <Card>
                  <div className="text-[13px] text-ink-soft">{t("Copy this link into any browser:")}</div>
                  <div className="mt-2 flex gap-2">
                    <input
                      readOnly
                      value={authUrl}
                      onFocus={(e) => e.currentTarget.select()}
                      className="min-w-0 flex-1 rounded-lg border border-[var(--border)] bg-[var(--surface-sunken)] px-2.5 py-1.5 text-[12px] text-ink-soft"
                    />
                    <button type="button" onClick={copyLink} className="cursor-pointer rounded-lg border-0 bg-ink-rich px-3 text-[12.5px] text-white">
                      {copied ? t("Copied") : t("Copy")}
                    </button>
                  </div>
                </Card>
              ) : (
                <SecondaryButton onClick={() => setShowLink(true)} disabled={!authUrl}>
                  {t("The browser didn't open")}
                </SecondaryButton>
              )}
              <Fine>
                {tr("Changed your mind? {back}", {
                  back: <LinkButton onClick={handleGoBack}>{t("Go back")}</LinkButton>,
                })}
              </Fine>
            </>
          )}

          {view.kind === "email" && (
            <>
              <Heading>{t("One step to unlock your copy")}</Heading>
              <Sub>{t("Use the email you paid with.")}</Sub>
              <TextField
                type="email"
                autoComplete="email"
                value={emailDraft}
                onChange={setEmailDraft}
                disabled={busy}
                onEnter={() => void handleSendCode()}
                placeholder={t("you@example.com")}
                label={t("Email")}
              />
              <PrimaryButton onClick={() => void handleSendCode()} disabled={busy}>
                {busy ? t("Sending…") : t("Send code")}
              </PrimaryButton>
              <Fine>
                <LinkButton onClick={() => showStep("welcome")} disabled={busy}>{t("Back")}</LinkButton>
              </Fine>
            </>
          )}

          {view.kind === "code" && (
            <>
              <Heading>{t("One step to unlock your copy")}</Heading>
              <Sub>
                {tr("We sent a 6-digit code to {email}. It can take a minute, and it may land in spam.", {
                  email: <b className="font-medium text-ink">{emailDraft.trim()}</b>,
                })}
              </Sub>
              <TextField
                type="text"
                inputMode="numeric"
                autoComplete="one-time-code"
                value={codeDraft}
                onChange={(value) => setCodeDraft(value.replace(/\s/g, ""))}
                disabled={busy}
                onEnter={() => void handleVerifyCode()}
                placeholder="123456"
                label={t("Code")}
              />
              <PrimaryButton onClick={() => void handleVerifyCode()} disabled={busy || codeDraft.length < 6}>
                {busy ? t("Checking…") : t("Sign in")}
              </PrimaryButton>
              <Fine>
                <LinkButton onClick={() => showStep("email")} disabled={busy}>{t("Use a different email")}</LinkButton>
              </Fine>
            </>
          )}

          {view.kind === "unlocked" && (
            <>
              <Heading>{name ? t("Unlocked. Welcome, {name}.", { name }) : t("Unlocked. Welcome.")}</Heading>
              <Sub>{t("This copy of GreenCube is yours now. Next we pick the best engine for this PC; it takes a minute to set up.")}</Sub>
              <PrimaryButton onClick={onUnlocked}>{t("Let's set it up")}</PrimaryButton>
              <Fine>{t("Signed in as {email}", { email: view.email })}</Fine>
            </>
          )}

          {view.kind === "none" && (
            <>
              <Heading>{t("We can't find a purchase for this email")}</Heading>
              <Sub>
                {tr("You're signed in as {email}, and there's no GreenCube on it yet.", {
                  email: <b className="font-medium text-ink">{view.email}</b>,
                })}
              </Sub>
              <Card className="text-[13.5px] leading-relaxed text-ink-soft">
                <b className="font-medium text-ink">{t("Just paid?")}</b> {t("It can take a minute to arrive. Press Check again.")}
                <br />
                <b className="font-medium text-ink">{t("Paid with another email?")}</b> {t("Sign in with that one.")}
              </Card>
              <PrimaryButton onClick={handleCheckAgain} disabled={busy}>
                {busy ? t("Checking…") : t("Check again")}
              </PrimaryButton>
              <SecondaryButton onClick={handleUseAnother} disabled={busy}>
                {t("Use another email")}
              </SecondaryButton>
              {/* A quiet link, not a button: some people reading this paid with
                  another address and must not be nudged into paying twice. */}
              <Fine>
                {tr("Haven't bought it yet? {buy} · Stuck? {support}", {
                  buy: (
                    <LinkButton onClick={() => handleBuy(view.email)}>
                      {t("Get GreenCube for {email}", { email: view.email })}
                    </LinkButton>
                  ),
                  support: <SupportLink />,
                })}
              </Fine>
            </>
          )}

          {view.kind === "unreachable" && (
            <>
              <Heading>{t("We can't reach our server right now")}</Heading>
              <Sub>{t("This isn't about your purchase. It's a connection problem, on your side or ours. Check your internet and try again.")}</Sub>
              <PrimaryButton onClick={handleCheckAgain} disabled={busy}>
                {busy ? t("Checking…") : t("Try again")}
              </PrimaryButton>
              <Fine>{tr("Still stuck in a few minutes? {support}", { support: <SupportLink /> })}</Fine>
            </>
          )}

          {problem && (
            <div className="mt-4 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-3.5 py-2.5 text-[13px] leading-snug text-ink">
              {problem.text}
              {problem.detail && (
                <details className="mt-1 text-[11.5px] text-ink-soft">
                  <summary className="cursor-pointer">{t("Details")}</summary>
                  <div className="mt-1 break-words">{problem.detail}</div>
                </details>
              )}
            </div>
          )}
        </div>
      </section>
    </div>
  );
}

function Heading({ children }: { children: ReactNode }) {
  return (
    <h2 className="m-0 text-[28px] leading-tight" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
      {children}
    </h2>
  );
}

function Sub({ children }: { children: ReactNode }) {
  return <p className="mt-2 text-[14px] leading-relaxed text-ink-soft">{children}</p>;
}

function Fine({ children }: { children: ReactNode }) {
  return <p className="mt-4 text-[12.5px] leading-relaxed text-ink-faint">{children}</p>;
}

function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <div className={`mt-5 rounded-[18px] border border-[var(--border)] bg-[var(--surface-card)] px-5 py-4 shadow-[var(--shadow-sm)] ${className}`}>
      {children}
    </div>
  );
}

function PrimaryButton({ children, onClick, disabled }: { children: ReactNode; onClick: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className="mt-4 w-full cursor-pointer rounded-[14px] border-0 bg-ink-rich px-4 py-3 text-[14.5px] text-white shadow-[var(--shadow-sm)] transition-spring hover:brightness-110 active:brightness-95 disabled:opacity-50"
    >
      {children}
    </button>
  );
}

function SecondaryButton({ children, onClick, disabled }: { children: ReactNode; onClick: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className="mt-2.5 w-full cursor-pointer rounded-[14px] border border-[var(--border)] bg-transparent px-4 py-3 text-[14px] text-ink transition-spring hover:border-[var(--border-strong)] disabled:opacity-50"
    >
      {children}
    </button>
  );
}

function TextField({
  label,
  onChange,
  onEnter,
  ...input
}: {
  type: "email" | "text";
  inputMode?: "numeric";
  autoComplete: string;
  value: string;
  placeholder: string;
  disabled: boolean;
  label: string;
  onChange: (value: string) => void;
  onEnter: () => void;
}) {
  return (
    <input
      {...input}
      autoFocus
      aria-label={label}
      onChange={(event) => onChange(event.target.value)}
      onKeyDown={(event) => event.key === "Enter" && onEnter()}
      className="mt-6 w-full rounded-[14px] border border-[var(--border)] bg-[var(--surface-card)] px-4 py-3 text-[15px] text-ink outline-none focus:border-[var(--border-selected)] disabled:opacity-50"
    />
  );
}

function LinkButton({ children, onClick, disabled }: { children: ReactNode; onClick: () => void; disabled?: boolean }) {
  return (
    <button type="button" onClick={onClick} disabled={disabled} className="cursor-pointer border-0 bg-transparent p-0 text-ink-soft underline underline-offset-2 hover:text-ink disabled:cursor-default disabled:opacity-50">
      {children}
    </button>
  );
}

function SupportLink() {
  return (
    <LinkButton onClick={() => void invoke("open_external_url", { url: `mailto:${SUPPORT}` }).catch(() => {})}>
      {SUPPORT}
    </LinkButton>
  );
}

function PromiseLine({ title, text }: { title: string; text: string }) {
  return (
    <div className="flex items-start gap-2.5 text-[13px] leading-snug text-ink-soft">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--m-sage-deep)" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" className="mt-px flex-none" aria-hidden="true">
        <path d="M5 12.5l4.5 4.5L19 7.5" />
      </svg>
      <span>
        <b className="font-semibold text-ink">{title}</b> {text}
      </span>
    </div>
  );
}

function ProviderButton({ provider, dark, onClick }: { provider: OAuthProvider; dark?: boolean; onClick: () => void }) {
  const base = "flex w-full cursor-pointer items-center justify-center gap-3 rounded-[14px] px-4 py-3.5 text-[15px] transition-spring";
  return (
    <button
      type="button"
      onClick={onClick}
      className={
        dark
          ? `${base} mt-6 border-0 bg-ink-rich text-white shadow-[var(--shadow-sm)] hover:brightness-110`
          : `${base} mt-3 border border-[var(--border)] bg-[var(--surface-card)] text-ink hover:border-[var(--border-strong)]`
      }
    >
      {provider === "google" ? <GoogleMark /> : <MicrosoftMark />}
      <span>{provider === "google" ? t("Continue with Google") : t("Continue with Microsoft")}</span>
    </button>
  );
}

function LanguageSwitch({ onChange }: { onChange: (code: string) => void }) {
  const [open, setOpen] = useState(false);
  const here = LANGUAGES.find((language) => language.code === currentLanguage()) ?? LANGUAGES[0];
  return (
    <div className="relative self-end">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface-card)] px-3 py-1.5 text-[12.5px] text-ink-soft"
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
          <circle cx="12" cy="12" r="9" />
          <path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18" />
        </svg>
        {here.name}
        <span className="text-ink-faint">▾</span>
      </button>
      {open && (
        <div className="absolute right-0 top-[calc(100%+6px)] z-10 grid max-h-[60vh] w-[320px] grid-cols-2 gap-1 overflow-y-auto rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-2 shadow-[var(--shadow-md)]">
          {LANGUAGES.map((language) => (
            <button
              key={language.code}
              type="button"
              lang={language.code}
              dir={language.rtl ? "rtl" : undefined}
              onClick={() => {
                setOpen(false);
                onChange(language.code);
              }}
              className={`cursor-pointer rounded-lg border-0 px-2.5 py-1.5 text-left text-[13px] ${
                language.code === here.code ? "bg-ink-rich text-white" : "bg-transparent text-ink hover:bg-[var(--surface-sunken)]"
              }`}
            >
              {language.name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// Pencil-drawn hills along the bottom of the welcome side, with a small sun.
function Hills() {
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-0 h-[250px]" aria-hidden="true">
      <svg className="absolute right-[60px] top-[30px]" width="70" height="70" viewBox="0 0 70 70">
        <circle cx="35" cy="35" r="20" fill="#FAE289" stroke="#3A3936" strokeWidth="1.8" />
      </svg>
      <svg className="absolute bottom-0 left-0" width="100%" height="250" viewBox="0 0 600 250" preserveAspectRatio="none">
        <defs>
          <filter id="gc-pencil">
            <feTurbulence type="fractalNoise" baseFrequency=".03" numOctaves="2" seed="4" />
            <feDisplacementMap in="SourceGraphic" scale="3" />
          </filter>
        </defs>
        <g filter="url(#gc-pencil)" stroke="#3A3936" strokeWidth="1.8" strokeLinejoin="round">
          <path d="M0,150 C120,100 220,120 320,140 C430,160 500,110 600,120 L600,250 L0,250 Z" fill="#C9D9A8" />
          <path d="M0,200 C110,170 230,182 330,196 C450,212 520,186 600,190 L600,250 L0,250 Z" fill="#AFCB7C" />
          <path d="M70 168 v-26 M70 146 c-10-4-12-14-4-18 c2-10 14-10 16-2 c8 2 8 14 -2 18z" fill="#8EA674" />
          <path d="M110 120 l8 -4 l8 4 M128 104 l6 -3 l6 3" fill="none" />
        </g>
      </svg>
    </div>
  );
}

function GoogleMark() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M21.6 12.2c0-.7-.1-1.4-.2-2H12v3.8h5.4a4.6 4.6 0 0 1-2 3v2.5h3.2c1.9-1.7 3-4.3 3-7.3z" fill="#4285F4" />
      <path d="M12 22c2.7 0 5-.9 6.6-2.4l-3.2-2.5c-.9.6-2 1-3.4 1-2.6 0-4.8-1.8-5.6-4.1H3.1v2.6A10 10 0 0 0 12 22z" fill="#34A853" />
      <path d="M6.4 14c-.2-.6-.3-1.3-.3-2s.1-1.4.3-2V7.4H3.1a10 10 0 0 0 0 9.2L6.4 14z" fill="#FBBC05" />
      <path d="M12 5.9c1.5 0 2.8.5 3.8 1.5l2.9-2.9A10 10 0 0 0 3.1 7.4L6.4 10c.8-2.4 3-4.1 5.6-4.1z" fill="#EA4335" />
    </svg>
  );
}

function MicrosoftMark() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true">
      <rect x="2" y="2" width="9.5" height="9.5" fill="#F25022" />
      <rect x="12.5" y="2" width="9.5" height="9.5" fill="#7FBA00" />
      <rect x="2" y="12.5" width="9.5" height="9.5" fill="#00A4EF" />
      <rect x="12.5" y="12.5" width="9.5" height="9.5" fill="#FFB900" />
    </svg>
  );
}
