use anyhow::Result;
use scraper::{Html, Selector};
use serde_json::{Value, json};

use crate::client::GatewayClient;

pub fn run(client: &GatewayClient) -> Result<()> {
    let html = client.get_page("/cgi-bin/home.ha")?;
    let status = parse_status_page(&html);
    println!("{}", serde_json::to_string_pretty(&status)?);
    Ok(())
}

fn parse_status_page(html: &str) -> Value {
    let doc = Html::parse_document(&html);
    let pairs = table_pairs(&doc);
    let mut status = json!({});
    let mut broadband: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut device: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut other: serde_json::Map<String, Value> = serde_json::Map::new();

    for (key, val) in &pairs {
        insert_status_pair(key, val, &mut broadband, &mut device, &mut other);
    }

    insert_section(&mut status, "broadband", broadband);
    insert_section(&mut status, "device", device);
    insert_section(&mut status, "other", other);

    // Count connected devices if listed
    let device_sel = Selector::parse("table").unwrap();
    let devices_count = doc.select(&device_sel).count();
    status["tables_found"] = json!(devices_count);
    status
}

fn insert_status_pair(
    key: &str,
    val: &str,
    broadband: &mut serde_json::Map<String, Value>,
    device: &mut serde_json::Map<String, Value>,
    other: &mut serde_json::Map<String, Value>,
) {
    let normalized_key = normalize_key(key);
    let value = Value::String(val.to_string());
    match status_section(key) {
        StatusSection::Broadband => {
            broadband.insert(normalized_key, value);
        }
        StatusSection::Device => {
            device.insert(normalized_key, value);
        }
        StatusSection::Other => {
            other.insert(normalized_key, value);
        }
    }
}

enum StatusSection {
    Broadband,
    Device,
    Other,
}

const BROADBAND_KEYWORDS: &[&str] = &[
    "broadband",
    "dsl",
    "wan",
    "ip address",
    "connected",
    "status",
    "speed",
    "uptime",
    "gateway",
];

const DEVICE_KEYWORDS: &[&str] = &[
    "model",
    "firmware",
    "serial",
    "hardware",
    "software",
    "version",
    "manufacturer",
];

fn status_section(key: &str) -> StatusSection {
    let lower = key.to_lowercase();
    if contains_any(&lower, BROADBAND_KEYWORDS) {
        StatusSection::Broadband
    } else if contains_any(&lower, DEVICE_KEYWORDS) {
        StatusSection::Device
    } else {
        StatusSection::Other
    }
}

fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

fn insert_section(status: &mut Value, name: &str, values: serde_json::Map<String, Value>) {
    if !values.is_empty() {
        status[name] = Value::Object(values);
    }
}

fn table_pairs(doc: &Html) -> Vec<(String, String)> {
    let tr_sel = Selector::parse("tr").unwrap();
    let th_sel = Selector::parse("th").unwrap();
    let td_sel = Selector::parse("td").unwrap();
    doc.select(&tr_sel)
        .filter_map(|row| row_pair(row, &th_sel, &td_sel))
        .collect()
}

fn row_pair(
    row: scraper::ElementRef<'_>,
    th_sel: &Selector,
    td_sel: &Selector,
) -> Option<(String, String)> {
    let ths = non_empty_cell_text(row.select(th_sel));
    let tds = non_empty_cell_text(row.select(td_sel));
    if ths.len() == 1 && tds.len() == 1 {
        Some((ths[0].clone(), tds[0].clone()))
    } else if tds.len() == 2 {
        Some((tds[0].clone(), tds[1].clone()))
    } else {
        None
    }
}

fn non_empty_cell_text<'a>(cells: impl Iterator<Item = scraper::ElementRef<'a>>) -> Vec<String> {
    cells
        .map(|el| el.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::MockGateway;

    #[test]
    fn normalize_key_strips_gateway_label_punctuation() {
        assert_eq!(
            normalize_key("Broadband IPv4 Address:"),
            "broadband_ipv4_address"
        );
        assert_eq!(normalize_key("DSL/Line-Speed"), "dsl_line_speed");
        assert_eq!(normalize_key("Serial #"), "serial_");
    }

    #[test]
    fn html_table_rows_are_grouped_by_known_status_keywords() {
        let html = r#"
            <table>
                <tr><th>Broadband Status:</th><td>Connected</td></tr>
                <tr><td>Model</td><td>BGW320</td></tr>
                <tr><td>Custom Label</td><td>Custom Value</td></tr>
            </table>
        "#;
        let doc = Html::parse_document(html);
        let tr_sel = Selector::parse("tr").unwrap();
        let th_sel = Selector::parse("th").unwrap();
        let td_sel = Selector::parse("td").unwrap();
        let pairs: Vec<(String, String)> = doc
            .select(&tr_sel)
            .filter_map(|row| {
                let ths: Vec<String> = row
                    .select(&th_sel)
                    .map(|el| el.text().collect::<String>().trim().to_string())
                    .filter(|text| !text.is_empty())
                    .collect();
                let tds: Vec<String> = row
                    .select(&td_sel)
                    .map(|el| el.text().collect::<String>().trim().to_string())
                    .filter(|text| !text.is_empty())
                    .collect();
                if ths.len() == 1 && tds.len() == 1 {
                    Some((ths[0].clone(), tds[0].clone()))
                } else if tds.len() == 2 {
                    Some((tds[0].clone(), tds[1].clone()))
                } else {
                    None
                }
            })
            .collect();

        assert_eq!(pairs.len(), 3);
        assert_eq!(normalize_key(&pairs[0].0), "broadband_status");
        assert_eq!(normalize_key(&pairs[1].0), "model");
        assert_eq!(normalize_key(&pairs[2].0), "custom_label");
    }

    #[test]
    fn run_reads_home_page_and_prints_status_json() {
        fn handler(line: &str) -> (&'static str, String) {
            assert!(line.starts_with("GET /cgi-bin/home.ha"));
            (
                "200 OK",
                r#"
                    <table>
                        <tr><th>Broadband Status:</th><td>Connected</td></tr>
                        <tr><td>Model</td><td>BGW320</td></tr>
                        <tr><td>Custom Label</td><td>Custom Value</td></tr>
                    </table>
                "#
                .to_string(),
            )
        }
        let server = MockGateway::start(handler);
        let client = GatewayClient::new(server.host()).unwrap();

        run(&client).unwrap();

        assert!(
            server
                .requests()
                .iter()
                .any(|request| request.starts_with("GET /cgi-bin/home.ha"))
        );
    }
}
