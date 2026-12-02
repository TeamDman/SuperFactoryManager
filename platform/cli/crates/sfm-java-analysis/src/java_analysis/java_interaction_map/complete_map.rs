use super::JavaInteractionClassificationOutput;
use super::JavaInteractionDomainOutput;
use super::JavaInteractionExceptionOutput;
use super::JavaInteractionOutlinkOutput;
use super::JavaInteractionProjectionOutput;
use super::JavaInteractionReciprocityOutput;
use super::JavaInteractionRegionOutput;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;

pub(super) struct CompleteMap {
    pub(super) domains: Vec<JavaInteractionDomainOutput>,
    pub(super) projections: Vec<JavaInteractionProjectionOutput>,
    pub(super) regions: Vec<JavaInteractionRegionOutput>,
    pub(super) classifications: Vec<JavaInteractionClassificationOutput>,
    pub(super) outlinks: Vec<JavaInteractionOutlinkOutput>,
    pub(super) reciprocity: Vec<JavaInteractionReciprocityOutput>,
    pub(super) exceptions: Vec<JavaInteractionExceptionOutput>,
    pub(super) diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
}
