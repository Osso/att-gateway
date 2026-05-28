use anyhow::Result;
use scraper::{Html, Selector};
use serde_json::{Value, json};

use crate::client::GatewayClient;

pub fn run(client: &GatewayClient) -> Result<()> {
    let html = client.get_page("/cgi-bin/home.ha")?;
    let doc = Html::parse_document(&html);

    let mut status = json!({});

    // Extract all table rows as key-value pairs
    let tr_sel = Selector::parse("tr").unwrap();
    let th_sel = Selector::parse("th").unwrap();
    let td_sel = Selector::parse("td").unwrap();

    let mut pairs: Vec<(String, String)> = Vec::new();
    for row in doc.select(&tr_sel) {
        let ths: Vec<String> = row.select(&th_sel)
            .map(|el| el.text().collect::<String>().trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let tds: Vec<String> = row.select(&td_sel)
            .map(|el| el.text().collect::<String>().trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        if ths.len() == 1 && tds.len() == 1 {
            pairs.push((ths[0].clone(), tds[0].clone()));
        } else if tds.len() == 2 {
            pairs.push((tds[0].clone(), tds[1].clone()));
        }
    }

    // Build structured output from known fields
    let mut broadband: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut device: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut other: serde_json::Map<String, Value> = serde_json::Map::new();

    for (key, val) in &pairs {
        let k_lower = key.to_lowercase();
        if k_lower.contains("broadband") || k_lower.contains("dsl") || k_lower.contains("wan")
            || k_lower.contains("ip address") || k_lower.contains("connected")
            || k_lower.contains("status") || k_lower.contains("speed")
            || k_lower.contains("uptime") || k_lower.contains("gateway")
        {
            broadband.insert(normalize_key(key), Value::String(val.clone()));
        } else if k_lower.contains("model") || k_lower.contains("firmware")
            || k_lower.contains("serial") || k_lower.contains("hardware")
            || k_lower.contains("software") || k_lower.contains("version")
            || k_lower.contains("manufacturer")
        {
            device.insert(normalize_key(key), Value::String(val.clone()));
        } else {
            other.insert(normalize_key(key), Value::String(val.clone()));
        }
    }

    if !broadband.is_empty() {
        status["broadband"] = Value::Object(broadband);
    }
    if !device.is_empty() {
        status["device"] = Value::Object(device);
    }
    if !other.is_empty() {
        status["other"] = Value::Object(other);
    }

    // Count connected devices if listed
    let device_sel = Selector::parse("table").unwrap();
    let devices_count = doc.select(&device_sel).count();
    status["tables_found"] = json!(devices_count);

    println!("{}", serde_json::to_string_pretty(&status)?);
    Ok(())
}

fn normalize_key(key: &str) -> String {
    key.to_lowercase()
        .replace(' ', "_")
        .replace(':', "")
        .replace('/', "_")
        .replace('-', "_")
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}
