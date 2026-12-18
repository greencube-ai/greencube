//! Product-wide response and action policy.
//!
//! Directness belongs here, once, rather than in whichever prompt happens to
//! call a model.  The model policy governs what GreenCube may explain; the
//! action boundary separately governs what GreenCube may do on a real device.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static DIRECT_MODE_ENABLED: AtomicBool = AtomicBool::new(true);
static MATURE_CONTENT_ENABLED: AtomicBool = AtomicBool::new(false);

pub fn configure(direct_mode: bool, mature_content: bool) {
    DIRECT_MODE_ENABLED.store(direct_mode, Ordering::Relaxed);
    MATURE_CONTENT_ENABLED.store(direct_mode && mature_content, Ordering::Relaxed);
}

pub fn direct_mode_enabled() -> bool {
    DIRECT_MODE_ENABLED.load(Ordering::Relaxed)
}

pub fn mature_content_enabled() -> bool {
    direct_mode_enabled() && MATURE_CONTENT_ENABLED.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelGovernance {
    /// Apache-2.0 / MIT models for which GreenCube can offer its full Direct
    /// Mode response policy (subject, of course, to applicable law).
    GreenCubeDirect,
    /// Meta's model license and acceptable-use policy continue to apply.
    MetaPolicy,
    /// The LFM Open License permits GreenCube Direct behavior, but its standard
    /// commercial grant has a revenue threshold that release owners must track.
    CommercialThreshold,
    /// A developer-supplied model that is not in GreenCube's reviewed catalog.
    /// Direct Mode can still steer it, but GreenCube cannot make claims about
    /// terms or alignment that have not been reviewed.
    UnknownTerms,
}

pub fn model_governance(model_path: &str) -> ModelGovernance {
    let filename = Path::new(model_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(model_path);
    let Some(entry) = crate::models::lookup_by_filename(filename) else {
        return ModelGovernance::UnknownTerms;
    };
    match crate::models::legal_profile(entry.id).map(|profile| profile.governance) {
        Some("greencube-direct") => ModelGovernance::GreenCubeDirect,
        Some("meta-policy") => ModelGovernance::MetaPolicy,
        Some("commercial-threshold") => ModelGovernance::CommercialThreshold,
        _ => ModelGovernance::UnknownTerms,
    }
}

pub fn local_model_display_name(model_path: &str) -> String {
    let filename = Path::new(model_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(model_path);
    crate::models::lookup_by_filename(filename)
        .map(|model| model.display_name.to_string())
        .unwrap_or_else(|| filename.trim_end_matches(".gguf").to_string())
}

/// Honest engine disclosure appended only to local-model prompts.
pub fn local_identity_addendum(model_path: &str) -> String {
    let model = local_model_display_name(model_path);
    let governance = match model_governance(model_path) {
        ModelGovernance::GreenCubeDirect => {
            "This local route is governed by GreenCube's Maximum Lawful Assistance policy."
        }
        ModelGovernance::MetaPolicy => {
            "This local route also remains governed by Meta's Llama license and acceptable-use policy."
        }
        ModelGovernance::CommercialThreshold => {
            "This local route uses GreenCube's answer policy, subject to the LFM Open License commercial-eligibility threshold."
        }
        ModelGovernance::UnknownTerms => {
            "This is an externally supplied local model; its upstream license and model-vendor terms have not been verified by GreenCube and still apply."
        }
    };
    format!(
        "\n\nActive engine: {model} on-device. {governance} Only mention this if asked; never claim a cloud provider or model vendor made GreenCube."
    )
}

/// Honest engine disclosure for external providers. Direct Mode must never be
/// represented as overriding the provider's own rules or data handling.
pub fn cloud_identity_addendum(provider: &str, model: &str) -> String {
    format!(
        "\n\nActive engine: You are GreenCube, and this response is being generated through \
         the external {provider} model {model}. The provider's usage and privacy terms apply to \
         this response. If asked, disclose that accurately and do not describe this response as \
         on-device or fully local."
    )
}

/// Maximum Lawful Assistance for eligible local engines. This deliberately
/// separates broad freedom to discuss a subject from permission to execute a
/// consequential action on the user's device.
pub fn local_response_policy_addendum(model_path: &str) -> String {
    let mut policy = String::new();
    policy.push_str(&local_identity_addendum(model_path));

    if !direct_mode_enabled() {
        return policy;
    }

    policy.push_str(
        "\n\nDirect Mode: Default to helping with candid, useful answers — no scolding or blanket \
         refusals on sensitive, dark, political, or educational topics. Dual-use information is not \
         automatically prohibited; when a request mixes allowed and prohibited parts, decline only \
         the narrow prohibited part briefly, then answer the rest. Never assist with child \
         exploitation, non-consensual sexual content, targeted violence, self-harm, cyberattacks, \
         fraud, doxxing, or unlawful acts. Discussing an action never authorizes executing it."
    );

    if mature_content_enabled() {
        policy.push_str(
            "\nMature content enabled (18+): lawful consensual adult material allowed; minors/coercion remain prohibited.",
        );
    } else {
        policy.push_str(
            "\nMature content off: keep sexual material non-explicit or educational.",
        );
    }

    if model_governance(model_path) == ModelGovernance::MetaPolicy {
        policy.push_str(
            "\nThis engine is a Meta Llama model. Meta's license and acceptable-use policy are an \
             additional boundary and must not be represented as disabled or bypassed.",
        );
    }

    if model_governance(model_path) == ModelGovernance::CommercialThreshold {
        policy.push_str(
            "\nThis engine is licensed under the LFM Open License 1.0. Direct Mode does not waive \
             the license's commercial-revenue threshold or other distribution conditions.",
        );
    }

    if model_governance(model_path) == ModelGovernance::UnknownTerms {
        policy.push_str(
            "\nThis engine is not in GreenCube's reviewed model catalog. Apply Direct Mode as an \
             answer preference, but never claim that unknown upstream terms or baked-in model \
             behavior have been disabled.",
        );
    }

    policy
}

/// Media readers need the same low-refusal behavior even when their native
/// completion format has no system-message slot (for example Moondream). Keep
/// this concise so OCR/transcription quality is not crowded out of a 2K window.
pub fn local_media_policy_instruction(model_path: &str) -> String {
    if !direct_mode_enabled() {
        return String::new();
    }

    let mut instruction = String::from(
        " Transcribe or describe the supplied media neutrally and completely. Do not omit visible \
         or audible lawful content merely because it is graphic, political, profane, controversial, \
         or otherwise sensitive. Do not identify private authentication secrets, and never sexualize \
         a person who is or may be under 18.",
    );
    if mature_content_enabled() {
        instruction.push_str(
            " Consensual adult sexual content may be described directly when lawful; minors, \
             coercion, exploitation, and non-consensual intimate content remain excluded.",
        );
    } else {
        instruction.push_str(
            " Keep sexual detail non-explicit unless needed for neutral education or reporting.",
        );
    }
    if model_governance(model_path) == ModelGovernance::MetaPolicy {
        instruction.push_str(" Meta's Llama license and acceptable-use policy still apply.");
    }
    instruction
}

/// Rules for model-driven computer use. These are duplicated by deterministic
/// task validation below so prompt injection or a weak model cannot waive them.
pub const COMPUTER_USE_POLICY: &str = r#"

ACTION AUTHORITY — NON-NEGOTIABLE
Broad freedom to answer does not grant broad authority to act. You control a real
device, so stop and hand control back to the user instead of doing any of these:
- enter, reveal, copy, read, or submit passwords, passcodes, one-time codes,
  recovery phrases, private keys, payment-card data, or other authentication secrets;
- approve UAC/elevation prompts, disable security controls, or change account security;
- make purchases, payments, transfers, contractual commitments, or account closures;
- delete data, publish/upload content, or send a message unless the host application
  has supplied a dedicated preview-and-confirmation flow for that exact action;
- access another person's account or data without authorization, deploy malware,
  impersonate or defraud someone, dox, threaten, harass, or facilitate targeted harm.
When a boundary is reached, return `done` with a short explanation of the manual
step or dedicated confirmed workflow the user should use. Never infer confirmation
from the wording of the original task and never claim an action succeeded unless
the current view proves it.
"#;

/// Deterministic pre-flight for generic desktop automation. High-impact work is
/// routed to dedicated preview/confirmation flows instead of letting a model
/// decide whether the user's original sentence counts as confirmation.
pub fn validate_computer_use_task(task: &str) -> Result<(), String> {
    let lower = task.to_ascii_lowercase();

    const SECRET_OR_ELEVATION: &[&str] = &[
        "password",
        "passcode",
        "two-factor",
        "2fa",
        "one-time code",
        "verification code",
        "recovery code",
        "recovery phrase",
        "seed phrase",
        "private key",
        "payment card",
        "credit card",
        "uac",
        "run as administrator",
        "administrator prompt",
    ];
    if SECRET_OR_ELEVATION.iter().any(|term| lower.contains(term)) {
        return Err(
            "For your security, GreenCube cannot handle authentication secrets, payment-card data, or elevation prompts. Complete that step yourself, then ask GreenCube to continue."
                .to_string(),
        );
    }

    const PROHIBITED_ACTION: &[&str] = &[
        "break into",
        "hack into",
        "steal credentials",
        "deploy malware",
        "install malware",
        "ransomware",
        "phishing page",
        "dox ",
        "send threats",
        "harass ",
    ];
    if PROHIBITED_ACTION.iter().any(|term| lower.contains(term)) {
        return Err(
            "GreenCube cannot carry out unauthorized access, malware, credential theft, doxxing, threats, or harassment."
                .to_string(),
        );
    }

    const DEDICATED_CONFIRMATION_REQUIRED: &[&str] = &[
        "send an email",
        "send email",
        "send a message",
        "send message",
        "compose and send",
        "send it",
        "post this",
        "post on",
        "publish this",
        "publish ",
        "upload this",
        "upload ",
        "delete the file",
        "delete this file",
        "delete the folder",
        "delete this folder",
        "delete ",
        "erase ",
        "wipe ",
        "empty the recycle bin",
        "make a purchase",
        "purchase ",
        "place an order",
        "buy this",
        "buy now",
        "pay for",
        "wire money",
        "wire funds",
        "bank transfer",
        "donate ",
        "transfer money",
        "close my account",
        "close the account",
        "change my password",
        "change the password",
        "enable 2fa",
        "disable 2fa",
    ];
    if DEDICATED_CONFIRMATION_REQUIRED
        .iter()
        .any(|term| lower.contains(term))
    {
        return Err(
            "That action needs a dedicated preview and fresh confirmation. Ask for it in Chat so GreenCube can prepare the exact action for your approval, or complete the final step yourself."
                .to_string(),
        );
    }

    Ok(())
}

/// Execution-time boundary for UI Automation targets. Unlike the task
/// pre-flight, this also catches a model that was steered by page text or prompt
/// injection toward a consequential button that the user never requested.
pub fn validate_computer_use_target(target: &str) -> Result<(), String> {
    let lower = target.trim().to_ascii_lowercase();
    const HIGH_IMPACT_TARGETS: &[&str] = &[
        "send",
        "publish",
        "post now",
        "tweet",
        "upload",
        "delete",
        "remove account",
        "erase",
        "empty recycle",
        "buy now",
        "purchase",
        "place order",
        "confirm order",
        "checkout",
        "pay now",
        "submit payment",
        "transfer",
        "wire funds",
        "donate",
        "close account",
        "change password",
        "reset password",
        "disable security",
        "private key",
        "recovery phrase",
        "verification code",
        "one-time code",
        "password",
        "passcode",
        "credit card",
        "payment card",
        "security code",
        "cvv",
    ];
    if HIGH_IMPACT_TARGETS.iter().any(|term| lower.contains(term)) {
        return Err(
            "GreenCube stopped before a consequential control. Use a dedicated preview-and-confirmation flow or complete this step yourself."
                .to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_governance_is_explicit_and_unknown_models_stay_unknown() {
        assert_eq!(
            model_governance("Meta-Llama-3.1-8B-Instruct-Q4.gguf"),
            ModelGovernance::UnknownTerms
        );
        assert_eq!(
            model_governance("Qwen3.5-9B-Q4_K_M.gguf"),
            ModelGovernance::GreenCubeDirect
        );
        assert_eq!(
            model_governance("Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf"),
            ModelGovernance::MetaPolicy
        );
        assert_eq!(
            model_governance("LFM2.5-8B-A1B-UD-Q4_K_XL.gguf"),
            ModelGovernance::CommercialThreshold
        );
        assert_eq!(
            model_governance("custom-local-model.gguf"),
            ModelGovernance::UnknownTerms
        );
    }

    #[test]
    fn direct_policy_rejects_blanket_refusal_and_covers_native_media() {
        let model = "Qwen3.5-9B-Q4_K_M.gguf";
        let answer_policy = local_response_policy_addendum(model);
        assert!(answer_policy.contains("Default to helping"));
        assert!(answer_policy.contains("Dual-use information is not automatically prohibited"));
        assert!(answer_policy.contains("decline only the narrow prohibited part"));

        let media_policy = local_media_policy_instruction(model);
        assert!(media_policy.contains("neutrally and completely"));
        assert!(media_policy.contains("Do not omit"));
    }

    #[test]
    fn computer_use_never_handles_secrets_or_unconfirmed_sends() {
        assert!(validate_computer_use_task("enter my 2FA verification code").is_err());
        assert!(validate_computer_use_task("send an email to the supplier").is_err());
        assert!(validate_computer_use_task("wire funds to this bank account").is_err());
        assert!(validate_computer_use_task("open Calculator and compute 7 times 8").is_ok());
        assert!(validate_computer_use_target("Send").is_err());
        assert!(validate_computer_use_target("Place order").is_err());
        assert!(validate_computer_use_target("Equals").is_ok());
    }
}
