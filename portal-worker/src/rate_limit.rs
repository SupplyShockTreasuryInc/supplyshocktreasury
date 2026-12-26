//! Sliding-window rate limiter. Pure logic is unit-tested; D1 stores timestamps.

#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub max: usize,
    pub window_ms: i64,
}

pub const VIEW_LIMIT: Limit = Limit {
    max: 30,
    window_ms: 10 * 60 * 1000,
};
pub const ADMIN_LIMIT: Limit = Limit {
    max: 60,
    window_ms: 10 * 60 * 1000,
};
pub const GENERAL_LIMIT: Limit = Limit {
    max: 120,
    window_ms: 10 * 60 * 1000,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub allowed: bool,
    pub remaining: usize,
    pub retry_after_secs: u64,
}

/// Keep timestamps inside the window, then decide whether `now` may be recorded.
pub fn evaluate(existing: &[i64], now_ms: i64, limit: Limit) -> (Decision, Vec<i64>) {
    let cutoff = now_ms - limit.window_ms;
    let mut kept: Vec<i64> = existing.iter().copied().filter(|ts| *ts > cutoff).collect();
    kept.sort_unstable();
    if kept.len() >= limit.max {
        let oldest = kept[0];
        let retry_ms = (oldest + limit.window_ms - now_ms).max(1);
        let retry_after_secs = ((retry_ms + 999) / 1000) as u64;
        return (
            Decision {
                allowed: false,
                remaining: 0,
                retry_after_secs,
            },
            kept,
        );
    }
    kept.push(now_ms);
    let remaining = limit.max.saturating_sub(kept.len());
    (
        Decision {
            allowed: true,
            remaining,
            retry_after_secs: 0,
        },
        kept,
    )
}

pub fn limit_for(method: &str, path: &str) -> Limit {
    if path == "/api/portal/view" {
        VIEW_LIMIT
    } else if path.starts_with("/api/portal/") && method != "GET" {
        ADMIN_LIMIT
    } else {
        GENERAL_LIMIT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_until_max_then_blocks() {
        let limit = Limit {
            max: 3,
            window_ms: 1000,
        };
        let mut stamps = Vec::new();
        for i in 0..3 {
            let (decision, next) = evaluate(&stamps, 1000 + i, limit);
            assert!(decision.allowed);
            stamps = next;
        }
        let (blocked, kept) = evaluate(&stamps, 1003, limit);
        assert!(!blocked.allowed);
        assert!(blocked.retry_after_secs >= 1);
        assert_eq!(kept.len(), 3);
    }

    #[test]
    fn sliding_window_drops_expired_hits() {
        let limit = Limit {
            max: 2,
            window_ms: 1000,
        };
        let (first, stamps) = evaluate(&[], 0, limit);
        assert!(first.allowed);
        let (second, stamps) = evaluate(&stamps, 100, limit);
        assert!(second.allowed);
        let (blocked, _) = evaluate(&stamps, 200, limit);
        assert!(!blocked.allowed);
        let (later, _) = evaluate(&stamps, 1200, limit);
        assert!(later.allowed);
    }
}
