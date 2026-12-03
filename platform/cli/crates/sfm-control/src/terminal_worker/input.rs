use super::input_type::InputType;

#[derive(Debug)]
pub(super) struct Input {
    pub(super) kind: InputType,
    pub(super) id: u32,
    pub(super) u: Option<f64>,
    pub(super) v: Option<f64>,
}
