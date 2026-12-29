use std::time::Duration;

use anyhow::{Context, anyhow};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use reqwest::StatusCode;
use thiserror::Error;
use web_push_native::jwt_simple::algorithms::{ECDSAP256PublicKeyLike, ES256KeyPair};
use web_push_native::p256::PublicKey;
use web_push_native::{Auth, WebPushBuilder};

use crate::config::Vapid;
use crate::store::outbox::Delivery;

/// How long the push service keeps trying to reach an offline device.
const TTL: Duration = Duration::from_hours(12);
const TIMEOUT: Duration = Duration::from_secs(15);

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
        let key = decode(&vapid.private_key).context("VAPID_PRIVATE_KEY is not base64url")?;
        Ok(Self {
            http: reqwest::Client::builder().timeout(TIMEOUT).build()?,
            key_pair: ES256KeyPair::from_bytes(&key)
                .map_err(|e| anyhow!("VAPID_PRIVATE_KEY is not a P-256 key: {e}"))?,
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
        let request = WebPushBuilder::new(delivery.endpoint.parse()?, public_key, auth)
            .with_valid_duration(TTL)
            .with_vapid(&self.key_pair, &self.subject)
            .build(delivery.payload.as_str())?;
        Ok(request.try_into()?)
    }
}

/// Generates a VAPID key pair as base64url `(public, private)`.
pub fn generate_keys() -> (String, String) {
    let pair = ES256KeyPair::generate();
    let public = pair.public_key().public_key().to_bytes_uncompressed();
    (BASE64_URL_SAFE_NO_PAD.encode(public), BASE64_URL_SAFE_NO_PAD.encode(pair.to_bytes()))
}

fn decode(text: &str) -> Result<Vec<u8>, base64::DecodeError> {
    BASE64_URL_SAFE_NO_PAD.decode(text.trim_end_matches('='))
}
