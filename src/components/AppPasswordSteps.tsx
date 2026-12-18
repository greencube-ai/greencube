import type { ReactNode } from "react";
import { t } from "../i18n";

/// Making an app password, in short steps for the address typed: where people stop is not
/// knowing where to click (Hector, 17 Nov: "super easy setup"). Before an address is typed it
/// says what an app password is and shows Gmail's steps, never an empty form (Hector, 29 Nov).
/// Used by the chat's connect card and by Settings > Connections.
export default function AppPasswordSteps({ domain, spanish }: { domain: string; spanish: boolean }) {
  const typed = domain.includes(".");
  const es = spanish;
  const link = (href: string) => (
    <a href={href} target="_blank" rel="noreferrer" className="underline">
      {href.replace("https://", "")}
    </a>
  );
  let steps: ReactNode[];
  if (!typed || /^(gmail|googlemail)\./.test(domain)) {
    steps = [
      <>{es ? "Activa la verificación en dos pasos: " : t("Turn on 2-Step Verification: ")}{link("https://myaccount.google.com/security")}</>,
      <>{es ? "Abre Contraseñas de aplicaciones, escribe GreenCube y pulsa Crear: " : t("Open App passwords, type GreenCube, press Create: ")}{link("https://myaccount.google.com/apppasswords")}</>,
      <>{es ? "Pega aquí las 16 letras." : t("Paste the 16 letters here.")}</>,
    ];
  } else if (/^(icloud|me|mac)\./.test(domain)) {
    steps = [
      <>{es ? "Entra en tu cuenta de Apple: " : t("Sign in to your Apple account: ")}{link("https://account.apple.com")}</>,
      <>{es ? "Inicio de sesión y seguridad → Contraseñas específicas de apps → +, escribe GreenCube." : t("Sign-In and Security → App-Specific Passwords → +, type GreenCube.")}</>,
      <>{es ? "Pega aquí la contraseña." : t("Paste the password here.")}</>,
    ];
  } else if (/^(yahoo|ymail|rocketmail)\./.test(domain)) {
    steps = [
      <>{es ? "Abre la seguridad de tu cuenta: " : t("Open your account security: ")}{link("https://login.yahoo.com/account/security")}</>,
      <>{es ? "Genera una contraseña de aplicación y llámala GreenCube." : t("Generate an app password and call it GreenCube.")}</>,
      <>{es ? "Pega aquí la contraseña." : t("Paste the password here.")}</>,
    ];
  } else if (/^(outlook|hotmail|live|msn)\./.test(domain)) {
    return (
      <div className="mt-1 text-[12.5px] text-ink-soft">
        {es ? "Outlook y Hotmail necesitan iniciar sesión con Microsoft; aún no está disponible." : t("Outlook and Hotmail need a Microsoft sign-in, which isn't available yet.")}
      </div>
    );
  } else {
    // A school or work address: most schools are on Google, with Gmail's steps.
    steps = [
      <>{es ? "Si tu escuela o trabajo usa Google, haz una contraseña de aplicación: " : t("If your school or work uses Google, make an app password: ")}{link("https://myaccount.google.com/apppasswords")}</>,
      <>{es ? "Algunas escuelas las desactivan: si no aparece, pregunta a tu escuela o usa tu correo personal." : t("Some schools switch them off: if it isn't there, ask your school or use your personal email.")}</>,
    ];
  }
  const list = (
    <ol className="mt-1 list-decimal space-y-0.5 pl-5 text-[12.5px] text-ink-soft">
      {steps.map((step, i) => (
        <li key={i}>{step}</li>
      ))}
    </ol>
  );
  return (
    <div className="mt-2 text-[12.5px] text-ink-soft">
      <div>
        {es
          ? "Una contraseña de aplicación es un código que tu correo crea solo para GreenCube: nunca ve tu contraseña de verdad. Se hace en un minuto."
          : t("An app password is a code your email makes just for GreenCube, so it never sees your real password. It takes a minute.")}
      </div>
      {!typed && <div className="mt-1 font-semibold">Gmail:</div>}
      {list}
      {!typed && <div className="mt-1">{es ? "¿iCloud, Yahoo u otro? Escribe tu dirección arriba y aquí salen sus pasos." : t("iCloud, Yahoo or another? Type your address above and its steps show here.")}</div>}
    </div>
  );
}
