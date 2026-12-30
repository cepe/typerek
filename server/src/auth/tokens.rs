use chrono::{DateTime, TimeDelta, Utc};
use jsonwebtoken::errors::Result;
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

use crate::domain::User;

const ACCESS_TTL: TimeDelta = TimeDelta::days(30);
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
struct Claims {
    sub: i64,
    /// Fingerprint of the password the user had when the token was issued: setting a new
    /// one invalidates their sessions and invitations.
    pwd: Option<String>,
    /// The pool an invitation is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pool: Option<i64>,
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
        self.access.issue(user, None, now + ACCESS_TTL)
    }

    /// Finds the signed-in user, provided their session is still valid.
    pub fn verify_access<E>(
        &self,
        token: &str,
        find_user: impl FnOnce(i64) -> std::result::Result<Option<User>, E>,
    ) -> std::result::Result<Option<User>, E> {
        Ok(self.access.verify(token, find_user)?.map(|(user, _)| user))
    }

    /// Invitations travel as a URL path segment, where dots would make the link look
    /// like a file, so they are swapped for tildes.
    pub fn issue_invitation(
        &self,
        user: &User,
        pool_id: Option<i64>,
        now: DateTime<Utc>,
    ) -> Result<String> {
        Ok(self.invitation.issue(user, pool_id, now + INVITATION_TTL)?.replace('.', "~"))
    }

    /// Finds the invited user and the id of the pool they are invited to, provided the
    /// invitation is still valid for them. One from before the account was created, or
    /// brought back, is not.
    pub fn verify_invitation<E>(
        &self,
        token: &str,
        find_user: impl FnOnce(i64) -> std::result::Result<Option<User>, E>,
    ) -> std::result::Result<Option<(User, Option<i64>)>, E> {
        let invited = self.invitation.verify(&token.replace('~', "."), find_user)?;
        Ok(invited
            .filter(|(user, claims)| claims.exp >= (user.created_at + INVITATION_TTL).timestamp())
            .map(|(user, claims)| (user, claims.pool)))
    }
}

impl Key {
    fn new(secret: &str) -> Result<Self> {
        Ok(Self {
            encoding: EncodingKey::from_secret(secret.as_bytes())?,
            decoding: DecodingKey::from_secret(secret.as_bytes())?,
        })
    }

    fn issue(&self, user: &User, pool: Option<i64>, expires_at: DateTime<Utc>) -> Result<String> {
        let claims = Claims {
            sub: user.id,
            pwd: password_fingerprint(user).map(str::to_owned),
            pool,
            exp: expires_at.timestamp(),
        };
        encode(&Header::default(), &claims, &self.encoding)
    }

    fn verify<E>(
        &self,
        token: &str,
        find_user: impl FnOnce(i64) -> std::result::Result<Option<User>, E>,
    ) -> std::result::Result<Option<(User, Claims)>, E> {
        let validation = Validation { leeway: 0, ..Validation::default() };
        let Ok(token) = decode::<Claims>(token, &self.decoding, &validation) else {
            return Ok(None);
        };
        let user = find_user(token.claims.sub)?;
        Ok(user
            .filter(|user| password_fingerprint(user) == token.claims.pwd.as_deref())
            .map(|user| (user, token.claims)))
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
            invited_by_id: None,
            active: false,
            settings: Settings::default(),
            created_at: Utc::now() - TimeDelta::days(1),
        }
    }

    fn tokens_signed_with(secret: &str) -> Tokens {
        Tokens::new(secret).unwrap()
    }

    fn signs_in(tokens: &Tokens, token: &str, user: User) -> bool {
        tokens.verify_access(token, |_| Ok::<_, ()>(Some(user))).unwrap().is_some()
    }

    fn accepts(tokens: &Tokens, token: &str, user: User) -> bool {
        tokens.verify_invitation(token, |_| Ok::<_, ()>(Some(user))).unwrap().is_some()
    }

    #[test]
    fn access_tokens_expire() {
        let tokens = tokens_signed_with("secret");
        let issued = |days| {
            let at = Utc::now() - TimeDelta::days(days);
            tokens.issue_access(&user(None), at).unwrap()
        };
        assert!(signs_in(&tokens, &issued(29), user(None)));
        assert!(!signs_in(&tokens, &issued(31), user(None)));
        assert!(!signs_in(&tokens_signed_with("other"), &issued(0), user(None)));
    }

    #[test]
    fn token_kinds_are_not_interchangeable() {
        let tokens = tokens_signed_with("secret");
        let invitation = tokens.issue_invitation(&user(None), None, Utc::now()).unwrap();
        let access = tokens.issue_access(&user(None), Utc::now()).unwrap();
        assert!(!signs_in(&tokens, &invitation.replace('~', "."), user(None)));
        assert!(!accepts(&tokens, &access, user(None)));
    }

    #[test]
    fn invitations_from_before_the_account_was_brought_back_are_void() {
        let tokens = tokens_signed_with("secret");
        let hours_ago = |hours| Utc::now() - TimeDelta::hours(hours);
        let invitation = tokens.issue_invitation(&user(None), None, hours_ago(2)).unwrap();
        assert!(accepts(&tokens, &invitation, user(None)));
        let brought_back = User { created_at: hours_ago(1), ..user(None) };
        assert!(!accepts(&tokens, &invitation, brought_back));
    }

    #[test]
    fn setting_a_password_invalidates_older_tokens() {
        let tokens = tokens_signed_with("secret");
        let invitation = tokens.issue_invitation(&user(None), None, Utc::now()).unwrap();
        assert!(!invitation.contains('.'));
        assert!(accepts(&tokens, &invitation, user(None)));
        let digest = bcrypt::hash("secret123", 4).unwrap();
        assert!(!accepts(&tokens, &invitation, user(Some(&digest))));
        let access = tokens.issue_access(&user(None), Utc::now()).unwrap();
        assert!(!signs_in(&tokens, &access, user(Some(&digest))));
    }
}
