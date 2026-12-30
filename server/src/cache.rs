use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use rusqlite::Result;

use crate::store::Revision;

/// Remembers a value per pool for as long as the results it was computed from stay the
/// same.
pub struct PoolCache<T>(Mutex<HashMap<i64, (Revision, Arc<T>)>>);

impl<T> PoolCache<T> {
    pub fn get_or_compute(
        &self,
        pool_id: i64,
        revision: Revision,
        compute: impl FnOnce() -> Result<T>,
    ) -> Result<Arc<T>> {
        // Holding the lock while computing saves others from doing the same work. The map
        // is never left half-changed, so poisoning can be ignored.
        let mut values = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((known, value)) = values.get(&pool_id)
            && *known == revision
        {
            return Ok(Arc::clone(value));
        }
        let value = Arc::new(compute()?);
        values.insert(pool_id, (revision, Arc::clone(&value)));
        Ok(value)
    }
}

impl<T> Default for PoolCache<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}
