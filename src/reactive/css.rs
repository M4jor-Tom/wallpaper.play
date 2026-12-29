use super::Values;

pub(super) fn stylesheet(values: &Values) -> String {
    let mut declarations = String::new();
    for (key, value) in values {
        declarations.push_str("--");
        declarations.push_str(key);
        declarations.push(':');
        declarations.push_str(value.as_str());
        declarations.push_str(" !important;");
    }
    if declarations.is_empty() {
        declarations
    } else {
        format!(":root{{{declarations}}}")
    }
}
