use thiserror::Error;

const MAX_USERNAME_LENGTH: usize = 255;
const MIN_PASSWORD_LENGTH: usize = 6;

/// A name fit for a new account.
#[derive(Clone, Debug)]
pub struct Username(String);

#[derive(Debug, PartialEq, Eq, Error)]
pub enum InvalidUsername {
    #[error("the username is blank")]
    Blank,
    #[error("the username is longer than {MAX_USERNAME_LENGTH} characters")]
    TooLong,
}

impl Username {
    /// Drops the surrounding spaces, which phone keyboards like to add.
    pub fn new(text: &str) -> Result<Self, InvalidUsername> {
        let name = text.trim();
        if name.is_empty() {
            Err(InvalidUsername::Blank)
        } else if name.chars().count() > MAX_USERNAME_LENGTH {
            Err(InvalidUsername::TooLong)
        } else {
            Ok(Self(name.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A password good enough to be set. Has no `Debug`, so it cannot end up in the logs.
pub struct NewPassword(String);

#[derive(Debug, PartialEq, Eq, Error)]
pub enum InvalidPassword {
    #[error("the password is blank")]
    Blank,
    #[error("the password is shorter than {min} characters")]
    TooShort { min: usize },
}

impl NewPassword {
    pub fn new(text: String) -> Result<Self, InvalidPassword> {
        if text.trim().is_empty() {
            Err(InvalidPassword::Blank)
        } else if text.chars().count() < MIN_PASSWORD_LENGTH {
            Err(InvalidPassword::TooShort { min: MIN_PASSWORD_LENGTH })
        } else {
            Ok(Self(text))
        }
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_are_trimmed_and_limited() {
        assert_eq!(Username::new(" Żółw ").unwrap().as_str(), "Żółw");
        assert_eq!(Username::new(" ").unwrap_err(), InvalidUsername::Blank);
        assert!(Username::new(&"ż".repeat(255)).is_ok());
        assert_eq!(Username::new(&"ż".repeat(256)).unwrap_err(), InvalidUsername::TooLong);
    }

    #[test]
    fn passwords_have_a_minimum_length() {
        assert!(NewPassword::new("żółć12".into()).is_ok());
        assert!(NewPassword::new("żółć1".into()).is_err());
        assert!(NewPassword::new("        ".into()).is_err());
    }
}
