pub(super) fn split_parameterized_type(type_name: &str) -> (&str, Option<&str>) {
    let Some(opening_angle_bracket) = type_name.find('<') else {
        return (type_name, None);
    };
    let Some(closing_angle_bracket) = type_name.rfind('>') else {
        return (type_name, None);
    };
    if closing_angle_bracket + 1 != type_name.len() {
        return (type_name, None);
    }
    (
        &type_name[..opening_angle_bracket],
        Some(&type_name[opening_angle_bracket + 1..closing_angle_bracket]),
    )
}

pub(super) fn split_java_type_arguments(arguments: &str) -> Vec<&str> {
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut values = Vec::new();
    for (index, character) in arguments.char_indices() {
        match character {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                values.push(arguments[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    values.push(arguments[start..].trim());
    values
}

pub(super) fn list_get_return_type(receiver_type: &str, member: &str) -> Option<String> {
    if member != "get" {
        return None;
    }
    let (base_type, type_arguments) = split_parameterized_type(receiver_type);
    if base_type != "java.util.List" {
        return None;
    }
    let type_arguments = split_java_type_arguments(type_arguments?);
    (type_arguments.len() == 1).then(|| type_arguments[0].to_owned())
}
