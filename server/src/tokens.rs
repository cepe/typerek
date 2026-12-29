use chrono::{DateTime, TimeDelta, Utc};
use jsonwebtoken::errors::Result;
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::domain::User;

const ACCESS_TTL: TimeDelta = TimeDelta::hours(24);
const INVITATION_TTL: TimeDelta = TimeDelta::hours(72);

/// Issues and verifies the signed tokens. Each kind has its own key, so an invitation
/// can never be used to sign in.
pub struct Tokens {
    access: Key,
    invitation: Key,
}

struct Key {
    encoding: EncodingKey,
    decoding: DecodingKey,
}

#[derive(Serialize, Deserialize)]
struct AccessClaims {
    sub: i64,
    admin: bool,
    exp: i64,
}

#[derive(Serialize, Deserialize)]
struct InvitationClaims {
    sub: i64,
    /// Fingerprint of the password the user had when invited: setting a new one
    /// invalidates the invitation.
    pwd: Option<String>,
    exp: i64,
}

impl Tokens {
    pub fn new(secret: &str) -> Result<Self> {
        Ok(Self {
            access: Key::new(secret)?,
            invitation: Key::new(&format!("{secret}:invitation"))?,
        })
    }

    pub fn issue_access(&self, user: &User, now: DateTime<Utc>) -> Result<String> {
        self.access.sign(&AccessClaims {
            sub: user.id,
            admin: user.admin,
            exp: (now + ACCESS_TTL).timestamp(),
        })
    }

    /// The id of the user the token was issued to.
    pub fn verify_access(&self, token: &str) -> Option<i64> {
        self.access.verify::<AccessClaims>(token).map(|claims| claims.sub)
    }

    /// Invitations travel as a URL path segment, where dots would make the link look
    /// like a file, so they are swapped for tildes.
    pub fn issue_invitation(&self, user: &User, now: DateTime<Utc>) -> Result<String> {
        let claims = InvitationClaims {
            sub: user.id,
            pwd: password_fingerprint(user).map(str::to_owned),
            exp: (now + INVITATION_TTL).timestamp(),
        };
        Ok(self.invitation.sign(&claims)?.replace('.', "~"))
    }

    /// Finds the invited user, provided the invitation is still valid for them.
    pub fn verify_invitation<E>(
        &self,
        token: &str,
        find_user: impl FnOnce(i64) -> std::result::Result<Option<User>, E>,
    ) -> std::result::Result<Option<User>, E> {
        let Some(claims) = self.invitation.verify::<InvitationClaims>(&token.replace('~', "."))
        else {
            return Ok(None);
        };
        let user = find_user(claims.sub)?;
        Ok(user.filter(|user| password_fingerprint(user) == claims.pwd.as_deref()))
    }
}

impl Key {
    fn new(secret: &str) -> Result<Self> {
        Ok(Self {
            encoding: EncodingKey::from_secret(secret.as_bytes())?,
            decoding: DecodingKey::from_secret(secret.as_bytes())?,
        })
    }

    fn sign(&self, claims: &impl Serialize) -> Result<String> {
        encode(&Header::default(), claims, &self.encoding)
    }

    fn verify<T: DeserializeOwned>(&self, token: &str) -> Option<T> {
        let validation = Validation { leeway: 0, ..Validation::default() };
        decode(token, &self.decoding, &validation).ok().map(|data| data.claims)
    }
}

/// The end of the bcrypt salt, which changes with every new password.
fn password_fingerprint(user: &User) -> Option<&str> {
    user.password_digest.as_deref()?.get(19..29)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Settings;

    fn user(password_digest: Option<&str>) -> User {
        User {
            id: 7,
            username: "amy".into(),
            password_digest: password_digest.map(str::to_owned),
            admin: false,
            fin: false,
            invited_by_id: None,
            active: false,
            settings: Settings::default(),
        }
    }

    fn tokens_signed_with(secret: &str) -> Tokens {
        Tokens::new(secret).unwrap()
    }

    fn accepts(tokens: &Tokens, token: &str, user: User) -> bool {
        tokens.verify_invitation(token, |_| Ok::<_, ()>(Some(user))).unwrap().is_some()
    }

    #[test]
    fn access_tokens_expire() {
        let tokens = tokens_signed_with("secret");
        let issued = |hours| {
            let at = Utc::now() - TimeDelta::hours(hours);
            tokens.issue_access(&user(None), at).unwrap()
        };
        assert_eq!(tokens.verify_access(&issued(23)), Some(7));
        assert_eq!(tokens.verify_access(&issued(25)), None);
        assert_eq!(tokens_signed_with("other").verify_access(&issued(0)), None);
    }

    #[test]
    fn token_kinds_are_not_interchangeable() {
        let tokens = tokens_signed_with("secret");
        let invitation = tokens.issue_invitation(&user(None), Utc::now()).unwrap();
        let access = tokens.issue_access(&user(None), Utc::now()).unwrap();
        assert_eq!(tokens.verify_access(&invitation.replace('~', ".")), None);
        assert!(!accepts(&tokens, &access, user(None)));
    }

    #[test]
    fn setting_a_password_invalidates_the_invitation() {
        let tokens = tokens_signed_with("secret");
        let invitation = tokens.issue_invitation(&user(None), Utc::now()).unwrap();
        assert!(!invitation.contains('.'));
        assert!(accepts(&tokens, &invitation, user(None)));
        let digest = bcrypt::hash("secret123", 4).unwrap();
        assert!(!accepts(&tokens, &invitation, user(Some(&digest))));
    }
}
