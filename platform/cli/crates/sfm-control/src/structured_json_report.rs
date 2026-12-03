use crate::protocol::SfmControlInvokeClientActionResult;

/// A versioned JSON payload returned by a live-game action, with invocation metadata.
#[derive(Debug)]
pub struct StructuredJsonReport {
    pub json: String,
    pub schema: String,
    pub instance_id: String,
    pub result_code: i32,
    pub feedback: Vec<String>,
}

impl StructuredJsonReport {
    /// Client actions and manager observation use Brigadier's positive-success result code.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        structured_action_exit_code(self.result_code)
    }
}

impl From<SfmControlInvokeClientActionResult> for StructuredJsonReport {
    fn from(result: SfmControlInvokeClientActionResult) -> Self {
        Self {
            json: result.structured_result_json,
            schema: result.structured_result_schema,
            instance_id: result.instance_id,
            result_code: result.result_code,
            feedback: result.feedback,
        }
    }
}

const fn structured_action_exit_code(result_code: i32) -> u8 {
    if result_code > 0 { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structured_action_exit_code_follows_brigadier_success() {
        assert_eq!(structured_action_exit_code(1), 0);
        assert_eq!(structured_action_exit_code(2), 0);
        assert_eq!(structured_action_exit_code(0), 1);
        assert_eq!(structured_action_exit_code(-1), 1);
    }
}
