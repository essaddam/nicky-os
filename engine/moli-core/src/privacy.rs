//! Credential namespaces shared by discovery, publication and persisted-data repair.
//! These are private inputs, never public points. Ordinary diagnostic `error_code`
//! and `date_code` remain public. Compare decoded property names, not wire bytes.
use crate::Value;
use serde_json::Value as Json;

/// Credential input commands still execute; only their public audit is redacted.
#[must_use]
pub fn private_command_point(point: &str) -> bool {
    point
        .split_once('/')
        .is_some_and(|(_, key)| key == "sign_in")
}

/// Keep the result category and safe diagnostics, without echoed input tokens.
pub fn redact_command_error(point: &str, value: &Value, error: &mut String) {
    if !private_command_point(point) {
        return;
    }
    let Value::Text(input) = value else { return };
    if input.is_empty() {
        return;
    }
    // Alexa trims pasted callbacks before extracting tokens. Cover the audit's
    // original text and those normalized echoes without changing execution.
    let mut fragments = vec![input.to_string(), input.trim().to_owned()];
    for section in input.split(['?', '#']).skip(1) {
        for parameter in section.split('&') {
            let Some((name, raw)) = parameter.split_once('=') else {
                continue;
            };
            if !matches!(
                decode_component(name).as_str(),
                "openid.oa2.authorization_code"
                    | "code"
                    | "access_token"
                    | "refresh_token"
                    | "id_token"
                    | "code_verifier"
                    | "state"
            ) || raw.is_empty()
            {
                continue;
            }
            if fragments.len() + 5 > 64 {
                *error = "[…]".into();
                return;
            }
            fragments.push(raw.to_owned());
            fragments.push(raw.trim().to_owned());
            fragments.push(trim_encoded_component(raw).to_owned());
            let decoded = decode_component(raw);
            fragments.push(decoded.trim().to_owned());
            fragments.push(decoded);
        }
    }
    fragments.sort_unstable();
    fragments.dedup();
    fragments.sort_unstable_by_key(|text| std::cmp::Reverse(text.len()));
    for fragment in fragments {
        if !fragment.is_empty() {
            *error = error.replace(&fragment, "[…]");
        }
    }
}

// Preserve the token's original percent spelling while trimming URL-encoded
// ASCII whitespace. Decoding alone loses that spelling in an encoded echo.
fn trim_encoded_component(mut text: &str) -> &str {
    fn whitespace(text: &str) -> bool {
        ["%09", "%0a", "%0b", "%0c", "%0d", "%20"]
            .iter()
            .any(|encoded| text.eq_ignore_ascii_case(encoded))
    }
    loop {
        let before = text;
        text = text.trim().trim_matches('+');
        if text.get(..3).is_some_and(whitespace) {
            text = &text[3..];
        }
        if let Some(end) = text.len().checked_sub(3)
            && text.get(end..).is_some_and(whitespace)
        {
            text = &text[..end];
        }
        if text == before {
            return text;
        }
    }
}

fn decode_component(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[index + 1..index + 3])
            && let Ok(value) = u8::from_str_radix(hex, 16)
        {
            decoded.push(value);
            index += 3;
            continue;
        }
        decoded.push(if bytes[index] == b'+' {
            b' '
        } else {
            bytes[index]
        });
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub fn redact_command_outcome(point: &str, value: &Value, outcome: &mut crate::Outcome) {
    if let crate::Outcome::Err(error) | crate::Outcome::Pending(error) = outcome {
        redact_command_error(point, value, error);
    }
}

/// Used both before publication and when reading an older journal in memory.
pub fn redact_journal_action(action: &mut crate::Action, outcome: &mut crate::Outcome) {
    if let crate::Action::Command { point, value } | crate::Action::Approval { point, value, .. } =
        action
        && private_command_point(point.as_str())
    {
        redact_command_outcome(point.as_str(), value, outcome);
        *value = Value::Null;
    }
}

mod json_text;

/// Bump when extending the admission predicates; recent storage repairs older files.
pub const VERSION: i64 = 1;

