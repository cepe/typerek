use std::fmt;

use serde::{Serialize, Serializer};

use super::ApiError;

/// Problems found in user input, grouped by field in the order they were found.
#[derive(Debug, Default)]
pub struct ValidationErrors(Vec<FieldErrors>);

#[derive(Debug)]
struct FieldErrors {
    field: Field,
    messages: Vec<String>,
}

/// A form field: its key in the API and the label used in messages.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
}

impl ValidationErrors {
    pub fn add(&mut self, field: Field, message: impl Into<String>) {
        let message = message.into();
        match self.0.iter_mut().find(|errors| errors.field.key == field.key) {
            Some(errors) => errors.messages.push(message),
            None => self.0.push(FieldErrors { field, messages: vec![message] }),
        }
    }

    pub fn require_present(&mut self, field: Field, text: &str) {
        if text.trim().is_empty() {
            self.add(field, "nie może być puste");
        }
    }

    /// Requires text that is present and at most 255 characters long.
    pub fn require_text(&mut self, field: Field, text: &str) {
        self.require_present(field, text);
        if text.chars().count() > 255 {
            self.add(field, "jest za długie (maksymalnie 255 znaków)");
        }
    }

    pub fn require_non_negative(&mut self, field: Field, number: f64) {
        if number < 0.0 {
            self.add(field, "musi być większe lub równe 0");
        }
    }

    pub fn into_result(self) -> Result<(), ApiError> {
        if self.0.is_empty() { Ok(()) } else { Err(ApiError::Validation(self)) }
    }
}

/// One sentence: "A jest puste, B jest puste oraz C jest puste".
impl fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let problems: Vec<String> = self
            .0
            .iter()
            .flat_map(|FieldErrors { field, messages }| {
                messages.iter().map(|message| format!("{} {message}", field.label))
            })
            .collect();
        match problems.as_slice() {
            [first, second] => write!(f, "{first} i {second}"),
            [init @ .., last] if !init.is_empty() => write!(f, "{} oraz {last}", init.join(", ")),
            _ => f.write_str(&problems.concat()),
        }
    }
}

impl Serialize for ValidationErrors {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|errors| (errors.field.key, &errors.messages)))
    }
}
