//! Monotonic unload policy. The owner drops native TinyASR handles after `unload_due` becomes true.
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct IdlePolicy {
    timeout: Option<Duration>,
    loaded: bool,
    active: Option<u64>,
    generation: u64,
    deadline: Option<(u64, Instant)>,
}

impl IdlePolicy {
    pub fn desktop() -> Self {
        Self::new(Some(Duration::from_secs(60)))
    }

    pub fn android() -> Self {
        Self::new(Some(Duration::from_secs(30)))
    }

    pub fn new(timeout: Option<Duration>) -> Self {
        Self {
            timeout,
            loaded: false,
            active: None,
            generation: 0,
            deadline: None,
        }
    }

    pub fn mark_loaded(&mut self, now: Instant) -> Result<(), &'static str> {
        if self.active.is_some() {
            return Err("cannot replace an active model");
        }
        self.loaded = true;
        self.schedule(now);
        Ok(())
    }

    pub fn start(&mut self) -> Result<u64, &'static str> {
        if !self.loaded || self.active.is_some() {
            return Err("model unavailable or session active");
        }
        self.generation = self.generation.wrapping_add(1);
        self.active = Some(self.generation);
        self.deadline = None;
        Ok(self.generation)
    }

    pub fn end(&mut self, generation: u64, now: Instant) -> bool {
        if self.active != Some(generation) {
            return false;
        }
        self.active = None;
        self.schedule(now);
        true
    }

    pub fn set_timeout(&mut self, timeout: Option<Duration>, now: Instant) {
        self.timeout = timeout;
        if self.loaded && self.active.is_none() {
            self.schedule(now);
        }
    }

    pub fn unload_due(&self, now: Instant) -> bool {
        self.loaded
            && self.active.is_none()
            && self.deadline.is_some_and(|(generation, deadline)| {
                generation == self.generation && now >= deadline
            })
    }

    pub fn mark_unloaded(&mut self) -> Result<(), &'static str> {
        if self.active.is_some() {
            return Err("cannot unload an active model");
        }
        self.loaded = false;
        self.deadline = None;
        Ok(())
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn active_generation(&self) -> Option<u64> {
        self.active
    }

    fn schedule(&mut self, now: Instant) {
        self.deadline = self
            .timeout
            .map(|duration| (self.generation, now + duration));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_deadline_cannot_unload_active_or_new_session() {
        let now = Instant::now();
        let mut policy = IdlePolicy::desktop();
        policy.mark_loaded(now).unwrap();
        let first = policy.start().unwrap();
        assert!(!policy.unload_due(now + Duration::from_secs(61)));
        assert!(policy.end(first, now + Duration::from_secs(1)));
        let second = policy.start().unwrap();
        assert!(!policy.end(first, now + Duration::from_secs(70)));
        assert!(!policy.unload_due(now + Duration::from_secs(70)));
        assert!(policy.end(second, now + Duration::from_secs(70)));
        assert!(!policy.unload_due(now + Duration::from_secs(129)));
        assert!(policy.unload_due(now + Duration::from_secs(130)));
    }

    #[test]
    fn immediate_keep_loaded_and_android_default() {
        let now = Instant::now();
        let mut policy = IdlePolicy::android();
        policy.mark_loaded(now).unwrap();
        assert!(!policy.unload_due(now + Duration::from_secs(29)));
        assert!(policy.unload_due(now + Duration::from_secs(30)));
        policy.set_timeout(None, now);
        assert!(!policy.unload_due(now + Duration::from_secs(300)));
        policy.set_timeout(Some(Duration::ZERO), now);
        assert!(policy.unload_due(now));
        policy.mark_unloaded().unwrap();
        assert!(!policy.is_loaded());
    }
}
