use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceMetric {
    pub name: String,
    pub latency_ms: u32,
    pub healthy: bool,
}

pub fn summarize_metrics(metrics: &[ServiceMetric]) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for m in metrics {
        out.insert(m.name.clone(), m.latency_ms);
    }
    out
}

fn main() {
    let sample = vec![
        ServiceMetric { name: "auth-gateway".into(), latency_ms: 14, healthy: true },
        ServiceMetric { name: "lsp-worker".into(), latency_ms: 7, healthy: true },
        ServiceMetric { name: "blazeai-local".into(), latency_ms: 42, healthy: true },
    ];
    let map = summarize_metrics(&sample);
    println!("Blaze Rust CLI Telemetry: {:?}", map);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_all_services() {
        let sample = vec![
            ServiceMetric { name: "core".into(), latency_ms: 5, healthy: true },
            ServiceMetric { name: "git".into(), latency_ms: 9, healthy: true },
        ];
        let summary = summarize_metrics(&sample);
        assert_eq!(summary.get("core"), Some(&5));
        assert_eq!(summary.get("git"), Some(&9));
    }
}
