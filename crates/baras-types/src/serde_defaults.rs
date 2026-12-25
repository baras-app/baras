pub fn default_true() -> bool {
    true
}

// ─────────────────────────────────────────────────────────────────────────────
// skip_serializing_if predicates
// ─────────────────────────────────────────────────────────────────────────────

pub fn is_false(b: &bool) -> bool {
    !*b
}

pub fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}

pub fn is_zero_f32(n: &f32) -> bool {
    *n == 0.0
}

pub fn is_zero_i64(n: &i64) -> bool {
    *n == 0
}

pub fn is_empty_vec<T>(v: &[T]) -> bool {
    v.is_empty()
}

/// Light gray, full opacity
pub fn default_timer_color() -> [u8; 4] {
    [200, 200, 200, 255]
}

pub fn is_true(b: &bool) -> bool {
    *b
}

pub fn is_default_timer_color(c: &[u8; 4]) -> bool {
    *c == [200, 200, 200, 255]
}

pub fn is_alert_trigger_none(t: &crate::AlertTrigger) -> bool {
    *t == crate::AlertTrigger::None
}

pub fn is_default_refresh_scope(s: &crate::RefreshScope) -> bool {
    *s == crate::RefreshScope::Both
}

pub fn default_lockout_tiers() -> [bool; 3] {
    [true; 3]
}

pub fn default_scaling_factor() -> f32 {
    1.0
}
