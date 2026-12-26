//! Exact (method, path) allowlist. Unmatched requests leak no route information.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    None,
    Json,
    Multipart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub method: &'static str,
    pub pattern: &'static str,
    pub body: BodyKind,
    pub max_bytes: usize,
}

pub const JSON_MAX: usize = 64 * 1024;
pub const DOC_MAX: usize = 10 * 1024 * 1024;

pub const ROUTES: &[Route] = &[
    Route { method: "POST", pattern: "/api/portal/view", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/investors", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/investors", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/investors/:id/rotate", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/investors/:id/revoke", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/investors/:id/update", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/sanctions/screen", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/sanctions/watchlist", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/sanctions/watchlist", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/sanctions/watchlist/remove", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/sanctions/watchlist/sync", body: BodyKind::Json, max_bytes: 256 * 1024 },
    Route { method: "GET", pattern: "/api/portal/sanctions/log", body: BodyKind::None, max_bytes: 0 },
    Route { method: "GET", pattern: "/api/portal/sanctions/frozen", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/sanctions/:id/clear", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/transfers", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/documents", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/documents", body: BodyKind::Multipart, max_bytes: DOC_MAX },
    Route { method: "GET", pattern: "/api/portal/documents/:id", body: BodyKind::None, max_bytes: 0 },
    Route { method: "DELETE", pattern: "/api/portal/documents/:id", body: BodyKind::None, max_bytes: 0 },
    Route { method: "GET", pattern: "/api/portal/chat", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/chat", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/timesheets", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/timesheets/clock-in", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/timesheets/clock-out", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/timesheets/:id/edit", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/settings", body: BodyKind::None, max_bytes: 0 },
    Route { method: "GET", pattern: "/api/portal/me", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/settings", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/mercury/accounts", body: BodyKind::None, max_bytes: 0 },
    Route { method: "GET", pattern: "/api/portal/mercury/transactions", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/payments/lookup", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/assistant", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/audit", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/auth/check-username", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/auth/setup-password", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/auth/login", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/auth/logout", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/auth/change-password", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/auth/passkey/register/options", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/auth/passkey/register/verify", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/auth/passkey/login/options", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "POST", pattern: "/api/portal/auth/passkey/login/verify", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "GET", pattern: "/api/portal/auth/passkeys", body: BodyKind::None, max_bytes: 0 },
    Route { method: "DELETE", pattern: "/api/portal/auth/passkeys/:id", body: BodyKind::None, max_bytes: 0 },
    Route { method: "GET", pattern: "/api/portal/users", body: BodyKind::None, max_bytes: 0 },
    Route { method: "POST", pattern: "/api/portal/users", body: BodyKind::Json, max_bytes: JSON_MAX },
    Route { method: "PATCH", pattern: "/api/portal/users/:id", body: BodyKind::Json, max_bytes: JSON_MAX },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedRoute {
    pub route: Route,
    pub params: Vec<(String, String)>,
}

pub fn match_route(method: &str, path: &str) -> Option<MatchedRoute> {
    let method = method.to_ascii_uppercase();
    if method == "OPTIONS" {
        // CORS preflight is allowed only for a path that exists on the allowlist.
        for route in ROUTES {
            if let Some(params) = match_pattern(route.pattern, path) {
                return Some(MatchedRoute {
                    route: Route {
                        method: "OPTIONS",
                        pattern: route.pattern,
                        body: BodyKind::None,
                        max_bytes: 0,
                    },
                    params,
                });
            }
        }
        return None;
    }
    for route in ROUTES {
        if route.method == method {
            if let Some(params) = match_pattern(route.pattern, path) {
                return Some(MatchedRoute {
                    route: *route,
                    params,
                });
            }
        }
    }
    None
}

fn match_pattern(pattern: &str, path: &str) -> Option<Vec<(String, String)>> {
    let pat: Vec<&str> = pattern.trim_matches('/').split('/').collect();
    let got: Vec<&str> = path.trim_matches('/').split('/').collect();
    if pat.len() != got.len() {
        return None;
    }
    let mut params = Vec::new();
    for (p, g) in pat.iter().zip(got.iter()) {
        if let Some(name) = p.strip_prefix(':') {
            if g.is_empty() {
                return None;
            }
            params.push((name.to_string(), (*g).to_string()));
        } else if p != g {
            return None;
        }
    }
    Some(params)
}

pub fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlists_known_routes_only() {
        assert!(match_route("POST", "/api/portal/view").is_some());
        assert!(match_route("GET", "/api/portal/investors").is_some());
        assert!(match_route("GET", "/api/portal/me").is_some());
        assert!(match_route("POST", "/api/portal/me").is_none());
        assert!(match_route("POST", "/api/portal/investors/inv_1/rotate").is_some());
        assert!(match_route("GET", "/api/portal/view").is_none());
        assert!(match_route("POST", "/api/portal/unknown").is_none());
        assert!(match_route("GET", "/").is_none());
        assert!(match_route("GET", "/api/portal").is_none());
        assert!(match_route("OPTIONS", "/api/portal/view").is_some());
        assert!(match_route("OPTIONS", "/secret").is_none());
    }
}
