use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::GraphNode;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::LoaderToolchainPlan;
use crate::jar_build::engine::NodeStatus;
use crate::jar_build::engine::VERSION_MANIFEST_URL;
use std::path::Path;

pub(super) fn build_graph(
    minecraft_version: &str,
    rust_output_jar: &Path,
    dependencies: &[DependencyPlan],
    loader_toolchain: &LoaderToolchainPlan,
) -> Vec<GraphNode> {
    let mut graph = vec![
        graph_ready(
            "resolve-project-config",
            vec!["gradle.properties", "versioned Gradle fragments"],
            vec!["build/sfm-toolchain/state/last-plan.json"],
        ),
        graph_ready(
            "resolve-maven-and-minecraft-inputs",
            vec![
                "Maven repositories",
                VERSION_MANIFEST_URL,
                "sfm-toolchain.lock.json",
            ],
            vec!["$sfm-cache/maven", "$sfm-cache/minecraft"],
        ),
    ];

    if loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        graph.push(graph_planned(
            "execute-neoform-userdev",
            "NeoForm userdev inputs are detected; execution support still needs implementation",
            vec![&loader_toolchain.userdev_coordinate],
            vec!["build/sfm-toolchain/neoform"],
        ));
    } else {
        graph.push(graph_planned(
            "execute-mcp-config-joined",
            "MCPConfig joined runtime inputs will be fingerprinted before execution",
            vec![
                &format!("Minecraft {minecraft_version} client/server jars"),
                "MCPConfig config.json",
            ],
            vec!["build/sfm-toolchain/mcp/joined"],
        ));
        graph.push(graph_planned(
            "execute-forge-userdev",
            "Forge userdev inputs will be fingerprinted before execution",
            vec![
                &loader_toolchain.userdev_coordinate,
                "MCPConfig joined outputs",
            ],
            vec!["build/sfm-toolchain/forge"],
        ));
    }

    graph.extend([
        graph_planned(
            "deobfuscate-mod-dependencies",
            "fg.deobf dependency jars will be remapped into SFM-owned cache",
            vec![&format!(
                "{} active fg.deobf dependencies",
                dependencies.len()
            )],
            vec!["build/sfm-toolchain/dependencies"],
        ),
        graph_planned(
            "compile-project",
            "Project sources, resources, classpath, and processors will be fingerprinted before javac",
            vec![
                "src/main/java",
                "src/main/antlr",
                "src/main/resources",
                "mapped Forge/Minecraft jar",
            ],
            vec!["build/sfm-toolchain/project/classes"],
        ),
        graph_planned(
            "package-and-reobfuscate-jar",
            "Development jar and reobfuscation mappings will be fingerprinted before packaging",
            vec!["compiled classes", "expanded resources", "MCP mappings"],
            vec![&rust_output_jar.display().to_string()],
        ),
    ]);

    graph
}

pub(in crate::jar_build::engine) fn graph_ready(
    id: &str,
    inputs: Vec<&str>,
    outputs: Vec<&str>,
) -> GraphNode {
    GraphNode {
        id: id.to_string(),
        kind: "planning".to_string(),
        status: NodeStatus::Ready,
        inputs: inputs.into_iter().map(str::to_string).collect(),
        outputs: outputs.into_iter().map(str::to_string).collect(),
        rebuild_reason: "Planner inputs were read during this invocation".to_string(),
    }
}

fn graph_planned(id: &str, reason: &str, inputs: Vec<&str>, outputs: Vec<&str>) -> GraphNode {
    GraphNode {
        id: id.to_string(),
        kind: "execution".to_string(),
        status: NodeStatus::Planned,
        inputs: inputs.into_iter().map(str::to_string).collect(),
        outputs: outputs.into_iter().map(str::to_string).collect(),
        rebuild_reason: reason.to_string(),
    }
}
