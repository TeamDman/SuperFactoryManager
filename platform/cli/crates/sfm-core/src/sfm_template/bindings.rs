use super::is_field_path;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::VString;
use facet_value::Value;

pub const INTERPOLATION_PREFIX: &str = "@@sfm.";

/// Field names, scalar types and map entries come from the reflected input.
#[derive(Debug)]
pub struct Bindings {
    root: Value,
    default_scope: Option<&'static str>,
}

impl Bindings {
    ///
    /// # Errors
    /// Returns an error if the value cannot be represented as a template binding.
    pub fn reflect<'a, T: Facet<'a>>(input: &T) -> Result<Self> {
        let root = facet_value::to_value(input)
            .map_err(|error| eyre!("cannot reflect template bindings: {error}"))?;
        ensure!(
            root.as_object().is_some(),
            "template bindings must be an object"
        );
        Ok(Self {
            root,
            default_scope: None,
        })
    }

    /// Allows existing source directives to refer directly to projection fields.
    ///
    /// # Errors
    /// Returns an error if the named binding cannot be resolved.
    pub fn with_default_scope(mut self, scope: &'static str) -> Result<Self> {
        ensure!(
            Self::lookup_at(&self.root, scope)
                .and_then(Value::as_object)
                .is_some(),
            "template scope '{scope}' must be an object"
        );
        self.default_scope = Some(scope);
        Ok(self)
    }

    fn lookup_at<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
        path.split('.')
            .try_fold(root, |object, name| object.as_object()?.get(name))
    }

    fn directive_field(&self, path: &str) -> Option<&Value> {
        Self::lookup_at(&self.root, path).or_else(|| {
            let scope = self.root.as_object()?.get(self.default_scope?)?;
            Self::lookup_at(scope, path)
        })
    }

    ///
    /// # Errors
    /// Returns an error if the named binding is missing or has the wrong type.
    pub fn string(&self, path: &str) -> Result<&str> {
        self.directive_field(path)
            .and_then(Value::as_string)
            .map(VString::as_str)
            .ok_or_else(|| eyre!("template field '{path}' is absent or not a string"))
    }

    ///
    /// # Errors
    /// Returns an error if the referenced binding cannot be resolved.
    pub fn boolean(&self, path: &str) -> Result<bool> {
        let value = self
            .directive_field(path)
            .ok_or_else(|| eyre!("unknown projection condition '{path}'"))?;
        value
            .as_bool()
            .ok_or_else(|| eyre!("template condition '{path}' must be a boolean"))
    }

    ///
    /// # Errors
    /// Returns an error if interpolation encounters a malformed or unknown reference.
    pub fn interpolate(&self, source: &str) -> Result<String> {
        let mut output = String::with_capacity(source.len());
        let mut rest = source;
        while let Some((literal, token)) = rest.split_once(INTERPOLATION_PREFIX) {
            output.push_str(literal);
            let (path, tail) = token
                .split_once("@@")
                .ok_or_else(|| eyre!("unclosed SFM field after '{INTERPOLATION_PREFIX}'"))?;
            ensure!(is_field_path(path), "invalid template field path '{path}'");
            let value = Self::lookup_at(&self.root, path)
                .ok_or_else(|| eyre!("unknown template field '{path}'"))?;
            if let Some(text) = value.as_string() {
                output.push_str(text.as_str());
            } else if let Some(flag) = value.as_bool() {
                output.push_str(if flag { "true" } else { "false" });
            } else {
                eyre::bail!("template field '{path}' must contain a string or boolean");
            }
            rest = tail;
        }
        output.push_str(rest);
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn names_are_reflected_and_inserted_text_is_never_interpreted() -> Result<()> {
        #[derive(Facet)]
        struct Fixture {
            #[facet(rename = "display_name")]
            name: String,
            flags: BTreeMap<String, bool>,
            missing: Option<String>,
        }
        let fields = Bindings::reflect(&Fixture {
            name: "@@sfm.flags.enabled@@".into(),
            flags: BTreeMap::from([("enabled".into(), true)]),
            missing: None,
        })?;
        assert_eq!(
            fields.interpolate("{{ java }} @@sfm.display_name@@ @@sfm.flags.enabled@@\r\n")?,
            "{{ java }} @@sfm.flags.enabled@@ true\r\n"
        );
        for source in [
            "@@sfm.name@@",
            "@@sfm.flags@@",
            "@@sfm.flags..enabled@@",
            "@@sfm.missing@@",
            "@@sfm.flags.enabled",
        ] {
            assert!(fields.interpolate(source).is_err(), "{source}");
        }
        drop(fields.string("flags.enabled").unwrap_err());
        drop(fields.boolean("display_name").unwrap_err());
        Ok(())
    }
}
