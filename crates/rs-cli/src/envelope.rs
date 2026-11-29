//! The `--json` envelope: one JSON document on one line of stdout, with the
//! same keys for every command.

use serde::Serialize;
use serde_json::value::RawValue;

use crate::diagnostic::Diagnostic;
use crate::exit::ExitStatus;

/// Version of the envelope shape. Changes only with a breaking change.
pub const SCHEMA_VERSION: u32 = 1;

/// The envelope. Every key is always present.
#[derive(Debug, Clone, Serialize)]
pub struct Envelope<'a> {
    /// [`SCHEMA_VERSION`].
    pub schema: u32,
    /// Always `"rulesmith"`.
    pub tool: &'static str,
    /// Version of the tool.
    pub version: &'static str,
    /// Command name, `"version"` for `--version`, `"help"` for `--help`,
    /// `None` for an unknown command.
    pub command: Option<&'a str>,
    /// Name of the exit status.
    pub status: &'static str,
    /// The process exit code.
    pub exit_code: u8,
    /// Result of the command, already serialized, so the key order of the
    /// command's own types is kept; its shape belongs to the command.
    /// `None` (JSON `null`) when the command did not get to a result.
    pub result: Option<&'a RawValue>,
    /// Every diagnostic, in the order of the text output.
    pub diagnostics: &'a [Diagnostic],
}

impl<'a> Envelope<'a> {
    /// An envelope for this outcome.
    pub fn new(
        command: Option<&'a str>,
        status: ExitStatus,
        result: Option<&'a RawValue>,
        diagnostics: &'a [Diagnostic],
    ) -> Envelope<'a> {
        Envelope {
            schema: SCHEMA_VERSION,
            tool: "rulesmith",
            version: crate::VERSION,
            command,
            status: status.name(),
            exit_code: status.code(),
            result,
            diagnostics,
        }
    }

    /// The envelope as one line, with the final newline.
    pub fn to_line(&self) -> String {
        match serde_json::to_string(self) {
            Ok(mut line) => {
                line.push('\n');
                line
            }
            // Serializing these types cannot fail (no maps with non-string
            // keys); keep a valid envelope anyway.
            Err(err) => fallback_line(&err.to_string()),
        }
    }
}

fn fallback_line(reason: &str) -> String {
    let diagnostic = Diagnostic::internal(format!("cannot serialize the JSON output: {reason}"));
    let diagnostics = [diagnostic];
    let value = serde_json::json!({
        "schema": SCHEMA_VERSION,
        "tool": "rulesmith",
        "version": crate::VERSION,
        "command": null,
        "status": ExitStatus::Internal.name(),
        "exit_code": ExitStatus::Internal.code(),
        "result": null,
        "diagnostics": diagnostics,
    });
    format!("{value}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-004: keys and their order, also when everything is empty.
    #[test]
    fn us004_envelope_keys() {
        let line = Envelope::new(None, ExitStatus::Usage, None, &[]).to_line();
        assert_eq!(
            line,
            format!(
                "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{}\",\
                 \"command\":null,\"status\":\"usage\",\"exit_code\":2,\
                 \"result\":null,\"diagnostics\":[]}}\n",
                crate::VERSION
            )
        );
    }

    // US-004: the fallback is still a full envelope.
    #[test]
    fn us004_fallback_is_an_envelope() {
        let line = fallback_line("test");
        let value: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        for key in [
            "schema",
            "tool",
            "version",
            "command",
            "status",
            "exit_code",
            "result",
            "diagnostics",
        ] {
            assert!(value.get(key).is_some(), "{key}");
        }
        assert_eq!(value["exit_code"], 70);
    }
}
