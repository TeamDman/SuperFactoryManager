use facet::Facet;

#[derive(Facet, Clone, Copy, Debug, Eq, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum WorkerPass {
    Types,
    Members,
    Usages,
}

pub(super) const fn worker_pass_name(pass: WorkerPass) -> &'static str {
    match pass {
        WorkerPass::Types => "types",
        WorkerPass::Members => "members",
        WorkerPass::Usages => "usages",
    }
}

pub(super) fn parse_worker_pass(value: &str) -> eyre::Result<WorkerPass> {
    match value {
        "types" => Ok(WorkerPass::Types),
        "members" => Ok(WorkerPass::Members),
        "usages" => Ok(WorkerPass::Usages),
        _ => {
            eyre::bail!("unknown dependency symbol worker pass `{value}`");
        }
    }
}