/// Maximum JSON text inspected or restored as a public value.
pub const MAX_JSON_TEXT_BYTES: usize = 4 * 1024 * 1024;

/// Closed credential namespaces, including equivalent separator/case spellings.
/// A whole `pin_code` composite is private, including its non-code members.
const CODE_NAMES: &[&str] = &[
    "actioncode",
    "actionpin",
    "pincode",
    "pincodevalue",
    "keypadcode",
    "usercode",
    "mastercode",
    "accesscode",
    "securitycode",
    "alarmcode",
    "lockcode",
    "inputcode",
    "codeinput",
    "passcode",
    "password",
    "unlockdoor",
];

#[must_use]
pub fn code_property(key: &str) -> bool {
    credential_name(key) || key.split('.').any(credential_name)
}

fn credential_name(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    matches!(normalized.as_str(), "code" | "pin" | "keycode")
        || CODE_NAMES.iter().any(|name| normalized.contains(name))
}

#[must_use]
pub fn code_point(point: &str) -> bool {
    point
        .split_once('/')
        .is_some_and(|(_, key)| code_property(key))
}

/// Objects can otherwise be converted to JSON text by a driver's scalar decoder.
#[must_use]
pub fn private_json(value: &Json) -> bool {
    nested(value, 0)
}

fn nested(value: &Json, depth: usize) -> bool {
    if depth >= 16 {
        return true;
    }
    match value {
        Json::Object(map) => map.iter().any(|(key, value)| {
            code_property(key)
                || (key == "point" && value.as_str().is_some_and(code_point))
                || nested(value, depth + 1)
        }),
        Json::Array(values) => values.iter().any(|value| nested(value, depth + 1)),
        Json::String(text) => inspect_text(text, depth + 1),
        _ => false,
    }
}

/// Inspects borrowed text without constructing an owned JSON tree.
/// JSON-like text that cannot be fully inspected is refused.
#[must_use]
pub fn private_text(text: &str) -> bool {
    inspect_text(text, 0)
}

fn inspect_text(text: &str, depth: usize) -> bool {
    let text = text.trim_start();
    if !text.starts_with(['{', '[', '"']) {
        return false;
    }
    if text.len() > MAX_JSON_TEXT_BYTES {
        return true;
    }
    json_text::inspect(text, depth)
}

