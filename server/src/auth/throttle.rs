use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How many times one address may get a password wrong within the period.
const LIMIT: u32 = 20;
const PERIOD: Duration = Duration::from_mins(10);

/// Slows down guessing of passwords. The counts are kept in memory, so a restart clears them.
#[derive(Default)]
pub struct LoginThrottle {
    failures: Mutex<Failures>,
}

#[derive(Default)]
struct Failures {
    by_client: HashMap<IpAddr, Count>,
    cleaned: Option<Instant>,
}

struct Count {
    since: Instant,
    attempts: u32,
}

impl LoginThrottle {
    /// Whether the client may try to sign in now. The attempt counts as failed until
    /// [`Self::succeeded`] is called, so that many at once cannot get past the limit.
    pub fn attempt(&self, client: IpAddr, now: Instant) -> bool {
        let mut failures = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        let ongoing = |since: Instant| now.duration_since(since) < PERIOD;
        if !failures.cleaned.is_some_and(ongoing) {
            failures.by_client.retain(|_, count| ongoing(count.since));
            failures.cleaned = Some(now);
        }
        let count = failures
            .by_client
            .entry(network(client))
            .and_modify(|count| {
                if !ongoing(count.since) {
                    *count = Count { since: now, attempts: 0 };
                }
            })
            .or_insert(Count { since: now, attempts: 0 });
        if count.attempts >= LIMIT {
            return false;
        }
        count.attempts += 1;
        true
    }

    /// Takes back the last attempt. Earlier failures still count, or someone with an account
    /// of their own could guess forever.
    pub fn succeeded(&self, client: IpAddr) {
        let mut failures = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = failures.by_client.get_mut(&network(client)) {
            count.attempts = count.attempts.saturating_sub(1);
        }
    }
}

/// One customer of an IPv6 provider has at least 2^64 addresses, so those count together. Some
/// have more networks than one, which is accepted: counting larger ones could lock out others.
fn network(client: IpAddr) -> IpAddr {
    match client.to_canonical() {
        IpAddr::V6(address) => Ipv6Addr::from_bits(address.to_bits() >> 64 << 64).into(),
        address @ IpAddr::V4(_) => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn stops_a_client_that_keeps_failing() {
        let throttle = LoginThrottle::default();
        let (guesser, other) = (address("192.0.2.1"), address("192.0.2.2"));
        let start = Instant::now();
        for _ in 0..LIMIT {
            assert!(throttle.attempt(guesser, start));
        }
        assert!(!throttle.attempt(guesser, start));
        assert!(!throttle.attempt(address("::ffff:192.0.2.1"), start));
        assert!(throttle.attempt(other, start));
        assert!(!throttle.attempt(guesser, start + PERIOD / 2));
        assert!(throttle.attempt(guesser, start + PERIOD));
    }

    #[test]
    fn signing_in_does_not_use_up_attempts_nor_give_them_back() {
        let throttle = LoginThrottle::default();
        let client = address("192.0.2.1");
        let now = Instant::now();
        assert!(throttle.attempt(client, now));
        for _ in 0..3 * LIMIT {
            assert!(throttle.attempt(client, now));
            throttle.succeeded(client);
        }
        for _ in 1..LIMIT {
            assert!(throttle.attempt(client, now));
        }
        assert!(!throttle.attempt(client, now));
    }

    #[test]
    fn counts_an_ipv6_network_as_one_client() {
        let throttle = LoginThrottle::default();
        let now = Instant::now();
        for host in 0..LIMIT {
            assert!(throttle.attempt(address(&format!("2001:db8::{host:x}")), now));
        }
        assert!(!throttle.attempt(address("2001:db8::ffff:0:0:1"), now));
        assert!(throttle.attempt(address("2001:db8:0:1::1"), now));
    }
}
