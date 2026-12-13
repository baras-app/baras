//! Crit columns of the Compare tables: crit rate and crit damage of each
//! side, as the Dummy Parses view defines them

use dioxus::prelude::*;

use baras_types::AbilityBreakdown;

/// What crit rates are worked out from, summed over abilities
#[derive(Clone, Copy, Default)]
pub(super) struct CritSums {
    hits: i64,
    crits: i64,
    /// As logged, overheal included: what `crit_total` is a share of
    total: f64,
    crit_total: f64,
    /// What the row counts (effective healing for healing), for the average hit
    amount: f64,
}

impl CritSums {
    pub(super) fn merge(&mut self, o: &CritSums) {
        self.hits += o.hits;
        self.crits += o.crits;
        self.total += o.total;
        self.crit_total += o.crit_total;
        self.amount += o.amount;
    }

    /// One ability, `amount` being what its row counts
    pub(super) fn add(&mut self, a: &AbilityBreakdown, amount: f64) {
        self.hits += a.hit_count;
        self.crits += a.crit_count;
        self.total += a.total_value;
        self.crit_total += a.crit_total;
        self.amount += amount;
    }

    pub(super) fn hits(&self) -> i64 {
        self.hits
    }

    /// Mean amount of a hit; None without a hit
    pub(super) fn avg_hit(&self) -> Option<f64> {
        (self.hits > 0).then(|| self.amount / self.hits as f64)
    }

    /// (share of hits that crit, share of the amount dealt by crits), 0-100;
    /// None without a hit
    pub(super) fn rates(&self) -> Option<(f64, f64)> {
        (self.hits > 0 && self.total > 0.0).then(|| {
            (
                self.crits as f64 / self.hits as f64 * 100.0,
                self.crit_total / self.total * 100.0,
            )
        })
    }
}

/// Heads of the crit columns: each value's head over its value, then an
/// empty one over the difference
pub(super) fn crit_heads(labels: &(String, String)) -> Element {
    let (a, b) = labels;
    rsx! {
        th { class: "compare-num", title: "Share of hits that were critical: {a} / {b}", "Crit Rate" }
        th { class: "compare-pts" }
        th { class: "compare-num", title: "Share of the amount, as logged (overheal included), that came from critical hits: {a} / {b}", "Crit Damage" }
        th { class: "compare-pts" }
    }
}

/// Crit rate and crit damage cells of a row from each side's (rate, share):
/// both sides in whole percent ("49% / 47%"), then the difference in points
/// in its own cell, colored
pub(super) fn crit_cells(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Element {
    let p = |v: Option<f64>| v.map_or_else(|| "—".to_string(), |v| format!("{v:.0}%"));
    let cells = |va: Option<f64>, vb: Option<f64>| {
        let d = va.zip(vb).map(|(x, y)| (x - y).round()).filter(|d| *d != 0.0);
        let (text, class) = match d {
            Some(d) if d > 0.0 => (format!("+{d:.0}"), "compare-pts compare-better"),
            Some(d) => (format!("−{:.0}", -d), "compare-pts compare-worse"),
            None => (String::new(), "compare-pts"),
        };
        rsx! {
            td { class: "num", "{p(va)} / {p(vb)}" }
            td { class, "{text}" }
        }
    };
    rsx! {
        {cells(a.map(|c| c.0), b.map(|c| c.0))}
        {cells(a.map(|c| c.1), b.map(|c| c.1))}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ability(hits: i64, crits: i64, total: f64, crit_total: f64) -> AbilityBreakdown {
        AbilityBreakdown {
            hit_count: hits,
            crit_count: crits,
            total_value: total,
            crit_total,
            ..Default::default()
        }
    }

    fn crits(abilities: &[AbilityBreakdown]) -> Option<(f64, f64)> {
        let mut sums = CritSums::default();
        abilities.iter().for_each(|a| sums.add(a, a.total_value));
        sums.rates()
    }

    #[test]
    fn rates_are_over_every_ability() {
        let got = crits(&[ability(10, 5, 1000.0, 700.0), ability(30, 5, 3000.0, 300.0)]);
        assert_eq!(got, Some((25.0, 25.0)));
    }

    #[test]
    fn avg_hit_is_of_the_amount_the_row_counts() {
        // A heal of 3000 raw, 2000 effective over 10 hits: 200 a hit, overheal left out
        let mut sums = CritSums::default();
        sums.add(&ability(10, 5, 3000.0, 1500.0), 2000.0);
        assert_eq!(sums.avg_hit(), Some(200.0));
    }

    #[test]
    fn no_hits_no_rates() {
        assert_eq!(crits(&[]), None);
    }
}
