use super::java_type_name::split_array_type;

pub(super) fn java_type_descriptor(type_name: &str) -> Option<String> {
    let name = type_name.trim();
    let (component, dimensions) = split_array_type(name);
    let component_descriptor = match component {
        "boolean" => "Z".to_string(),
        "byte" => "B".to_string(),
        "char" => "C".to_string(),
        "short" => "S".to_string(),
        "int" => "I".to_string(),
        "long" => "J".to_string(),
        "float" => "F".to_string(),
        "double" => "D".to_string(),
        "void" => "V".to_string(),
        object if object.contains('.') => format!("L{};", object.replace('.', "/")),
        _ => return None,
    };
    Some(format!(
        "{}{}",
        "[".repeat(dimensions),
        component_descriptor
    ))
}

pub(super) fn descriptor_matches(rule_descriptor: &str, actual_descriptor: Option<&str>) -> bool {
    if rule_descriptor == "*" {
        return true;
    }
    let Some(actual) = actual_descriptor else {
        return false;
    };
    if rule_descriptor == actual {
        return true;
    }
    let Some(rule_parameters) = rule_descriptor.split_once(')') else {
        return false;
    };
    actual
        .split_once(')')
        .is_some_and(|actual_parameters| rule_parameters.0 == actual_parameters.0)
}
