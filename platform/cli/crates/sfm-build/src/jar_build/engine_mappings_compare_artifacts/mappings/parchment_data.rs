use super::parchment_class::ParchmentClass;
use facet::Facet;

#[derive(Debug, Facet)]
pub(super) struct ParchmentData {
    #[facet(default)]
    pub(super) classes: Vec<ParchmentClass>,
}

#[cfg(test)]
mod tests {
    use super::ParchmentData;

    #[test]
    fn facet_json_parses_parchment_config_shape() {
        let parchment: ParchmentData = facet_json::from_str(
                r#"{"classes":[{"name":"net/minecraft/Test","methods":[{"name":"run","descriptor":"()V","parameters":[{"index":1,"name":"level"}]}]}]}"#,
            )
            .expect("parchment should parse");
        assert_eq!(parchment.classes[0].methods[0].parameters[0].name, "level");
    }
}
