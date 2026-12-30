use std::time::Duration;

use anyhow::{Context, anyhow};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use chrono::Utc;
use reqwest::StatusCode;
use reqwest::redirect::Policy;
use thiserror::Error;
use web_push_native::jwt_simple::algorithms::{ECDSAP256PublicKeyLike, ES256KeyPair};
use web_push_native::p256::PublicKey;
use web_push_native::{Auth, WebPushBuilder};

use crate::config::Vapid;
use crate::store::outbox::Delivery;

/// Short enough to finish before Docker kills a container that is being stopped.
const TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Error)]
pub enum DeliveryError {
    /// The browser unsubscribed; the subscription will never work again.
    #[error("the subscription has expired")]
    Gone,
    #[error(transparent)]
    Failed(#[from] anyhow::Error),
}

/// Encrypts messages and hands them over to the browsers' push services.
pub struct PushClient {
    http: reqwest::Client,
    key_pair: ES256KeyPair,
    subject: String,
}

impl PushClient {
    pub fn new(vapid: &Vapid) -> anyhow::Result<Self> {
        Ok(Self {
            http: reqwest::Client::builder().timeout(TIMEOUT).redirect(Policy::none()).build()?,
            key_pair: key_pair(vapid)?,
            subject: vapid.subject.clone(),
        })
    }

    pub async fn deliver(&self, delivery: &Delivery) -> Result<(), DeliveryError> {
        let request = self.request(delivery)?;
        let response = self.http.execute(request).await.context("push service unreachable")?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::NOT_FOUND | StatusCode::GONE => Err(DeliveryError::Gone),
            status => Err(anyhow!("push service responded with {status}").into()),
        }
    }

    fn request(&self, delivery: &Delivery) -> anyhow::Result<reqwest::Request> {
        let public_key = PublicKey::from_sec1_bytes(&decode(&delivery.p256dh)?)
            .context("invalid subscription public key")?;
        let auth = Auth::try_from(decode(&delivery.auth)?.as_slice())
            .context("invalid subscription auth secret")?;
        // How long the push service keeps trying to reach an offline device.
        let ttl = (delivery.expires_at - Utc::now()).to_std().unwrap_or_default();
        let request = WebPushBuilder::new(delivery.endpoint.parse()?, public_key, auth)
            .with_valid_duration(ttl)
            .with_vapid(&self.key_pair, &self.subject)
            .build(delivery.payload.as_str())?;
        Ok(request.try_into()?)
    }
}

/// Generates a VAPID private key as base64url.
pub fn generate_key() -> String {
    BASE64_URL_SAFE_NO_PAD.encode(ES256KeyPair::generate().to_bytes())
}

/// The public half of the key as base64url, the way browsers take it.
pub fn public_key(vapid: &Vapid) -> anyhow::Result<String> {
    let public = key_pair(vapid)?.public_key().public_key().to_bytes_uncompressed();
    Ok(BASE64_URL_SAFE_NO_PAD.encode(public))
}

fn key_pair(vapid: &Vapid) -> anyhow::Result<ES256KeyPair> {
    let key = decode(&vapid.private_key).context("VAPID_PRIVATE_KEY is not base64url")?;
    ES256KeyPair::from_bytes(&key).map_err(|e| anyhow!("VAPID_PRIVATE_KEY is not a P-256 key: {e}"))
}

fn decode(text: &str) -> Result<Vec<u8>, base64::DecodeError> {
    BASE64_URL_SAFE_NO_PAD.decode(text.trim_end_matches('='))
}
