pub(super) fn qualify_java_name(package_name: &str, simple_name: &str) -> String {
    if package_name.is_empty() {
        simple_name.to_string()
    } else {
        format!("{package_name}.{simple_name}")
    }
}

pub(super) fn is_primitive_or_void(name: &str) -> bool {
    matches!(
        name,
        "boolean" | "byte" | "char" | "short" | "int" | "long" | "float" | "double" | "void"
    )
}

pub(super) fn split_array_type(name: &str) -> (&str, usize) {
    let mut dimensions = 0;
    let mut component = name;
    while let Some(trimmed) = component.strip_suffix("[]") {
        dimensions += 1;
        component = trimmed;
    }
    (component, dimensions)
}

pub(super) fn simple_class_name(owner: &str) -> String {
    owner.rsplit('.').next().unwrap_or(owner).to_owned()
}