#[must_use]
pub fn private_value(value: &Value) -> bool {
    matches!(value, Value::Text(text) if private_text(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_command_audit_masks_trimmed_callback_tokens_without_changing_execution_input() {
        for suffix in [" ", "\n", "\r\n", "\t", " \n\t", "%0A"] {
            for token in ["fixture-private-trimmed", "fixture%2Dprivate%2Dtrimmed"] {
                let callback = format!(
                    "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code={token}"
                );
                let input = Value::from(format!(" \t{callback}{suffix}").as_str());
                let before = input.clone();
                let mut error =
                    format!("HTTP 401 refused fixture-private-trimmed {token} {callback}");
                redact_command_error("fixture:account/sign_in", &input, &mut error);
                assert_eq!(input, before, "redaction changed the execution input");
                assert!(error.contains("HTTP 401 refused"));
                assert!(!error.contains("fixture-private-trimmed"));
                assert!(!error.contains("fixture%2Dprivate%2Dtrimmed"));
                let mut action = crate::Action::Command {
                    point: "fixture:account/sign_in".into(),
                    value: input,
                };
                let mut outcome = crate::Outcome::Err(format!(
                    "HTTP 401 refused fixture-private-trimmed {token}"
                ));
                redact_journal_action(&mut action, &mut outcome);
                let public = serde_json::to_string(&(action, outcome)).unwrap();
                assert!(!public.contains("fixture-private-trimmed"));
                assert!(!public.contains("fixture%2Dprivate%2Dtrimmed"));
                assert!(public.contains("HTTP 401 refused"));
            }
        }
    }

    #[test]
    fn private_command_audit_masks_encoded_and_decoded_tokens_without_changing_result_kind() {
        let value = Value::from(
            "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=fixture%2Dprivate&state=fixture%2Bstate",
        );
        let mut action = crate::Action::Command {
            point: "fixture:account/sign_in".into(),
            value,
        };
        let mut outcome =
            crate::Outcome::Err("HTTP 401 refused fixture-private and fixture+state".into());
        redact_journal_action(&mut action, &mut outcome);
        let crate::Action::Command { value, .. } = action else {
            panic!("wrong action")
        };
        assert_eq!(value, Value::Null);
        let crate::Outcome::Err(error) = outcome else {
            panic!("failure was hidden")
        };
        assert!(error.contains("HTTP 401 refused"));
        assert!(!error.contains("fixture-private") && !error.contains("fixture+state"));
    }

    #[test]
    fn ordinary_commands_and_public_sign_in_challenges_keep_their_audit() {
        for point in ["fixture:lamp/state", "fixture:account/sign_in_url"] {
            let mut action = crate::Action::Command {
                point: point.into(),
                value: Value::from("ordinary text"),
            };
            let before = action.clone();
            let mut outcome = crate::Outcome::Ok;
            redact_journal_action(&mut action, &mut outcome);
            assert_eq!(action, before);
            assert_eq!(outcome, crate::Outcome::Ok);
        }
    }
    #[test]
    fn equivalent_credential_names_and_composites_are_private() {
        for name in [
            "action_code",
            "ActionCode",
            "action-code",
            "action.code",
            "pin_code.user",
            "pin.code.value",
            "ephemeral_pin_code.pincode",
            "unlock_door_with_timeout.pin_code",
            "code",
            "PIN",
            "access_code",
            "settings.pin",
            "settings.code",
            "settings.key_code",
        ] {
            assert!(code_property(name), "credential alias unclassified");
        }
        for name in [
            "battery",
            "error_code",
            "date_code",
            "action_transaction",
            "lock_state",
            "color.x",
            "contact",
            "settings.error_code",
            "settings.date_code",
        ] {
            assert!(!code_property(name), "ordinary property classified private");
        }
        assert!(private_json(
            &serde_json::json!({"outer":[{"action_code":"generated elsewhere"}]})
        ));
        assert!(!private_json(
            &serde_json::json!({"state":"ON","error_code":7})
        ));
    }

    #[test]
    fn borrowed_text_scanner_matches_structural_classification() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let code = format!("0{stamp}");
        for value in [
            serde_json::json!({"nested":[{"settings.pin":code}]}),
            serde_json::json!({"point":"fixture:panel/settings.pin","value":code}),
            serde_json::json!({"value":serde_json::json!({"pin":code}).to_string()}),
            serde_json::json!({"ordinary":[null,true,false,1,-2,1.5,"text"]}),
            serde_json::json!({"settings.error_code":7,"settings.date_code":"ordinary"}),
        ] {
            assert!(
                private_text(&value.to_string()) == private_json(&value),
                "text scanner classification differed"
            );
        }
        assert!(
            private_text(&format!("{{\"p\\u0069n\":\"{code}\"}}")),
            "escaped property was missed"
        );
        let dense = format!("[{}null]", "null,".repeat(400_000));
        assert!(!private_text(&dense), "ordinary dense array rejected");
    }

    #[test]
    fn suspicious_json_text_never_becomes_public_after_a_parse_error() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let code = format!("0{stamp}");
        for text in [
            format!(r#"{{"pin":"{code}","tail":}}"#),
            format!(r#"{{"tail":,"pin":"{code}"}}"#),
            format!(r#"{{"pin":"{code}","n":1e400}}"#),
            format!(r#"{{"n":1e400,"pin":"{code}"}}"#),
            format!(r#"{{"pin":"{code}"}} trailing"#),
        ] {
            assert!(private_text(&text), "uninspectable JSON text was public");
            assert!(
                private_json(&Json::String(text)),
                "outer JSON string lost its privacy guard"
            );
        }
        assert!(
            private_text(r#"{"ordinary":}"#),
            "invalid JSON text must not certify absence of a code"
        );
        for ordinary in ["disarm", r#"{"ordinary":[true,81,"ready"]}"#] {
            assert!(!private_text(ordinary), "valid ordinary text was hidden");
        }
    }
}
